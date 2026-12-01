//! Swallow native mouse-button events while a remapped catalog button is down,
//! and drop OS ScrollWheel echoes of catalog wheel/pan while we re-inject from HID.
//!
//! Shared HID keeps WindowServer cursor ownership (Dock auto-hide). Remapped
//! L/R/M/… would double-fire unless OS clicks are deleted here.
//!
//! Scroll invert/speed is applied in `inject` from HID reports (same path as
//! custom scroll actions). This tap only deletes the OS echo when armed by HID
//! so the trackpad (never armed) stays untouched — including momentum.

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicU8, Ordering};
use std::thread::{self, JoinHandle};

use core_foundation::mach_port::CFMachPort;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::EventField;
use parking_lot::Mutex;

use crate::domain::remap::{BIT_BACK, BIT_FORWARD, BIT_LEFT, BIT_MIDDLE, BIT_RIGHT};

static SUPPRESS_MASK: AtomicU8 = AtomicU8::new(0);
static GRACE_MASK: AtomicU8 = AtomicU8::new(0);
static GRACE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
const CLICK_SUPPRESS_GRACE_MS: u64 = 96;
/// When we synthesize mouse-down, OS still posts *MouseDragged — suppress those
/// so `inject::move_by` owns the stream. Plain `MouseMoved` (trackpad) stays.
static SUPPRESS_MOTION: AtomicBool = AtomicBool::new(false);
/// While set, MouseMoved is rewritten to this point (ball-scroll pin).
static CURSOR_LOCK: AtomicBool = AtomicBool::new(false);
static CURSOR_LOCK_X: AtomicU64 = AtomicU64::new(0);
static CURSOR_LOCK_Y: AtomicU64 = AtomicU64::new(0);
/// Drop OS ScrollWheel until this unix-ms (set when HID reports catalog wheel/pan).
static SCROLL_ARM_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

static TAP_RUNNING: AtomicBool = AtomicBool::new(false);
static TAP_PORT: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static TAP_RUNLOOP: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static TAP_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

const EVENT_SCROLL_WHEEL: u32 = 22;
const EVENT_MOUSE_MOVED: u32 = 5;
const EVENT_LEFT_DOWN: u32 = 1;
const EVENT_LEFT_UP: u32 = 2;
const EVENT_RIGHT_DOWN: u32 = 3;
const EVENT_RIGHT_UP: u32 = 4;
const EVENT_LEFT_DRAGGED: u32 = 6;
const EVENT_RIGHT_DRAGGED: u32 = 7;
const EVENT_OTHER_DOWN: u32 = 25;
const EVENT_OTHER_UP: u32 = 26;
const EVENT_OTHER_DRAGGED: u32 = 27;
const FIELD_SCROLL_MOMENTUM_PHASE: u32 = 123;

fn now_ms() -> u64 {
    crate::clock::unix_ms() as u64
}

pub fn set_suppress_mask(mask: u8) {
    SUPPRESS_MASK.store(mask, Ordering::SeqCst);
}

/// After a remapped catalog button releases, OS clicks can lag HID by a few ms.
pub fn arm_catalog_click_grace(bits: u8) {
    if bits == 0 {
        return;
    }
    GRACE_MASK.store(bits, Ordering::SeqCst);
    GRACE_UNTIL_MS.store(
        now_ms().saturating_add(CLICK_SUPPRESS_GRACE_MS),
        Ordering::SeqCst,
    );
}

fn effective_suppress_mask() -> u8 {
    let base = SUPPRESS_MASK.load(Ordering::SeqCst);
    if now_ms() <= GRACE_UNTIL_MS.load(Ordering::SeqCst) {
        return base | GRACE_MASK.load(Ordering::SeqCst);
    }
    GRACE_MASK.store(0, Ordering::SeqCst);
    base
}

pub fn set_suppress_motion(suppress: bool) {
    SUPPRESS_MOTION.store(suppress, Ordering::SeqCst);
}

