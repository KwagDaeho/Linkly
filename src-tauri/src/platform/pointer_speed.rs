//! Pointer tab cursor speed / acceleration, applied by macOS itself per pointing device.
//!
//! The HID event system accelerates pointer motion before any event tap sees it, so
//! changing or warping events cannot change the cursor speed. Instead, like LinearMouse,
//! set each mouse's `HIDMouseAcceleration` (and `HIDUseLinearScalingMouseAcceleration`
//! for "acceleration off") on its `IOHIDServiceClient`. One factor covers both axes.

#[cfg(target_os = "macos")]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::LazyLock;
    use std::thread;
    use std::time::Duration;

    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFRelease, CFType, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::number::CFNumber;
    use core_foundation::string::{CFString, CFStringRef};
    use parking_lot::Mutex;

    type ServiceRef = *mut c_void;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDEventSystemClientCreate(allocator: *const c_void) -> *mut c_void;
        fn IOHIDEventSystemClientCopyServices(client: *mut c_void) -> CFArrayRef;
        fn IOHIDServiceClientConformsTo(service: ServiceRef, page: u32, usage: u32) -> u8;
        fn IOHIDServiceClientCopyProperty(service: ServiceRef, key: CFStringRef) -> CFTypeRef;
        fn IOHIDServiceClientSetProperty(
            service: ServiceRef,
            key: CFStringRef,
            value: CFTypeRef,
        ) -> u8;
        fn IOHIDServiceClientGetRegistryID(service: ServiceRef) -> CFTypeRef;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFPreferencesAnyApplication: CFStringRef;
        fn CFPreferencesAppSynchronize(app: CFStringRef) -> u8;
        fn CFPreferencesCopyAppValue(key: CFStringRef, app: CFStringRef) -> CFTypeRef;
    }

    const ACCEL_TYPE_KEY: &str = "HIDPointerAccelerationType";
    const MOUSE_ACCEL_KEY: &str = "HIDMouseAcceleration";
    const LINEAR_KEY: &str = "HIDUseLinearScalingMouseAcceleration";
    const FIXED_ONE: f64 = 65536.0;
    /// macOS default tracking speed when the user never moved the slider (LinearMouse uses it too).
    const DEFAULT_SCALING: f64 = 0.6875;
    const POLL: Duration = Duration::from_secs(1);

    /// (speed 0.2–5, acceleration) from the profile.
    static WANTED: Mutex<(f64, bool)> = Mutex::new((1.0, true));
    /// Services Linkly changed → their own (acceleration, linear) values, for restoring.
    static TOUCHED: LazyLock<Mutex<HashMap<i64, (i64, i64)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn set(speed: f64, acceleration: bool) {
        *WANTED.lock() = (speed.clamp(0.2, 5.0), acceleration);
        apply();
        // Devices attach later, and macOS rewrites the values when its own settings change.
        if !STARTED.swap(true, Ordering::SeqCst) {
            let _ = thread::Builder::new()
                .name("pointer-speed".into())
                .spawn(|| loop {
                    thread::sleep(POLL);
                    apply();
                });
        }
    }

    /// Connected mice and trackballs (trackpads, Magic Mouse and virtual devices left out).
    pub fn mice() -> Vec<super::PointingDevice> {
        let mut out: Vec<super::PointingDevice> = Vec::new();
        unsafe {
            let client = IOHIDEventSystemClientCreate(std::ptr::null());
            if client.is_null() {
                return out;
            }
            let services = IOHIDEventSystemClientCopyServices(client);
            if !services.is_null() {
                let services = CFArray::<CFTypeRef>::wrap_under_create_rule(services);
                for service in services.iter() {
                    let service = *service as ServiceRef;
                    // Primary usage, not ConformsTo: keyboards with a mouse-keys collection
                    // conform to Mouse too.
                    if !is_mouse(service)
                        || int_property(service, "PrimaryUsagePage") != Some(1)
                        || int_property(service, "PrimaryUsage") != Some(2)
                    {
                        continue;
                    }
                    let (Some(vid), Some(pid)) = (
                        int_property(service, "VendorID"),
                        int_property(service, "ProductID"),
                    ) else {
                        continue;
                    };
                    let name = string_property(service, "Product").unwrap_or_default();
                    let lower = name.to_ascii_lowercase();
                    let built_in = int_property(service, "Built-In").unwrap_or(0) != 0;
                    if built_in
                        || vid == 0x05ac
                        || vid == 0x004c
                        || lower.contains("karabiner")
                        || lower.contains("virtualhid")
                    {
                        continue;
                    }
                    crate::domain::device_links::note(vid as u16, pid as u16, &name);
                    let key = format!("{vid}-{pid}");
                    if !out.iter().any(|d| d.device_key == key) {
                        out.push(super::PointingDevice {
                            device_key: key,
                            product_name: name,
                            vendor_id: vid as u16,
                            product_id: pid as u16,
                            trackpad: false,
                        });
                    }
                }
            }
            CFRelease(client as CFTypeRef);
        }
        out.sort_by(|a, b| a.product_name.cmp(&b.product_name));
        out
    }

    /// A mouse or trackball service (not a trackpad: those use their own acceleration key).
    unsafe fn is_mouse(service: ServiceRef) -> bool {
        (IOHIDServiceClientConformsTo(service, 1, 2) != 0
            || IOHIDServiceClientConformsTo(service, 1, 1) != 0)
            && string_property(service, ACCEL_TYPE_KEY).as_deref() == Some(MOUSE_ACCEL_KEY)
    }

    /// Put every mouse Linkly changed back to its own values (app exit).
    pub fn restore() {
        *WANTED.lock() = (1.0, true);
        apply();
    }

    fn apply() {
        let (speed, acceleration) = *WANTED.lock();
        let overriding = speed != 1.0 || !acceleration;
        let scaling = system_scaling();
        unsafe {
            let client = IOHIDEventSystemClientCreate(std::ptr::null());
            if client.is_null() {
                return;
            }
            let services = IOHIDEventSystemClientCopyServices(client);
            if !services.is_null() {
                let services = CFArray::<CFTypeRef>::wrap_under_create_rule(services);
                for service in services.iter() {
                    apply_to(*service as ServiceRef, overriding, speed, acceleration, scaling);
                }
            }
            CFRelease(client as CFTypeRef);
        }
    }

    unsafe fn apply_to(
        service: ServiceRef,
        overriding: bool,
        speed: f64,
        acceleration: bool,
        scaling: Option<f64>,
    ) {
        if !is_mouse(service) {
            return;
        }
        let Some(id) = registry_id(service) else {
            return;
        };
        let current = (
            int_property(service, MOUSE_ACCEL_KEY).unwrap_or(FIXED_ONE as i64),
            int_property(service, LINEAR_KEY).unwrap_or(0),
        );
        let mut touched = TOUCHED.lock();
        let wanted = if overriding {
            let original = *touched.entry(id).or_insert(current);
            let base = scaling.unwrap_or(original.0 as f64 / FIXED_ONE);
            let accel = (base * speed * FIXED_ONE).round() as i64;
            let linear = if acceleration { original.1 } else { 1 };
            (accel, linear)
        } else {
            let Some(original) = touched.remove(&id) else {
                return;
            };
            original
        };
        if wanted == current {
            return;
        }
        // The linear flag first: writing the acceleration key rebuilds the accelerator.
        set_int(service, LINEAR_KEY, wanted.1);
        set_int(service, MOUSE_ACCEL_KEY, wanted.0);
        log::info!(
            "pointer speed: service {id:#x} acceleration {:.3} linear {} (was {:.3} / {})",
            wanted.0 as f64 / FIXED_ONE,
            wanted.1,
            current.0 as f64 / FIXED_ONE,
            current.1
        );
    }

    /// System Settings → Mouse → Tracking speed.
    fn system_scaling() -> Option<f64> {
        let key = CFString::new("com.apple.mouse.scaling");
        unsafe {
            CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
            let value = CFPreferencesCopyAppValue(key.as_concrete_TypeRef(), kCFPreferencesAnyApplication);
            if value.is_null() {
                return Some(DEFAULT_SCALING);
            }
            let value = CFType::wrap_under_create_rule(value);
            if let Some(n) = value.downcast::<CFNumber>() {
                return n.to_f64();
            }
            value
                .downcast::<CFString>()
                .and_then(|s| s.to_string().parse::<f64>().ok())
        }
    }

    unsafe fn copy_property(service: ServiceRef, key: &str) -> Option<CFType> {
        let key = CFString::new(key);
        let value = IOHIDServiceClientCopyProperty(service, key.as_concrete_TypeRef());
        (!value.is_null()).then(|| CFType::wrap_under_create_rule(value))
    }

    unsafe fn int_property(service: ServiceRef, key: &str) -> Option<i64> {
        let value = copy_property(service, key)?;
        if let Some(n) = value.downcast::<CFNumber>() {
            return n.to_i64();
        }
        value.downcast::<CFBoolean>().map(|b| i64::from(bool::from(b)))
    }

    unsafe fn string_property(service: ServiceRef, key: &str) -> Option<String> {
        copy_property(service, key)?
            .downcast::<CFString>()
            .map(|s| s.to_string())
    }

    unsafe fn registry_id(service: ServiceRef) -> Option<i64> {
        let value = IOHIDServiceClientGetRegistryID(service);
        if value.is_null() {
            return None;
        }
        CFType::wrap_under_get_rule(value)
            .downcast::<CFNumber>()
            .and_then(|n| n.to_i64())
    }

    unsafe fn set_int(service: ServiceRef, key: &str, value: i64) {
        let key = CFString::new(key);
        let number = CFNumber::from(value);
        IOHIDServiceClientSetProperty(
            service,
            key.as_concrete_TypeRef(),
            number.as_concrete_TypeRef() as CFTypeRef,
        );
    }
}

/// A connected mouse, trackball or external trackpad (Pointer tab device list).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointingDevice {
    pub device_key: String,
    pub product_name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub trackpad: bool,
}

#[cfg(target_os = "macos")]
pub use imp::{mice, restore, set};

#[cfg(not(target_os = "macos"))]
pub fn set(_speed: f64, _acceleration: bool) {}
#[cfg(not(target_os = "macos"))]
pub fn restore() {}
#[cfg(not(target_os = "macos"))]
pub fn mice() -> Vec<PointingDevice> {
    Vec::new()
}
