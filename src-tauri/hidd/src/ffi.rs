//! IOKit, Security and driver-client bindings.

use std::ffi::c_void;

pub type IOHIDManagerRef = *mut c_void;
pub type IOHIDDeviceRef = *mut c_void;
pub type IOHIDValueRef = *mut c_void;
pub type IOReturn = i32;
pub type DeviceCallback = extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDDeviceRef);
pub type ValueCallback = extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDValueRef);
/// (context, result, sender, type, report id, report, length)
pub type ReportCallback =
    extern "C" fn(*mut c_void, IOReturn, *mut c_void, u32, u32, *mut u8, isize);

/// Devices the manager matches are not opened or scheduled by it.
pub const MANAGER_INDEPENDENT_DEVICES: u32 = 0x8;
pub const OPTIONS_SEIZE: u32 = 0x1;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    pub fn IOHIDManagerCreate(allocator: *const c_void, options: u32) -> IOHIDManagerRef;
    pub fn IOHIDManagerSetDeviceMatchingMultiple(manager: IOHIDManagerRef, multiple: *const c_void);
    pub fn IOHIDManagerRegisterDeviceMatchingCallback(
        manager: IOHIDManagerRef,
        callback: DeviceCallback,
        context: *mut c_void,
    );
    pub fn IOHIDManagerRegisterDeviceRemovalCallback(
        manager: IOHIDManagerRef,
        callback: DeviceCallback,
        context: *mut c_void,
    );
    pub fn IOHIDManagerScheduleWithRunLoop(
        manager: IOHIDManagerRef,
        run_loop: *const c_void,
        mode: *const c_void,
    );
    pub fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> IOReturn;
    pub fn IOHIDDeviceGetProperty(device: IOHIDDeviceRef, key: *const c_void) -> *const c_void;
    pub fn IOHIDDeviceOpen(device: IOHIDDeviceRef, options: u32) -> IOReturn;
    pub fn IOHIDDeviceClose(device: IOHIDDeviceRef, options: u32) -> IOReturn;
    pub fn IOHIDDeviceRegisterInputValueCallback(
        device: IOHIDDeviceRef,
        callback: Option<ValueCallback>,
        context: *mut c_void,
    );
    pub fn IOHIDDeviceRegisterInputReportCallback(
        device: IOHIDDeviceRef,
        report: *mut u8,
        report_length: isize,
        callback: Option<ReportCallback>,
        context: *mut c_void,
    );
    pub fn IOHIDDeviceScheduleWithRunLoop(
        device: IOHIDDeviceRef,
        run_loop: *const c_void,
        mode: *const c_void,
    );
    pub fn IOHIDDeviceUnscheduleFromRunLoop(
        device: IOHIDDeviceRef,
        run_loop: *const c_void,
        mode: *const c_void,
    );
    /// `kIOHIDRequestTypeListenEvent` = 1; returns `kIOHIDAccessTypeGranted` (0) when allowed.
    pub fn IOHIDCheckAccess(request: u32) -> u32;
    /// Lists the process under Input Monitoring (no prompt for a daemon).
    pub fn IOHIDRequestAccess(request: u32) -> bool;
    pub fn IOHIDValueGetElement(value: IOHIDValueRef) -> *mut c_void;
    pub fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> isize;
    pub fn IOHIDElementGetUsagePage(element: *mut c_void) -> u32;
    pub fn IOHIDElementGetUsage(element: *mut c_void) -> u32;
}

/// `kCFRunLoopBeforeWaiting`.
pub const RUN_LOOP_BEFORE_WAITING: usize = 1 << 5;
/// (observer, activity, info)
pub type ObserverCallback = extern "C" fn(*mut c_void, usize, *mut c_void);

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub fn CFRunLoopObserverCreate(
        allocator: *const c_void,
        activities: usize,
        repeats: u8,
        order: isize,
        callout: ObserverCallback,
        context: *mut c_void,
    ) -> *mut c_void;
    pub fn CFRunLoopAddObserver(run_loop: *const c_void, observer: *mut c_void, mode: *const c_void);
}

extern "C" {
    pub fn vhid_start();
    pub fn vhid_stop();
    pub fn vhid_keyboard_ready() -> bool;
    pub fn vhid_pointing_ready() -> bool;
    pub fn vhid_set_pointing(wanted: bool);
    pub fn vhid_post_pointing(buttons: u32, x: i8, y: i8, vertical: i8, horizontal: i8);
    pub fn vhid_driver_activated() -> bool;
    pub fn vhid_driver_connected() -> bool;
    pub fn vhid_version_mismatched() -> bool;
    pub fn vhid_post_keyboard(modifiers: u8, keys: *const u16, count: usize);
    pub fn vhid_post_consumer(keys: *const u16, count: usize);
    pub fn vhid_post_top_case(keys: *const u16, count: usize);
    pub fn vhid_post_apple_keyboard(keys: *const u16, count: usize);
}

/// Send the merged reports to the virtual keyboard.
pub fn access_granted() -> bool {
    unsafe { IOHIDCheckAccess(1) == 0 }
}

pub fn post(reports: &crate::keystate::Reports) {
    unsafe {
        vhid_post_keyboard(reports.modifiers, reports.keys.as_ptr(), reports.keys.len());
        vhid_post_consumer(reports.consumer.as_ptr(), reports.consumer.len());
        vhid_post_top_case(reports.top_case.as_ptr(), reports.top_case.len());
        vhid_post_apple_keyboard(reports.apple_keyboard.as_ptr(), reports.apple_keyboard.len());
    }
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecGuestAttributePid: *const c_void;
    fn SecCodeCopyGuestWithAttributes(
        host: *const c_void,
        attributes: *const c_void,
        flags: u32,
        guest: *mut *const c_void,
    ) -> i32;
    fn SecRequirementCreateWithString(
        text: *const c_void,
        flags: u32,
        requirement: *mut *const c_void,
    ) -> i32;
    fn SecCodeCheckValidity(code: *const c_void, flags: u32, requirement: *const c_void) -> i32;
}

/// Whether process `pid` is validly signed and satisfies `requirement`.
pub fn process_satisfies(pid: i32, requirement: &str) -> bool {
    use core_foundation::base::{CFRelease, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    unsafe {
        let key = core_foundation::string::CFString::wrap_under_get_rule(kSecGuestAttributePid as _);
        let attributes = CFDictionary::from_CFType_pairs(&[(key, CFNumber::from(pid))]);
        let mut code = std::ptr::null();
        if SecCodeCopyGuestWithAttributes(
            std::ptr::null(),
            attributes.as_concrete_TypeRef() as _,
            0,
            &mut code,
        ) != 0
            || code.is_null()
        {
            return false;
        }
        let text = CFString::new(requirement);
        let mut req = std::ptr::null();
        let ok = SecRequirementCreateWithString(text.as_concrete_TypeRef() as _, 0, &mut req) == 0
            && !req.is_null()
            && SecCodeCheckValidity(code, 0, req) == 0;
        if !req.is_null() {
            CFRelease(req);
        }
        CFRelease(code);
        ok
    }
}