pub fn set_cursor_lock(point: Option<(f64, f64)>) {
    if let Some((x, y)) = point {
        CURSOR_LOCK_X.store(x.to_bits(), Ordering::SeqCst);
        CURSOR_LOCK_Y.store(y.to_bits(), Ordering::SeqCst);
        CURSOR_LOCK.store(true, Ordering::SeqCst);
    } else {
        CURSOR_LOCK.store(false, Ordering::SeqCst);
    }
}

fn cursor_lock_point() -> Option<(f64, f64)> {
    if CURSOR_LOCK.load(Ordering::SeqCst) {
        Some((
            f64::from_bits(CURSOR_LOCK_X.load(Ordering::SeqCst)),
            f64::from_bits(CURSOR_LOCK_Y.load(Ordering::SeqCst)),
        ))
    } else {
        None
    }
}

/// True while our tap is dropping OS events for this physical catalog button.
pub fn os_button_suppressed(id: crate::domain::device::ButtonId) -> bool {
    use crate::domain::device::ButtonId;
    let mask = effective_suppress_mask();
    let bit = match id {
        ButtonId::Left => BIT_LEFT,
        ButtonId::Right => BIT_RIGHT,
        ButtonId::Middle => BIT_MIDDLE,
        ButtonId::Back => BIT_BACK,
        ButtonId::Forward => BIT_FORWARD,
        _ => return false,
    };
    mask & bit != 0
}

/// True while our tap is dropping OS events for this synthetic mouse button.
pub fn os_mouse_button_suppressed(button: &crate::domain::profile::MouseClickButton) -> bool {
    use crate::domain::profile::MouseClickButton;
    let mask = effective_suppress_mask();
    let bit = match button {
        MouseClickButton::Left => BIT_LEFT,
        MouseClickButton::Right => BIT_RIGHT,
        MouseClickButton::Middle => BIT_MIDDLE,
        MouseClickButton::Back => BIT_BACK,
        MouseClickButton::Forward => BIT_FORWARD,
        MouseClickButton::Other { .. } => return false,
    };
    mask & bit != 0
}

/// Session lifecycle hook from the engine (clears scroll-echo arm when inactive).
pub fn sync_scroll_transform(active: bool) {
    if !active {
        SCROLL_ARM_UNTIL_MS.store(0, Ordering::SeqCst);
    }
}

/// Call when we will inject catalog wheel/pan ourselves — drop the OS copy briefly.
pub fn arm_catalog_scroll_echo_suppress() {
    SCROLL_ARM_UNTIL_MS.store(now_ms().saturating_add(150), Ordering::SeqCst);
}

pub fn clear_suppress() {
    SUPPRESS_MASK.store(0, Ordering::SeqCst);
    GRACE_MASK.store(0, Ordering::SeqCst);
    GRACE_UNTIL_MS.store(0, Ordering::SeqCst);
    SUPPRESS_MOTION.store(false, Ordering::SeqCst);
    CURSOR_LOCK.store(false, Ordering::SeqCst);
    SCROLL_ARM_UNTIL_MS.store(0, Ordering::SeqCst);
}

fn scroll_echo_armed() -> bool {
    now_ms() <= SCROLL_ARM_UNTIL_MS.load(Ordering::SeqCst)
}

fn should_suppress(etype: u32, button_number: i64) -> bool {
    if SUPPRESS_MOTION.load(Ordering::SeqCst)
        && matches!(
            etype,
            EVENT_LEFT_DRAGGED | EVENT_RIGHT_DRAGGED | EVENT_OTHER_DRAGGED
        )
    {
        return true;
    }
    let mask = effective_suppress_mask();
    if mask == 0 {
        return false;
    }
    match etype {
        1 | 2 | 6 => mask & BIT_LEFT != 0,
        3 | 4 => mask & BIT_RIGHT != 0,
        // Do not swallow RightMouseDragged (7): trackpad moves while a ghost
        // right-down would otherwise freeze until RB release.
        25 | 26 | 27 => match button_number {
            2 => mask & BIT_MIDDLE != 0,
            3 => mask & BIT_BACK != 0,
            4 => mask & BIT_FORWARD != 0,
            _ => false,
        },
        _ => false,
    }
}

