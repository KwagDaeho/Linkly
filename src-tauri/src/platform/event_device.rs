//! Which device sent a CGEvent (`vid-pid` device key, as in the profile).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::LazyLock;

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use parking_lot::Mutex;

use super::{hid_helper, input_sources, keyboards, trackpad_rotation};

/// Karabiner's virtual devices, which replay what the HID helper seized.
const VIRTUAL_VENDOR: i64 = 0x16c0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IORegistryEntryIDMatching(id: u64) -> *const c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *const c_void) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFStringRef,
        allocator: *const c_void,
        options: u32,
    ) -> CFTypeRef;
    fn IOObjectRelease(object: u32) -> i32;
}

const SOURCE_PID: u32 = 41;

/// The connected mouse whose buttons the HID worker reads (combos included).
static CATALOG: Mutex<Option<String>> = Mutex::new(None);

pub fn set_catalog_device(key: Option<String>) {
    *CATALOG.lock() = key;
}

/// A device's click the HID worker does not see: the event tap has to track it.
pub fn is_tap_only_click(event: *mut c_void) -> bool {
    if unsafe { CGEventGetIntegerValueField(event, SOURCE_PID) } != 0 {
        return false;
    }
    let Some(catalog) = CATALOG.lock().clone() else {
        return true;
    };
    device_key(event, true).is_some_and(|device| device != catalog)
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
}

/// (vendor, product) of a HID service. Registry ids are never reused, so cached.
fn ids_of(sender: u64) -> Option<(i64, i64)> {
    static KNOWN: LazyLock<Mutex<HashMap<u64, (i64, i64)>>> = LazyLock::new(Default::default);
    if let Some(ids) = KNOWN.lock().get(&sender) {
        return Some(*ids);
    }
    let int = |service: u32, key: &str| unsafe {
        let key = CFString::new(key);
        let value =
            IORegistryEntryCreateCFProperty(service, key.as_concrete_TypeRef(), std::ptr::null(), 0);
        if value.is_null() {
            return None;
        }
        CFType::wrap_under_create_rule(value).downcast::<CFNumber>()?.to_i64()
    };
    let ids = unsafe {
        let service = IOServiceGetMatchingService(0, IORegistryEntryIDMatching(sender));
        if service == 0 {
            return None;
        }
        let ids = int(service, "VendorID").zip(int(service, "ProductID"));
        IOObjectRelease(service);
        ids?
    };
    KNOWN.lock().insert(sender, ids);
    Some(ids)
}

/// `pointer`: a click or scroll (else a key).
pub fn device_key(event: *mut c_void, pointer: bool) -> Option<String> {
    // Sent by an app, not a device.
    if unsafe { CGEventGetIntegerValueField(event, SOURCE_PID) } != 0 {
        return None;
    }
    let sender = unsafe { trackpad_rotation::sender_of(event) };
    let ids = if sender == 0 { None } else { ids_of(sender) };
    match ids {
        Some((vid, pid)) if vid != VIRTUAL_VENDOR => Some(format!("{vid}-{pid}")),
        Some(_) if pointer => hid_helper::active_pointer(),
        None if pointer => input_sources::button_device(),
        // Media key events carry no sender.
        _ => keyboards::last_edge_device(),
    }
}
