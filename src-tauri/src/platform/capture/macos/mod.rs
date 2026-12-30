#[cfg(target_os = "macos")]
mod combo;
#[cfg(target_os = "macos")]
mod keycodes;
#[cfg(target_os = "macos")]
mod device_input;
#[cfg(target_os = "macos")]
mod shortcut;
#[cfg(target_os = "macos")]
mod tap;
#[cfg(target_os = "macos")]
mod viewer;

#[cfg(target_os = "macos")]
pub(crate) use combo::{emit_combo_preview, note_capture_token};
pub use combo::clear_combo_held;

/// Trigger name the event tap reports for `code` (`Activator::Key`).
pub fn activator_name_for_keycode(code: u16) -> String {
    crate::domain::modifier::side_name_from_keycode(code)
        .map(str::to_string)
        .unwrap_or_else(|| keycodes::key_activator_name(code))
}

/// Re-enable after macOS disabled the tap — only while still trusted. Re-enabling a tap
/// after Accessibility was revoked wedges all keyboard/mouse input system-wide.
#[cfg(target_os = "macos")]
pub(crate) fn reenable_key_capture_tap() {
    if crate::platform::permissions::tap_reenable_allowed() {
        set_key_capture_tap_enabled(true);
    }
}

/// Stop the watch tap from receiving events right now (no thread join).
#[cfg(target_os = "macos")]
pub fn disable_key_capture_tap_now() {
    set_key_capture_tap_enabled(false);
}

#[cfg(target_os = "macos")]
fn set_key_capture_tap_enabled(enabled: bool) {
    use core_foundation::mach_port::CFMachPortRef;
    use std::sync::atomic::Ordering;

    use super::session::KEY_CAPTURE_TAP_PORT;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    }

    let port = KEY_CAPTURE_TAP_PORT.load(Ordering::SeqCst);
    if !port.is_null() {
        unsafe { CGEventTapEnable(port as CFMachPortRef, enabled) };
    }
}

#[cfg(target_os = "macos")]
mod tap_thread {
    use parking_lot::Mutex;
    use std::sync::atomic::AtomicPtr;
    use std::thread::JoinHandle;

    pub(super) static TAP_RUNLOOP: AtomicPtr<std::ffi::c_void> =
        AtomicPtr::new(std::ptr::null_mut());
    pub(super) static TAP_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
}

#[cfg(target_os = "macos")]
pub fn ensure_tap_thread() {
    use core_foundation::base::TCFType;
    use core_foundation::mach_port::{CFMachPort, CFMachPortRef};
    use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    use super::session::{KEY_CAPTURE_TAP_PORT, TAP_STARTED};
    use tap_thread::{TAP_RUNLOOP, TAP_THREAD};
    use keycodes::{
        mask_bit, CGEventMask, CGEventRef, CGEventTapProxy, LEFT_DOWN, LEFT_UP, OTHER_DOWN,
        OTHER_UP, RIGHT_DOWN, RIGHT_UP, KEY_DOWN, KEY_UP, FLAGS_CHANGED,
    };
    use tap::tap_callback;

    type CGEventTapCallback = unsafe extern "C" fn(
        CGEventTapProxy,
        u32,
        CGEventRef,
        *mut c_void,
    ) -> CGEventRef;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            eventsOfInterest: CGEventMask,
            callback: CGEventTapCallback,
            userInfo: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    }

    // An event tap without Accessibility can stall system input.
    if !crate::platform::permissions::event_tap_allowed() {
        return;
    }
    if TAP_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let handle = std::thread::Builder::new()
        .name("key-capture-tap".into())
        .spawn(|| {
            const SCROLL_WHEEL: u32 = 22;
            const MOUSE_MOVED: u32 = 5;
            const LEFT_MOUSE_DRAGGED: u32 = 6;
            const RIGHT_MOUSE_DRAGGED: u32 = 7;
            const OTHER_MOUSE_DRAGGED: u32 = 27;
            let events = mask_bit(KEY_DOWN)
                | mask_bit(KEY_UP)
                | mask_bit(FLAGS_CHANGED)
                | mask_bit(LEFT_DOWN)
                | mask_bit(LEFT_UP)
                | mask_bit(RIGHT_DOWN)
                | mask_bit(RIGHT_UP)
                | mask_bit(OTHER_DOWN)
                | mask_bit(OTHER_UP)
                | mask_bit(SCROLL_WHEEL)
                | mask_bit(MOUSE_MOVED)
                | mask_bit(LEFT_MOUSE_DRAGGED)
                | mask_bit(RIGHT_MOUSE_DRAGGED)
                | mask_bit(OTHER_MOUSE_DRAGGED)
                | mask_bit(keycodes::SYSTEM_DEFINED);
            let port = unsafe {
                CGEventTapCreate(
                    0,
                    0,
                    0,
                    events,
                    tap_callback,
                    std::ptr::null_mut(),
                )
            };
            if port.is_null() {
                log::warn!("key-capture tap failed — grant Accessibility / Input Monitoring");
                TAP_STARTED.store(false, Ordering::SeqCst);
                return;
            }

            KEY_CAPTURE_TAP_PORT.store(port as *mut c_void, Ordering::SeqCst);

            let mach = unsafe { CFMachPort::wrap_under_create_rule(port) };
            match mach.create_runloop_source(0) {
                Ok(source) => {
                    let rl = CFRunLoop::get_current();
                    TAP_RUNLOOP.store(
                        rl.as_CFTypeRef() as *mut c_void,
                        Ordering::SeqCst,
                    );
                    rl.add_source(&source, unsafe { kCFRunLoopCommonModes });
                    unsafe { CGEventTapEnable(port, true) };
                    log::info!("key-capture event tap ready");
                    CFRunLoop::run_current();
                    // Null the port before `mach` releases it (no CGEventTapEnable on a freed port).
                    KEY_CAPTURE_TAP_PORT.store(std::ptr::null_mut(), Ordering::SeqCst);
                    let _keep = (mach, source);
                }
                Err(()) => {
                    log::warn!("key-capture tap runloop source failed");
                }
            }

            TAP_RUNLOOP.store(std::ptr::null_mut(), Ordering::SeqCst);
            KEY_CAPTURE_TAP_PORT.store(std::ptr::null_mut(), Ordering::SeqCst);
            TAP_STARTED.store(false, Ordering::SeqCst);
        })
        .expect("spawn key-capture-tap");
    *TAP_THREAD.lock() = Some(handle);
}

#[cfg(target_os = "macos")]
pub fn stop_tap_thread() {
    use core_foundation::base::TCFType;
    use core_foundation::runloop::{CFRunLoop, CFRunLoopRef};
    use std::sync::atomic::Ordering;

    use tap_thread::{TAP_RUNLOOP, TAP_THREAD};

    let rl = TAP_RUNLOOP.load(Ordering::SeqCst);
    if !rl.is_null() {
        unsafe {
            let run_loop =
                CFRunLoop::wrap_under_get_rule(rl as CFRunLoopRef);
            run_loop.stop();
        }
    }
    if let Some(handle) = TAP_THREAD.lock().take() {
        let _ = handle.join();
    }
}

#[cfg(not(target_os = "macos"))]
pub fn ensure_tap_thread() {}

#[cfg(not(target_os = "macos"))]
pub fn stop_tap_thread() {}

#[cfg(not(target_os = "macos"))]
pub fn clear_combo_held() {}

#[cfg(not(target_os = "macos"))]
pub fn combo_held_parts() -> (Vec<String>, Vec<String>) {
    (Vec::new(), Vec::new())
}