const FIELD_SCROLL_IS_CONTINUOUS: u32 = 88;
const FIELD_SCROLL_DELTA_AXIS_1: u32 = 11;
const FIELD_SCROLL_DELTA_AXIS_2: u32 = 12;
const FIELD_SCROLL_FIXED_AXIS_1: u32 = 93;
const FIELD_SCROLL_FIXED_AXIS_2: u32 = 94;
const FIELD_SCROLL_POINT_AXIS_1: u32 = 96;
const FIELD_SCROLL_POINT_AXIS_2: u32 = 97;
const FIELD_SCROLL_PHASE: u32 = 99;
/// `kCGEventSourceUnixProcessID`.
const FIELD_SOURCE_PID: u32 = 41;

/// Mouse tab cursor speed (x, y) and acceleration, applied to every device here.
static POINTER_SPEED: parking_lot::Mutex<(f64, f64, bool)> =
    parking_lot::Mutex::new((1.0, 1.0, true));

/// Mouse tab scroll speed / invert, applied to every mouse's wheel here.
static WHEEL: parking_lot::Mutex<(f64, f64, bool, bool)> =
    parking_lot::Mutex::new((1.0, 1.0, false, false));

/// Called whenever the profile changes.
pub fn sync_wheel_settings(pointer: &crate::domain::profile::PointerSettings) {
    *POINTER_SPEED.lock() = (pointer.speed_x(), pointer.speed_y(), pointer.acceleration);
    *WHEEL.lock() = (
        pointer.scroll_vertical(),
        pointer.scroll_horizontal(),
        pointer.invert_vertical(),
        pointer.invert_horizontal(),
    );
}

/// Scale / invert a real mouse wheel event in place. Trackpad (gesture or momentum
/// phases) and Linkly's own injected scrolls are left alone — the catalog trackball's
/// wheel is re-injected from HID with the same settings.
fn transform_mouse_wheel(event: *mut std::ffi::c_void) {
    let (speed_v, speed_h, invert_v, invert_h) = *WHEEL.lock();
    if speed_v == 1.0 && speed_h == 1.0 && !invert_v && !invert_h {
        return;
    }
    unsafe {
        if CGEventGetIntegerValueField(event, FIELD_SCROLL_PHASE) != 0
            || CGEventGetIntegerValueField(event, FIELD_SCROLL_MOMENTUM_PHASE) != 0
            || CGEventGetIntegerValueField(event, FIELD_SOURCE_PID) == i64::from(std::process::id())
        {
            return;
        }
        let v = if invert_v { -speed_v } else { speed_v };
        let h = if invert_h { -speed_h } else { speed_h };
        scale_int_field(event, FIELD_SCROLL_DELTA_AXIS_1, v);
        scale_int_field(event, FIELD_SCROLL_POINT_AXIS_1, v);
        scale_double_field(event, FIELD_SCROLL_FIXED_AXIS_1, v);
        scale_int_field(event, FIELD_SCROLL_DELTA_AXIS_2, h);
        scale_int_field(event, FIELD_SCROLL_POINT_AXIS_2, h);
        scale_double_field(event, FIELD_SCROLL_FIXED_AXIS_2, h);
    }
}

/// Integer deltas keep at least one unit so slow speeds still scroll.
unsafe fn scale_int_field(event: *mut std::ffi::c_void, field: u32, factor: f64) {
    let raw = CGEventGetIntegerValueField(event, field);
    if raw == 0 {
        return;
    }
    let mut scaled = (raw as f64 * factor).round() as i64;
    if scaled == 0 {
        scaled = if (raw as f64 * factor) >= 0.0 { 1 } else { -1 };
    }
    CGEventSetIntegerValueField(event, field, scaled);
}

