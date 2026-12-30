//! Turns an external trackpad's cursor, scrolling and swipes (Pointer tab → cursor direction).
//!
//! Unlike mice, a trackpad cannot go through the HID helper: macOS itself turns finger
//! positions into motion and gestures. So its results are rotated in a session event tap:
//! - cursor: the device's own step is undone and replaced by the turned one (warp), which
//!   also takes the flips and extra axis speeds (cursor only, as for mice);
//! - scroll: both axes are exchanged, in the event and its attached HID event;
//! - Mission Control / Spaces swipes: the private dock-swipe event is turned in place,
//!   which keeps the animation following the fingers.
//! Built-in trackpads and other mice are never touched. Any missing private symbol leaves
//! events as they are.

use crate::domain::profile::PointerTransform;

/// Screen axes (y down) after turning the device clockwise by `rotation`.
fn turn(rotation: u16, x: f64, y: f64) -> (f64, f64) {
    match rotation {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

/// Scroll on screen: rotate, then the extra scroll speeds and reversals (relative to the
/// macOS direction; Linkly's common scroll settings never touch trackpads).
fn scroll_step(t: &PointerTransform, x: f64, y: f64) -> (f64, f64) {
    let (x, y) = turn(t.rotation, x, y);
    let (fx, fy) = t.scroll_factors();
    (x * fx, y * fy)
}

/// Cursor step on screen: rotate, flip, then the extra axis speeds (the helper's order).
fn cursor_step(t: &PointerTransform, x: f64, y: f64) -> (f64, f64) {
    let (x, y) = turn(t.rotation, x, y);
    let sign = |flip: bool| if flip { -1.0 } else { 1.0 };
    (x * sign(t.flip_x) * t.scale_x, y * sign(t.flip_y) * t.scale_y)
}

const HORIZONTAL: i64 = 1;
const VERTICAL: i64 = 2;

/// Swipe axis after turning, and the sign for its progress (horizontal: right is
/// positive, vertical: up is positive). `None` for pinches and other motions.
fn turn_swipe(rotation: u16, motion: i64) -> Option<(i64, f64)> {
    match (rotation, motion) {
        (90, VERTICAL) | (270, HORIZONTAL) => Some((3 - motion, 1.0)),
        (90, HORIZONTAL) | (270, VERTICAL) => Some((3 - motion, -1.0)),
        (180, HORIZONTAL | VERTICAL) => Some((motion, -1.0)),
        _ => None,
    }
}

/// Swipe direction bits: up 1, down 2, left 4, right 8.
fn turn_mask(mask: i64, crossed: bool, sign: f64) -> i64 {
    let positive = sign > 0.0;
    let pick = |bit: i64| match (bit, crossed) {
        (1, true) => if positive { 8 } else { 4 },
        (2, true) => if positive { 4 } else { 8 },
        (8, true) => if positive { 1 } else { 2 },
        (4, true) => if positive { 2 } else { 1 },
        (1, false) => 2,
        (2, false) => 1,
        (4, false) => 8,
        _ => 4,
    };
    [1, 2, 4, 8]
        .into_iter()
        .filter(|bit| mask & bit != 0)
        .fold(mask & !15, |out, bit| out | pick(bit))
}

#[cfg(target_os = "macos")]
mod imp {
    use std::collections::{HashMap, HashSet};
    use std::ffi::{c_char, c_void};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::LazyLock;
    use std::thread;
    use std::time::{Duration, Instant};

    use core_foundation::base::{CFRelease, CFType, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::mach_port::{CFMachPort, CFMachPortRef};
    use core_foundation::number::CFNumber;
    use core_foundation::runloop::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoop};
    use core_foundation::string::{CFString, CFStringRef};
    use core_graphics::geometry::{CGPoint, CGRect};
    use parking_lot::Mutex;

    use super::{cursor_step, scroll_step, turn, turn_mask, turn_swipe};
    use crate::domain::profile::PointerTransform;
    use crate::platform::pointer_speed::PointingDevice;

    type Event = *mut c_void;
    type Hid = *const c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events: u64,
            callback: unsafe extern "C" fn(*mut c_void, u32, Event, *mut c_void) -> Event,
            user_info: *mut c_void,
        ) -> *mut c_void;
        fn CGEventTapEnable(tap: *mut c_void, enable: bool);
        fn CGEventCreate(source: *const c_void) -> Event;
        fn CGEventGetLocation(event: Event) -> CGPoint;
        fn CGEventGetTimestamp(event: Event) -> u64;
        fn CGEventSetLocation(event: Event, point: CGPoint);
        fn CGEventGetIntegerValueField(event: Event, field: u32) -> i64;
        fn CGEventSetIntegerValueField(event: Event, field: u32, value: i64);
        fn CGEventGetDoubleValueField(event: Event, field: u32) -> f64;
        fn CGEventSetDoubleValueField(event: Event, field: u32, value: f64);
        fn CGWarpMouseCursorPosition(point: CGPoint) -> i32;
        fn CGSetLocalEventsSuppressionInterval(seconds: f64);
        fn CGGetDisplaysWithPoint(p: CGPoint, max: u32, out: *mut u32, count: *mut u32) -> i32;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> CGRect;
    }

    extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    /// The clock event timestamps use (nanoseconds since boot, not counting sleep).
    const CLOCK_UPTIME_RAW: u32 = 8;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDEventCreateCopy(allocator: *const c_void, event: Hid) -> Hid;
        fn IOHIDEventGetChildren(event: Hid) -> *const c_void;
        fn IOHIDEventGetType(event: Hid) -> u32;
        fn IOHIDEventGetSenderID(event: Hid) -> u64;
        fn IOHIDEventGetIntegerValue(event: Hid, field: u32) -> isize;
        fn IOHIDEventSetIntegerValue(event: Hid, field: u32, value: isize);
        fn IOHIDEventGetFloatValue(event: Hid, field: u32) -> f64;
        fn IOHIDEventSetFloatValue(event: Hid, field: u32, value: f64);

        fn IOServiceMatching(name: *const c_char) -> *const c_void;
        fn IORegistryEntryIDMatching(id: u64) -> *const c_void;
        fn IOServiceGetMatchingService(port: u32, matching: *const c_void) -> u32;
        fn IOServiceGetMatchingServices(port: u32, matching: *const c_void, out: *mut u32) -> i32;
        fn IOIteratorNext(iterator: u32) -> u32;
        fn IOObjectRelease(object: u32) -> i32;
        fn IOObjectConformsTo(object: u32, class: *const c_char) -> u32;
        fn IORegistryEntryGetRegistryEntryID(entry: u32, id: *mut u64) -> i32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: CFStringRef,
            allocator: *const c_void,
            options: u32,
        ) -> CFTypeRef;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
    }

    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER: u32 = 0xFFFF_FFFF;
    const MOUSE_MOVED: u32 = 5;
    const LEFT_DRAGGED: u32 = 6;
    const RIGHT_DRAGGED: u32 = 7;
    const SCROLL_WHEEL: u32 = 22;
    const OTHER_DRAGGED: u32 = 27;
    /// Private: gesture / dock control (swipes) events.
    const GESTURE: u32 = 29;
    const DOCK_CONTROL: u32 = 30;

    const FIELD_DELTA_X: u32 = 4;
    const FIELD_DELTA_Y: u32 = 5;
    const FIELD_MOUSE_SUBTYPE: u32 = 7;
    const FIELD_SOURCE_PID: u32 = 41;
    const FIELD_SCROLL_CONTINUOUS: u32 = 88;
    const FIELD_SCROLL_PHASE: u32 = 99;
    const FIELD_SCROLL_MOMENTUM: u32 = 123;
    /// `NSEvent.isDirectionInvertedFromDevice` (macOS "natural scrolling" sets it). Apps
    /// that follow the fingers (swipe between pages, rubber-banding) undo the inversion
    /// with it, so a reversed scroll must flip it too or those gestures turn around.
    const FIELD_SCROLL_INVERTED: u32 = 137;
    /// (horizontal, vertical); line deltas first, writing them resets the finer ones.
    const FIELDS_SCROLL: [(u32, u32); 3] = [(12, 11), (94, 93), (97, 96)];
    const FIELD_GESTURE_HID_TYPE: u32 = 110;
    const FIELD_GESTURE_SCROLL: (u32, u32) = (113, 119);
    const FIELD_SWIPE_MASK: u32 = 115;
    const FIELD_SWIPE_MOTION: u32 = 123;
    const FIELD_SWIPE_PROGRESS: u32 = 124;
    const FIELD_SWIPE_POSITION: (u32, u32) = (125, 126);
    const FIELD_SWIPE_VELOCITY: (u32, u32) = (129, 130);

    const SUBTYPE_TOUCH: i64 = 3;
    const HID_SCROLL: u32 = 6;
    const HID_VELOCITY: u32 = 9;
    const HID_DOCK_SWIPE: u32 = 23;
    const fn hid_field(kind: u32, index: u32) -> u32 {
        (kind << 16) | index
    }

    /// Magic Trackpads report Apple's USB vendor id over a cable and the Bluetooth one
    /// wirelessly; settings use the Bluetooth id for both.
    const APPLE_USB: i64 = 0x05ac;
    const APPLE_BLUETOOTH: i64 = 0x004c;
    const MAGIC_MOUSE_PIDS: [i64; 3] = [0x030d, 0x0269, 0x0323];
    const MULTITOUCH_CLASS: &std::ffi::CStr = c"AppleMultitouchDevice";
    /// How often to look for trackpads that came or went, and for lost permission.
    const CHECK: Duration = Duration::from_secs(1);

    /// Per model. Empty = the tap is not installed.
    static WANTED: Mutex<Vec<PointerTransform>> = Mutex::new(Vec::new());
    static RUNNING: AtomicBool = AtomicBool::new(false);
    /// The live tap, or 0. Behind a lock so it is never enabled / disabled after release.
    static TAP: Mutex<usize> = Mutex::new(0);

    type CopyHid = unsafe extern "C" fn(Event) -> Hid;
    type SetHid = unsafe extern "C" fn(Event, Hid);
    static HID_ACCESS: LazyLock<Option<(CopyHid, SetHid)>> = LazyLock::new(|| unsafe {
        let lib = open(c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight")?;
        Some((
            std::mem::transmute::<*mut c_void, CopyHid>(symbol(lib, c"SLEventCopyIOHIDEvent")?),
            std::mem::transmute::<*mut c_void, SetHid>(symbol(lib, c"SLEventSetIOHIDEvent")?),
        ))
    });

    unsafe fn open(path: &std::ffi::CStr) -> Option<*mut c_void> {
        let lib = libc::dlopen(path.as_ptr(), libc::RTLD_NOW);
        (!lib.is_null()).then_some(lib)
    }

    unsafe fn symbol(lib: *mut c_void, name: &std::ffi::CStr) -> Option<*mut c_void> {
        let found = libc::dlsym(lib, name.as_ptr());
        (!found.is_null()).then_some(found)
    }

    // ---- devices -----------------------------------------------------------------

    /// What sent an event. A trackpad's model packs vendor and product id.
    #[derive(Clone, Copy, PartialEq)]
    enum Source {
        Other,
        Trackpad(u32),
    }

    const fn model(vid: u16, pid: u16) -> u32 {
        ((vid as u32) << 16) | pid as u32
    }

    unsafe fn property(service: u32, key: &str) -> Option<CFType> {
        let key = CFString::new(key);
        let value =
            IORegistryEntryCreateCFProperty(service, key.as_concrete_TypeRef(), std::ptr::null(), 0);
        (!value.is_null()).then(|| CFType::wrap_under_create_rule(value))
    }

    unsafe fn int(service: u32, key: &str) -> Option<i64> {
        property(service, key)?.downcast::<CFNumber>()?.to_i64()
    }

    /// (vendor, product) of an external trackpad service; `None` for a built-in one or a Magic Mouse.
    unsafe fn external_trackpad(service: u32) -> Option<(u16, u16)> {
        if IOObjectConformsTo(service, MULTITOUCH_CLASS.as_ptr()) == 0 {
            return None;
        }
        // Only an explicit "No" counts as external.
        if bool::from(property(service, "MT Built-In")?.downcast::<CFBoolean>()?) {
            return None;
        }
        let (vid, pid) = (int(service, "VendorID")?, int(service, "ProductID")?);
        if MAGIC_MOUSE_PIDS.contains(&pid) {
            return None;
        }
        let vid = if vid == APPLE_USB { APPLE_BLUETOOTH } else { vid };
        Some((u16::try_from(vid).ok()?, u16::try_from(pid).ok()?))
    }

    unsafe fn multitouch_services(mut each: impl FnMut(u32)) {
        let mut iterator = 0;
        if IOServiceGetMatchingServices(0, IOServiceMatching(MULTITOUCH_CLASS.as_ptr()), &mut iterator) != 0 {
            return;
        }
        loop {
            let service = IOIteratorNext(iterator);
            if service == 0 {
                break;
            }
            each(service);
            IOObjectRelease(service);
        }
        IOObjectRelease(iterator);
    }

    /// Connected external trackpads.
    pub fn trackpads() -> Vec<PointingDevice> {
        let mut out: Vec<PointingDevice> = Vec::new();
        unsafe {
            multitouch_services(|service| {
                let Some((vendor_id, product_id)) = external_trackpad(service) else {
                    return;
                };
                let device_key = format!("{vendor_id}-{product_id}");
                if out.iter().any(|d| d.device_key == device_key) {
                    return;
                }
                let product_name = property(service, "Product")
                    .and_then(|v| v.downcast::<CFString>())
                    .map_or_else(|| "Trackpad".into(), |s| s.to_string());
                out.push(PointingDevice { device_key, product_name, vendor_id, product_id, trackpad: true });
            });
        }
        out
    }

    /// The device behind a HID sender id (registry ids are never reused, so cached).
    fn source_of(sender: u64) -> Option<Source> {
        static KNOWN: LazyLock<Mutex<HashMap<u64, Source>>> = LazyLock::new(Default::default);
        if sender == 0 {
            return None;
        }
        if let Some(found) = KNOWN.lock().get(&sender) {
            return Some(*found);
        }
        let source = unsafe {
            let service = IOServiceGetMatchingService(0, IORegistryEntryIDMatching(sender));
            if service == 0 {
                return None;
            }
            let found = external_trackpad(service)
                .map_or(Source::Other, |(vid, pid)| Source::Trackpad(model(vid, pid)));
            IOObjectRelease(service);
            found
        };
        KNOWN.lock().insert(sender, source);
        Some(source)
    }

    fn transform_of(source: Source) -> Option<PointerTransform> {
        let Source::Trackpad(id) = source else {
            return None;
        };
        WANTED.lock().iter().find(|t| model(t.vid, t.pid) == id).copied()
    }

    // ---- touches -----------------------------------------------------------------
    // Three-finger drags name no device: those follow the trackpad touched last.

    /// Model of the external trackpad touched last, 0 for the built-in one.
    static TOUCHED: AtomicU32 = AtomicU32::new(0);
    /// Framework device pointer → model (0: built in).
    static TOUCH_DEVICES: LazyLock<Mutex<HashMap<usize, u32>>> = LazyLock::new(Default::default);

    type OnTouch = unsafe extern "C" fn(*const c_void, *const c_void, i32, f64, i32) -> i32;
    struct Multitouch {
        list: unsafe extern "C" fn() -> *const c_void,
        service: unsafe extern "C" fn(*const c_void) -> u32,
        register: unsafe extern "C" fn(*const c_void, OnTouch),
        unregister: unsafe extern "C" fn(*const c_void, OnTouch),
        start: unsafe extern "C" fn(*const c_void, i32) -> i32,
    }
    static MULTITOUCH: LazyLock<Option<Multitouch>> = LazyLock::new(|| unsafe {
        use std::mem::transmute;
        let lib = open(
            c"/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport",
        )?;
        Some(Multitouch {
            list: transmute::<*mut c_void, unsafe extern "C" fn() -> *const c_void>(symbol(lib, c"MTDeviceCreateList")?),
            service: transmute::<*mut c_void, unsafe extern "C" fn(*const c_void) -> u32>(symbol(lib, c"MTDeviceGetService")?),
            register: transmute::<*mut c_void, unsafe extern "C" fn(*const c_void, OnTouch)>(symbol(lib, c"MTRegisterContactFrameCallback")?),
            unregister: transmute::<*mut c_void, unsafe extern "C" fn(*const c_void, OnTouch)>(symbol(lib, c"MTUnregisterContactFrameCallback")?),
            start: transmute::<*mut c_void, unsafe extern "C" fn(*const c_void, i32) -> i32>(symbol(lib, c"MTDeviceStart")?),
        })
    });

    unsafe extern "C" fn on_touch(device: *const c_void, _: *const c_void, fingers: i32, _: f64, _: i32) -> i32 {
        if fingers > 0 {
            if let Some(id) = TOUCH_DEVICES.lock().get(&(device as usize)) {
                TOUCHED.store(*id, Ordering::Relaxed);
            }
        }
        0
    }

    fn touched() -> Source {
        match TOUCHED.load(Ordering::Relaxed) {
            0 => Source::Other,
            id => Source::Trackpad(id),
        }
    }

    /// Listens to the trackpads not listened to yet. Listing them is slow enough to make the
    /// cursor hitch, so only when the set of connected ones changed.
    fn watch_touches(watched: &mut HashSet<u64>) {
        let Some(mt) = MULTITOUCH.as_ref() else {
            return;
        };
        unsafe {
            let mut connected = HashSet::new();
            multitouch_services(|service| {
                let mut id = 0;
                if IORegistryEntryGetRegistryEntryID(service, &mut id) == 0 {
                    connected.insert(id);
                }
            });
            if connected == *watched {
                return;
            }
            // Never released: a callback may still hold a device that was just unplugged.
            let devices = (mt.list)();
            if devices.is_null() {
                return;
            }
            for i in 0..CFArrayGetCount(devices) {
                let device = CFArrayGetValueAtIndex(devices, i);
                let service = (mt.service)(device);
                let mut id = 0;
                if IORegistryEntryGetRegistryEntryID(service, &mut id) != 0 || watched.contains(&id) {
                    continue;
                }
                let id = external_trackpad(service).map_or(0, |(vid, pid)| model(vid, pid));
                TOUCH_DEVICES.lock().insert(device as usize, id);
                (mt.register)(device, on_touch);
                (mt.start)(device, 0);
            }
            *watched = connected;
        }
    }

    fn unwatch_touches() {
        let Some(mt) = MULTITOUCH.as_ref() else {
            return;
        };
        let devices: Vec<usize> = TOUCH_DEVICES.lock().drain().map(|(d, _)| d).collect();
        for device in devices {
            unsafe { (mt.unregister)(device as *const c_void, on_touch) };
        }
        TOUCHED.store(0, Ordering::Relaxed);
    }

    // ---- events ------------------------------------------------------------------

    unsafe fn pair(event: Event, (x, y): (u32, u32)) -> (f64, f64) {
        (CGEventGetDoubleValueField(event, x), CGEventGetDoubleValueField(event, y))
    }

    unsafe fn set_pair(event: Event, (fx, fy): (u32, u32), (x, y): (f64, f64)) {
        CGEventSetDoubleValueField(event, fx, x);
        CGEventSetDoubleValueField(event, fy, y);
    }

    /// Registry id of the HID service that sent `event` (0: none attached).
    pub unsafe fn sender_of(event: Event) -> u64 {
        let Some((copy, _)) = *HID_ACCESS else {
            return 0;
        };
        let hid = copy(event);
        if hid.is_null() {
            return 0;
        }
        let sender = IOHIDEventGetSenderID(hid);
        CFRelease(hid as CFTypeRef);
        sender
    }

    /// Edits the HID event attached to `event`, and its children. `false` when one is
    /// attached but cannot be changed: the event must then be left alone.
    unsafe fn edit_hid(event: Event, mut edit: impl FnMut(Hid, u32)) -> bool {
        let Some((copy, set)) = *HID_ACCESS else {
            return true;
        };
        let original = copy(event);
        if original.is_null() {
            return true;
        }
        let hid = IOHIDEventCreateCopy(std::ptr::null(), original);
        CFRelease(original as CFTypeRef);
        if hid.is_null() {
            return false;
        }
        edit(hid, IOHIDEventGetType(hid));
        let children = IOHIDEventGetChildren(hid);
        if !children.is_null() {
            for i in 0..CFArrayGetCount(children) {
                let child = CFArrayGetValueAtIndex(children, i);
                edit(child, IOHIDEventGetType(child));
            }
        }
        set(event, hid);
        CFRelease(hid as CFTypeRef);
        true
    }

    unsafe fn map_hid_pair(hid: Hid, kind: u32, first: u32, f: impl Fn(f64, f64) -> (f64, f64)) {
        let (fx, fy) = (hid_field(kind, first), hid_field(kind, first + 1));
        let (x, y) = f(IOHIDEventGetFloatValue(hid, fx), IOHIDEventGetFloatValue(hid, fy));
        IOHIDEventSetFloatValue(hid, fx, x);
        IOHIDEventSetFloatValue(hid, fy, y);
    }

    /// The trackpad behind events only a trackpad produces (phased scrolls, swipes).
    unsafe fn gesture_transform(event: Event) -> Option<PointerTransform> {
        transform_of(match source_of(sender_of(event)) {
            Some(source @ Source::Trackpad(_)) => source,
            Some(Source::Other) | None => touched(),
        })
    }

    unsafe fn gesture_rotation(event: Event) -> Option<u16> {
        let transform = gesture_transform(event)?;
        (transform.rotation != 0).then_some(transform.rotation)
    }

    /// The trackpad's scroll mapping, or None when it leaves scrolls alone.
    unsafe fn scroll_transform(event: Event) -> Option<PointerTransform> {
        let t = gesture_transform(event)?;
        (t.rotation != 0 || t.scroll_factors() != (1.0, 1.0)).then_some(t)
    }

    struct Cursor {
        /// Exact position, with the fraction.
        at: CGPoint,
        /// Whole pixels, where the cursor was put.
        shown: CGPoint,
        /// Where macOS meant the last event to go: the base of events made before our warp.
        meant: CGPoint,
        /// When the cursor was last put (event-timestamp clock; 0: never).
        put_at: u64,
    }
    static CURSOR: Mutex<Cursor> = Mutex::new(Cursor {
        at: CGPoint { x: 0.0, y: 0.0 },
        shown: CGPoint { x: f64::MIN, y: f64::MIN },
        meant: CGPoint { x: 0.0, y: 0.0 },
        put_at: 0,
    });

    unsafe fn cursor_location() -> Option<CGPoint> {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let at = CGEventGetLocation(event);
        CFRelease(event as CFTypeRef);
        Some(at)
    }

    unsafe fn display_at(p: CGPoint) -> Option<u32> {
        let (mut display, mut count) = (0, 0);
        (CGGetDisplaysWithPoint(p, 1, &mut display, &mut count) == 0 && count > 0).then_some(display)
    }

    unsafe fn keep_on_screen(from: CGPoint, to: CGPoint) -> CGPoint {
        if display_at(to).is_some() {
            return to;
        }
        let r = CGDisplayBounds(display_at(from).unwrap_or_else(|| CGMainDisplayID()));
        CGPoint::new(
            to.x.max(r.origin.x).min(r.origin.x + r.size.width - 1.0),
            to.y.max(r.origin.y).min(r.origin.y + r.size.height - 1.0),
        )
    }

    /// The cursor has not moved yet when the tap runs, so event location − cursor is the
    /// device's own step, complete even when macOS merged several events. (The delta fields
    /// would include our previous warp.) An event made before our last warp (they queue up
    /// while the tap works, and other mice keep sending) is based on where macOS itself put
    /// the pointer instead: measured from there, or the turned step leaks back in as a wobble.
    unsafe fn turn_cursor(event: Event) {
        let source = source_of(sender_of(event)).unwrap_or_else(|| {
            if CGEventGetIntegerValueField(event, FIELD_MOUSE_SUBTYPE) == SUBTYPE_TOUCH {
                touched()
            } else {
                Source::Other
            }
        });
        let transform = transform_of(source);
        let seen = CGEventGetLocation(event);
        let mut cursor = CURSOR.lock();
        let early = cursor.put_at != 0 && CGEventGetTimestamp(event) < cursor.put_at;
        if transform.is_none() && !early {
            return;
        }
        let Some(real) = cursor_location() else {
            return;
        };
        let base = if early { cursor.meant } else { real };
        let (x, y) = (seen.x - base.x, seen.y - base.y);
        let (dx, dy) = transform.map_or((x, y), |t| cursor_step(&t, x, y));
        // Something else moved it since (another mouse, an app).
        if !early && ((real.x - cursor.shown.x).abs() > 0.01 || (real.y - cursor.shown.y).abs() > 0.01) {
            cursor.at = real;
        }
        cursor.at = keep_on_screen(cursor.at, CGPoint::new(cursor.at.x + dx, cursor.at.y + dy));
        // macOS drops the fraction of a warp, which would leak into the next step: stay on
        // whole pixels and carry the fraction in `at`.
        cursor.shown = CGPoint::new(cursor.at.x.floor(), cursor.at.y.floor());
        cursor.meant = seen;
        CGWarpMouseCursorPosition(cursor.shown);
        cursor.put_at = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        CGEventSetLocation(event, cursor.shown);
        let step = (cursor.shown.x - real.x.round(), cursor.shown.y - real.y.round());
        set_pair(event, (FIELD_DELTA_X, FIELD_DELTA_Y), step);
    }

    unsafe fn map_hid_scroll(event: Event, f: impl Fn(f64, f64) -> (f64, f64) + Copy) -> bool {
        edit_hid(event, |hid, kind| {
            if kind == HID_SCROLL {
                map_hid_pair(hid, kind, 0, f);
            }
        })
    }

    unsafe fn turn_scroll(event: Event) {
        // Wheels, and Linkly's own scrolls, have no phase.
        if CGEventGetIntegerValueField(event, FIELD_SCROLL_CONTINUOUS) == 0
            || (CGEventGetIntegerValueField(event, FIELD_SCROLL_PHASE) == 0
                && CGEventGetIntegerValueField(event, FIELD_SCROLL_MOMENTUM) == 0)
        {
            return;
        }
        let Some(t) = scroll_transform(event) else {
            return;
        };
        map_scroll_fields(event, move |x, y| scroll_step(&t, x, y));
        // One flag for both axes: follow the horizontal one, which the finger-following
        // gestures (swipe between pages) use.
        if t.invert_scroll_x {
            let inverted = CGEventGetIntegerValueField(event, FIELD_SCROLL_INVERTED) != 0;
            CGEventSetIntegerValueField(event, FIELD_SCROLL_INVERTED, i64::from(!inverted));
        }
    }

    pub(super) unsafe fn turn_scroll_fields(event: Event, rotation: u16) {
        map_scroll_fields(event, move |x, y| turn(rotation, x, y));
    }

    unsafe fn map_scroll_fields(event: Event, f: impl Fn(f64, f64) -> (f64, f64) + Copy) {
        // Read first: attaching the HID event may rewrite the fields.
        let turned = FIELDS_SCROLL.map(|fields| {
            let (x, y) = pair(event, fields);
            f(x, y)
        });
        if map_hid_scroll(event, f) {
            for (fields, value) in FIELDS_SCROLL.into_iter().zip(turned) {
                set_pair(event, fields, value);
            }
        }
    }

    /// The gesture event that goes along with a trackpad scroll.
    unsafe fn turn_scroll_gesture(event: Event) {
        if CGEventGetIntegerValueField(event, FIELD_GESTURE_HID_TYPE) != i64::from(HID_SCROLL) {
            return;
        }
        let Some(t) = scroll_transform(event) else {
            return;
        };
        let (x, y) = pair(event, FIELD_GESTURE_SCROLL);
        if map_hid_scroll(event, move |x, y| scroll_step(&t, x, y)) {
            set_pair(event, FIELD_GESTURE_SCROLL, scroll_step(&t, x, y));
        }
    }

    unsafe fn turn_dock_swipe(event: Event) {
        if CGEventGetIntegerValueField(event, FIELD_GESTURE_HID_TYPE) != i64::from(HID_DOCK_SWIPE) {
            return;
        }
        if let Some(rotation) = gesture_rotation(event) {
            turn_swipe_fields(event, rotation);
        }
    }

    pub(super) unsafe fn turn_swipe_fields(event: Event, rotation: u16) {
        let motion = CGEventGetIntegerValueField(event, FIELD_SWIPE_MOTION);
        let Some((axis, sign)) = turn_swipe(rotation, motion) else {
            return;
        };
        let crossed = axis != motion;
        let map = |x: f64, y: f64| if crossed { (sign * y, sign * x) } else { (sign * x, sign * y) };
        let mask = CGEventGetIntegerValueField(event, FIELD_SWIPE_MASK);
        let progress = CGEventGetDoubleValueField(event, FIELD_SWIPE_PROGRESS);
        let position = pair(event, FIELD_SWIPE_POSITION);
        let velocity = pair(event, FIELD_SWIPE_VELOCITY);
        // macOS 27 reads the swipe from the attached HID event, earlier ones from the fields.
        let edited = edit_hid(event, |hid, kind| match kind {
            HID_DOCK_SWIPE => {
                let (f_mask, f_motion, f_progress) =
                    (hid_field(kind, 0), hid_field(kind, 1), hid_field(kind, 2));
                let mask = IOHIDEventGetIntegerValue(hid, f_mask) as i64;
                IOHIDEventSetIntegerValue(hid, f_mask, turn_mask(mask, crossed, sign) as isize);
                IOHIDEventSetIntegerValue(hid, f_motion, axis as isize);
                IOHIDEventSetFloatValue(hid, f_progress, sign * IOHIDEventGetFloatValue(hid, f_progress));
                map_hid_pair(hid, kind, 3, map);
            }
            HID_VELOCITY => map_hid_pair(hid, kind, 0, map),
            _ => {}
        });
        if !edited {
            return;
        }
        CGEventSetIntegerValueField(event, FIELD_SWIPE_MOTION, axis);
        CGEventSetIntegerValueField(event, FIELD_SWIPE_MASK, turn_mask(mask, crossed, sign));
        CGEventSetDoubleValueField(event, FIELD_SWIPE_PROGRESS, sign * progress);
        set_pair(event, FIELD_SWIPE_POSITION, map(position.0, position.1));
        set_pair(event, FIELD_SWIPE_VELOCITY, map(velocity.0, velocity.1));
    }

    unsafe extern "C" fn on_event(_: *mut c_void, kind: u32, event: Event, _: *mut c_void) -> Event {
        let _pool = crate::platform::autorelease::Pool::new();
        if matches!(kind, TAP_DISABLED_BY_TIMEOUT | TAP_DISABLED_BY_USER) {
            // Never re-enable once Accessibility is gone — that wedges system input.
            if crate::platform::permissions::tap_reenable_allowed() {
                set_enabled(true);
            }
            return event;
        }
        if CGEventGetIntegerValueField(event, FIELD_SOURCE_PID) == i64::from(std::process::id()) {
            return event;
        }
        match kind {
            MOUSE_MOVED | LEFT_DRAGGED | RIGHT_DRAGGED | OTHER_DRAGGED => turn_cursor(event),
            SCROLL_WHEEL => turn_scroll(event),
            GESTURE => turn_scroll_gesture(event),
            DOCK_CONTROL => turn_dock_swipe(event),
            _ => {}
        }
        event
    }

    // ---- lifecycle ---------------------------------------------------------------

    fn set_enabled(enabled: bool) {
        let tap = TAP.lock();
        if *tap != 0 {
            unsafe { CGEventTapEnable(*tap as *mut c_void, enabled) };
        }
    }

    /// Trackpads to turn (the whole list; empty stops everything).
    pub fn set(transforms: Vec<PointerTransform>) {
        let mut wanted = WANTED.lock();
        if *wanted == transforms {
            return;
        }
        log::info!("trackpad rotation: {transforms:?}");
        *wanted = transforms;
        if wanted.is_empty() || RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        drop(wanted);
        let spawned = thread::Builder::new().name("trackpad-rotation".into()).spawn(run);
        if spawned.is_err() {
            RUNNING.store(false, Ordering::SeqCst);
        }
    }

    /// Stop receiving events right now (permission revoked).
    pub fn disable_now() {
        set_enabled(false);
    }

    /// App exit.
    pub fn stop() {
        WANTED.lock().clear();
        set_enabled(false);
    }

    fn run() {
        loop {
            // An event tap without Accessibility can stall system input.
            if crate::platform::permissions::tap_reenable_allowed() {
                run_tap();
            }
            let wanted = WANTED.lock();
            if wanted.is_empty() {
                // Under the lock, so a concurrent `set` starts a new thread.
                RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            drop(wanted);
            thread::sleep(CHECK);
        }
    }

    /// Runs the tap until nothing is to be turned or a permission is gone.
    fn run_tap() {
        let events = [MOUSE_MOVED, LEFT_DRAGGED, RIGHT_DRAGGED, OTHER_DRAGGED, SCROLL_WHEEL, GESTURE, DOCK_CONTROL]
            .into_iter()
            .fold(0u64, |mask, kind| mask | (1 << kind));
        unsafe {
            // Session level, default (modifying) tap, ahead of the others.
            let port = CGEventTapCreate(1, 0, 0, events, on_event, std::ptr::null_mut());
            if port.is_null() {
                log::warn!("trackpad rotation: event tap refused");
                return;
            }
            let mach = CFMachPort::wrap_under_create_rule(port as CFMachPortRef);
            let Ok(source) = mach.create_runloop_source(0) else {
                return;
            };
            let run_loop = CFRunLoop::get_current();
            run_loop.add_source(&source, kCFRunLoopCommonModes);
            *TAP.lock() = port as usize;
            // Default 0.25 s after a warp: later motion would arrive as one jump.
            CGSetLocalEventsSuppressionInterval(0.0);
            let mut watched = HashSet::new();
            watch_touches(&mut watched);
            CGEventTapEnable(port, true);
            log::info!("trackpad rotation: on");
            let mut checked = Instant::now();
            loop {
                CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, CHECK, false);
                if WANTED.lock().is_empty() || !crate::platform::permissions::tap_reenable_allowed() {
                    break;
                }
                if checked.elapsed() >= CHECK {
                    watch_touches(&mut watched);
                    checked = Instant::now();
                }
            }
            CGEventTapEnable(port, false);
            // Cleared before `mach` releases the port.
            *TAP.lock() = 0;
            run_loop.remove_source(&source, kCFRunLoopCommonModes);
            unwatch_touches();
            log::info!("trackpad rotation: off");
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{disable_now, sender_of, set, stop, trackpads};

#[cfg(not(target_os = "macos"))]
pub fn set(_transforms: Vec<PointerTransform>) {}
#[cfg(not(target_os = "macos"))]
pub fn disable_now() {}
#[cfg(not(target_os = "macos"))]
pub fn stop() {}
#[cfg(not(target_os = "macos"))]
pub fn trackpads() -> Vec<crate::platform::pointer_speed::PointingDevice> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{cursor_step, scroll_step, turn, turn_mask, turn_swipe, HORIZONTAL, VERTICAL};
    use crate::domain::profile::PointerTransform;

    #[test]
    fn clockwise_turn_sends_device_up_to_the_right() {
        assert_eq!(turn(90, 0.0, -1.0), (1.0, 0.0));
        assert_eq!(turn(90, 1.0, 0.0), (0.0, 1.0));
        assert_eq!(turn(270, 0.0, -1.0), (-1.0, 0.0));
        assert_eq!(turn(180, 2.0, 3.0), (-2.0, -3.0));
        assert_eq!(turn(0, 2.0, 3.0), (2.0, 3.0));
    }

    #[test]
    fn flips_and_axis_speeds_come_after_the_turn() {
        let t = PointerTransform {
            vid: 76,
            pid: 613,
            rotation: 90,
            flip_x: true,
            flip_y: false,
            scale_x: 2.0,
            scale_y: 3.0,
            scroll_x: 1.0,
            scroll_y: 1.0,
            invert_scroll_x: false,
            invert_scroll_y: false,
        };
        // Device up → screen right, flipped to left, at the X speed.
        assert_eq!(cursor_step(&t, 0.0, -1.0), (-2.0, 0.0));
        assert_eq!(cursor_step(&t, 1.0, 0.0).1, 3.0);
        // Scrolls turn but ignore the cursor flips / speeds; they take their own.
        assert_eq!(scroll_step(&t, 0.0, -1.0), (1.0, 0.0));
        let scroll = PointerTransform { scroll_y: 2.0, invert_scroll_x: true, ..t };
        assert_eq!(scroll_step(&scroll, 0.0, -1.0), (-1.0, 0.0));
        assert_eq!(scroll_step(&scroll, 1.0, 0.0), (0.0, 2.0));
    }

    #[test]
    fn swipes_agree_with_the_cursor() {
        // Device up (vertical, positive) → screen right (horizontal, positive).
        assert_eq!(turn_swipe(90, VERTICAL), Some((HORIZONTAL, 1.0)));
        assert_eq!(turn_swipe(90, HORIZONTAL), Some((VERTICAL, -1.0)));
        assert_eq!(turn_swipe(270, VERTICAL), Some((HORIZONTAL, -1.0)));
        assert_eq!(turn_swipe(180, HORIZONTAL), Some((HORIZONTAL, -1.0)));
        assert_eq!(turn_swipe(0, VERTICAL), None);
        // Pinch and other motions stay.
        assert_eq!(turn_swipe(90, 4), None);
    }

    #[test]
    fn swipe_direction_bits_turn_too() {
        assert_eq!(turn_mask(1, true, 1.0), 8); // up → right
        assert_eq!(turn_mask(8, true, -1.0), 2); // right → down
        assert_eq!(turn_mask(4, false, -1.0), 8); // left → right
        assert_eq!(turn_mask(0x10 | 2, true, 1.0), 0x10 | 4);
    }

    #[cfg(target_os = "macos")]
    mod events {
        use core_graphics::event::{CGEvent, ScrollEventUnit};
        use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
        use foreign_types::ForeignType;

        use super::super::imp::{trackpads, turn_scroll_fields, turn_swipe_fields};

        fn source() -> CGEventSource {
            CGEventSource::new(CGEventSourceStateID::Private).unwrap()
        }

        #[test]
        fn scroll_axes_are_exchanged() {
            let event = CGEvent::new_scroll_event(source(), ScrollEventUnit::PIXEL, 2, 10, 3, 0).unwrap();
            unsafe { turn_scroll_fields(event.as_ptr().cast(), 90) };
            assert_eq!(event.get_integer_value_field(96), 3);
            assert_eq!(event.get_integer_value_field(97), -10);
        }

        #[test]
        fn swipe_changes_axis_and_keeps_progress() {
            let event = CGEvent::new(source()).unwrap();
            event.set_integer_value_field(55, 30);
            event.set_integer_value_field(110, 23);
            event.set_integer_value_field(123, 1);
            event.set_double_value_field(124, 0.5);
            event.set_double_value_field(129, 2.0);
            unsafe { turn_swipe_fields(event.as_ptr().cast(), 90) };
            assert_eq!(event.get_integer_value_field(123), 2);
            assert_eq!(event.get_double_value_field(124), -0.5);
            assert_eq!(event.get_double_value_field(130), -2.0);
        }

        #[test]
        #[ignore = "manual: lists the pointing devices connected now"]
        fn diag_pointing_devices() {
            for device in crate::platform::pointer_speed::mice().into_iter().chain(trackpads()) {
                println!("LISTED {device:?}");
            }
        }
    }
}