unsafe fn scale_double_field(event: *mut std::ffi::c_void, field: u32, factor: f64) {
    let raw = CGEventGetDoubleValueField(event, field);
    if raw != 0.0 {
        CGEventSetDoubleValueField(event, field, raw * factor);
    }
}
/// `kCGMouseEventDeltaX` / `kCGMouseEventDeltaY`.
const FIELD_MOUSE_DELTA_X: u32 = 4;
const FIELD_MOUSE_DELTA_Y: u32 = 5;

/// The OS echo of a catalog wheel notch is a discrete, non-momentum event. Continuous
/// events (Linkly's own ball scroll, trackpads) must pass even while armed — dropping
/// them made ball scroll go dead for a moment after any wheel use.
fn should_drop_scroll_echo(event: *mut std::ffi::c_void) -> bool {
    if !scroll_echo_armed() {
        return false;
    }
    let momentum = unsafe { CGEventGetIntegerValueField(event, FIELD_SCROLL_MOMENTUM_PHASE) };
    let continuous = unsafe { CGEventGetIntegerValueField(event, FIELD_SCROLL_IS_CONTINUOUS) };
    momentum == 0 && continuous == 0
}

/// catalog wheel is discrete HID. Trackpad is continuous / momentum — leave it.
fn should_drop_catalog_wheel_during_ball_scroll(event: *mut std::ffi::c_void) -> bool {
    if !crate::domain::ball_scroll::is_active() {
        return false;
    }
    let momentum = unsafe { CGEventGetIntegerValueField(event, FIELD_SCROLL_MOMENTUM_PHASE) };
    if momentum != 0 {
        return false;
    }
    let continuous =
        unsafe { CGEventGetIntegerValueField(event, FIELD_SCROLL_IS_CONTINUOUS) };
    continuous == 0
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: unsafe extern "C" fn(
            proxy: *mut std::ffi::c_void,
            etype: u32,
            event: *mut std::ffi::c_void,
            user_info: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void,
        user_info: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    fn CGEventTapEnable(tap: *mut std::ffi::c_void, enable: bool);
    fn CGEventGetIntegerValueField(event: *mut std::ffi::c_void, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: *mut std::ffi::c_void, field: u32, value: i64);
    fn CGEventSetDoubleValueField(event: *mut std::ffi::c_void, field: u32, value: f64);
    fn CGEventGetDoubleValueField(event: *mut std::ffi::c_void, field: u32) -> f64;
    fn CGEventSetLocation(event: *mut std::ffi::c_void, point: core_graphics::geometry::CGPoint);
}

unsafe extern "C" fn tap_callback(
    _proxy: *mut std::ffi::c_void,
    etype: u32,
    event: *mut std::ffi::c_void,
    _user_info: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    let _pool = crate::platform::autorelease::Pool::new();
    if etype == 0xFFFF_FFFE || etype == 0xFFFF_FFFF {
        // Never re-enable once Accessibility is gone — that wedges system input.
        if crate::platform::permissions::tap_reenable_allowed() {
            set_tap_enabled(true);
        }
        return event;
    }

    if matches!(
        etype,
        EVENT_MOUSE_MOVED | EVENT_LEFT_DRAGGED | EVENT_RIGHT_DRAGGED | EVENT_OTHER_DRAGGED
    ) {
        if crate::platform::inject::restore_cursor_active() {
            crate::platform::inject::maintain_restored_cursor();
            return std::ptr::null_mut();
        }
        if cursor_lock_point().is_some() {
            // Ball scroll: any pointing device's motion becomes scroll.
            if crate::domain::ball_scroll::is_active() {
                let dx = unsafe { CGEventGetIntegerValueField(event, FIELD_MOUSE_DELTA_X) };
                let dy = unsafe { CGEventGetIntegerValueField(event, FIELD_MOUSE_DELTA_Y) };
                crate::platform::inject::scroll_ball(
                    dx.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16,
                    dy.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16,
                    &crate::domain::ball_scroll::current_settings(),
                );
            }
            crate::platform::inject::keep_pinned_cursor();
            return std::ptr::null_mut();
        }
    }

    if etype == EVENT_SCROLL_WHEEL {
        if should_drop_catalog_wheel_during_ball_scroll(event) {
            return std::ptr::null_mut();
        }

        if let Some((x, y)) = cursor_lock_point() {
            pin_mouse_event(event, x, y);
            return event;
        }
        if should_drop_scroll_echo(event) {
            return std::ptr::null_mut();
        }
        transform_mouse_wheel(event);
        return event;
    }

    if let Some((x, y)) = cursor_lock_point() {
        if matches!(
            etype,
            EVENT_MOUSE_MOVED | EVENT_LEFT_DRAGGED | EVENT_RIGHT_DRAGGED | EVENT_OTHER_DRAGGED
        ) {
            crate::platform::inject::keep_pinned_cursor();
            return std::ptr::null_mut();
        }
        if matches!(
            etype,
            EVENT_LEFT_DOWN
                | EVENT_LEFT_UP
                | EVENT_RIGHT_DOWN
                | EVENT_RIGHT_UP
                | EVENT_OTHER_DOWN
                | EVENT_OTHER_UP
        ) {
            pin_mouse_event(event, x, y);
            return event;
        }
    }

    let button = unsafe { CGEventGetIntegerValueField(event, EventField::MOUSE_EVENT_BUTTON_NUMBER) };
    if should_suppress(etype, button) {
        return std::ptr::null_mut();
    }
    if matches!(
        etype,
        EVENT_MOUSE_MOVED | EVENT_LEFT_DRAGGED | EVENT_RIGHT_DRAGGED | EVENT_OTHER_DRAGGED
    ) {
        apply_pointer_speed(event);
    }
    event
}

/// Mouse tab cursor speed / acceleration for every pointing device: the OS moves the
/// cursor by the raw delta; add the difference to the scaled delta (speed ≥ 1).
fn apply_pointer_speed(event: *mut std::ffi::c_void) {
    let (speed_x, speed_y, acceleration) = {
        let s = *POINTER_SPEED.lock();
        (s.0, s.1, s.2)
    };
    if speed_x == 1.0 && speed_y == 1.0 && acceleration {
        return;
    }
    unsafe {
        // Linkly's own moves (incl. these extras) come back through this tap.
        if CGEventGetIntegerValueField(event, FIELD_SOURCE_PID) == i64::from(std::process::id()) {
            return;
        }
    }
    if crate::domain::ball_scroll::ignore_ball_pointer_motion() {
        return;
    }
    let raw_x = unsafe { CGEventGetDoubleValueField(event, EventField::MOUSE_EVENT_DELTA_X) };
    let raw_y = unsafe { CGEventGetDoubleValueField(event, EventField::MOUSE_EVENT_DELTA_Y) };
    if raw_x == 0.0 && raw_y == 0.0 {
        return;
    }
    let mut dx = raw_x * speed_x;
    let mut dy = raw_y * speed_y;
    if !acceleration {
        // Same damping as before: flatten fast flicks.
        let mag = (dx * dx + dy * dy).sqrt();
        if mag > 10.0 {
            let flatten = (10.0 / mag).sqrt().clamp(0.5, 1.0);
            dx *= flatten;
            dy *= flatten;
        }
    }
    let (extra_x, extra_y) = (dx - raw_x, dy - raw_y);
    if extra_x.abs() >= 0.01 || extra_y.abs() >= 0.01 {
        crate::platform::inject::move_by(extra_x, extra_y);
    }
}

fn pin_mouse_event(event: *mut std::ffi::c_void, x: f64, y: f64) {
    unsafe {
        CGEventSetLocation(event, core_graphics::geometry::CGPoint::new(x, y));
        CGEventSetDoubleValueField(event, EventField::MOUSE_EVENT_DELTA_X, 0.0);
        CGEventSetDoubleValueField(event, EventField::MOUSE_EVENT_DELTA_Y, 0.0);
        CGEventSetIntegerValueField(event, EventField::MOUSE_EVENT_DELTA_X, 0);
        CGEventSetIntegerValueField(event, EventField::MOUSE_EVENT_DELTA_Y, 0);
    }
}

fn event_mask() -> u64 {
    [1u32, 2, 3, 4, 5, 6, 7, 22, 25, 26, 27]
        .into_iter()
        .fold(0u64, |m, t| m | (1u64 << t))
}

pub fn ensure_started() {
    // An event tap without Accessibility can stall system input.
    if !crate::platform::permissions::event_tap_allowed() {
        return;
    }
    if TAP_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = thread::Builder::new()
        .name("catalog-suppress-tap".into())
        .spawn(|| {
            let port = unsafe {
                CGEventTapCreate(
                    0, // kCGHIDEventTap
                    0, // kCGHeadInsertEventTap
                    0, // kCGEventTapOptionDefault
                    event_mask(),
                    tap_callback,
                    std::ptr::null_mut(),
                )
            };
            if port.is_null() {
                log::warn!(
                    "button suppress tap failed — grant Accessibility / Input Monitoring"
                );
                TAP_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            TAP_PORT.store(port, Ordering::SeqCst);
            unsafe {
                use core_foundation::base::TCFType;
                let mach = CFMachPort::wrap_under_create_rule(
                    port as core_foundation::mach_port::CFMachPortRef,
                );
                match mach.create_runloop_source(0) {
                    Ok(source) => {
                        let rl = CFRunLoop::get_current();
                        TAP_RUNLOOP.store(
                            rl.as_CFTypeRef() as *mut std::ffi::c_void,
                            Ordering::SeqCst,
                        );
                        rl.add_source(&source, kCFRunLoopCommonModes);
                        CGEventTapEnable(port, true);
                        log::info!("button suppress tap enabled (Dock / shared HID)");
                        CFRunLoop::run_current();
                    }
                    Err(()) => {
                        log::warn!("suppress tap runloop source failed");
                        TAP_RUNNING.store(false, Ordering::SeqCst);
                    }
                }
                // Null the port before `mach` releases it (no CGEventTapEnable on a freed port).
                TAP_PORT.store(std::ptr::null_mut(), Ordering::SeqCst);
            }
            TAP_RUNLOOP.store(std::ptr::null_mut(), Ordering::SeqCst);
            TAP_PORT.store(std::ptr::null_mut(), Ordering::SeqCst);
            TAP_RUNNING.store(false, Ordering::SeqCst);
        })
        .expect("spawn suppress tap");
    *TAP_THREAD.lock() = Some(handle);
}

fn set_tap_enabled(enabled: bool) {
    let port = TAP_PORT.load(Ordering::SeqCst);
    if !port.is_null() {
        unsafe { CGEventTapEnable(port, enabled) };
    }
}

/// Stop the suppress tap from receiving events right now (no thread join).
pub fn disable_tap_now() {
    clear_suppress();
    set_tap_enabled(false);
}

pub fn stop_tap_thread() {
    clear_suppress();
    let rl = TAP_RUNLOOP.load(Ordering::SeqCst);
    if !rl.is_null() {
        unsafe {
            use core_foundation::base::TCFType;
            use core_foundation::runloop::{CFRunLoop, CFRunLoopRef};
            let run_loop =
                CFRunLoop::wrap_under_get_rule(rl as CFRunLoopRef);
            run_loop.stop();
        }
    }
    if let Some(handle) = TAP_THREAD.lock().take() {
        let _ = handle.join();
    }
}
