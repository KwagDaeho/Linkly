//! Cursor move + scroll injection.

use core_graphics::event::{
    CGEvent, CGEventTapLocation, CGEventType, CGMouseButton, EventField, ScrollEventUnit,
};
use core_graphics::geometry::CGPoint;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::{cursor_pos, cursor_state, hid_source};
use parking_lot::Mutex;
use std::time::{Duration, Instant};

static SHARED_POINTER_MODE: AtomicBool = AtomicBool::new(true);
static PINNED_CURSOR: Mutex<Option<CGPoint>> = Mutex::new(None);

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWarpMouseCursorPosition(newCursorPosition: CGPoint) -> i32;
    fn CGSetLocalEventsSuppressionInterval(seconds: f64);
}

static CURSOR_FROZEN: AtomicBool = AtomicBool::new(false);
static RESTORE_CURSOR: Mutex<Option<(CGPoint, Instant)>> = Mutex::new(None);

const RESTORE_CURSOR_MIN: Duration = Duration::from_millis(30);
const RESTORE_CURSOR_MAX: Duration = Duration::from_millis(80);
/// Drop stale ball HID briefly after unpin (ball-scroll + gesture hold).
pub const POST_UNPIN_BALL_IGNORE: Duration = Duration::from_millis(100);

pub(super) fn cursor_is_pinned() -> bool {
    CURSOR_FROZEN.load(Ordering::SeqCst)
}

fn zero_warp_suppression() {
    // Default 0.25s after CGWarp dumps later HID deltas as a jump.
    unsafe {
        CGSetLocalEventsSuppressionInterval(0.0);
    }
}

fn warp_cursor(p: CGPoint) {
    zero_warp_suppression();
    unsafe {
        let _ = CGWarpMouseCursorPosition(p);
    }
}

fn settle_cursor_at(p: CGPoint) {
    warp_cursor(p);
    *cursor_state().lock() = p;
}

fn post_zero_delta_mouse_at(p: CGPoint) {
    let Some(src) = hid_source() else {
        return;
    };
    if let Ok(e) = CGEvent::new_mouse_event(src, CGEventType::MouseMoved, p, CGMouseButton::Left)
    {
        e.set_double_value_field(EventField::MOUSE_EVENT_DELTA_X, 0.0);
        e.set_double_value_field(EventField::MOUSE_EVENT_DELTA_Y, 0.0);
        e.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, 0);
        e.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, 0);
        e.post(CGEventTapLocation::HID);
    }
}

pub fn set_shared_pointer_mode(shared: bool) {
    SHARED_POINTER_MODE.store(shared, Ordering::SeqCst);
}

pub fn shared_pointer_mode() -> bool {
    SHARED_POINTER_MODE.load(Ordering::SeqCst)
}

/// Keep the point on some active display; pin exactly to edges so Dock /
/// menu-bar auto-hide can see "cursor against chrome".
fn clamp_to_displays(mut p: CGPoint) -> CGPoint {
    use core_graphics::display::CGDisplay;
    let ids = CGDisplay::active_displays().unwrap_or_else(|_| vec![CGDisplay::main().id]);
    // Prefer the display that currently contains the cursor; else nearest.
    let mut best = None::<(f64, f64, f64, f64)>; // left, top, right, bottom
    let mut best_dist = f64::MAX;
    for id in ids {
        let b = CGDisplay::new(id).bounds();
        let left = b.origin.x;
        let top = b.origin.y;
        let right = left + b.size.width;
        let bottom = top + b.size.height;
        if p.x >= left && p.x <= right && p.y >= top && p.y <= bottom {
            best = Some((left, top, right, bottom));
            break;
        }
        let cx = p.x.clamp(left, right);
        let cy = p.y.clamp(top, bottom);
        let d = (p.x - cx).hypot(p.y - cy);
        if d < best_dist {
            best_dist = d;
            best = Some((left, top, right, bottom));
        }
    }
    if let Some((left, top, right, bottom)) = best {
        // Inclusive edges — Dock auto-show wants the cursor on the chrome edge.
        p.x = p.x.clamp(left, right);
        p.y = p.y.clamp(top, bottom);
    }
    p
}

pub fn sync_cursor_from_system() {
    *cursor_state().lock() = cursor_pos();
}

/// Freeze the on-screen pointer so ball-as-scroll HID deltas cannot walk it.
pub fn pin_cursor() {
    pin_cursor_with_badge(super::cursor_badge::show);
}

fn pin_cursor_with_badge(show_badge: fn()) {
    RESTORE_CURSOR.lock().take();
    let p = cursor_pos();
    *PINNED_CURSOR.lock() = Some(p);
    *cursor_state().lock() = p;
    CURSOR_FROZEN.store(true, Ordering::SeqCst);
    crate::platform::suppress::set_cursor_lock(Some((p.x, p.y)));
    settle_cursor_at(p);
    show_badge();
}

/// Warp back to the pin each HID packet while ball-scroll / gesture holds the pointer.
pub fn keep_pinned_cursor() {
    if !CURSOR_FROZEN.load(Ordering::SeqCst) {
        return;
    }
    if let Some(p) = *PINNED_CURSOR.lock() {
        settle_cursor_at(p);
    }
}

/// Release ball-scroll / gesture pin and force the saved point for a short window.
pub fn restore_pinned_cursor() {
    super::cursor_badge::hide();
    CURSOR_FROZEN.store(false, Ordering::SeqCst);
    crate::platform::suppress::set_cursor_lock(None);
    let pin = PINNED_CURSOR.lock().take();
    if let Some(p) = pin {
        *RESTORE_CURSOR.lock() = Some((p, Instant::now()));
        settle_cursor_at(p);
        post_zero_delta_mouse_at(p);
    } else if !crate::domain::ball_scroll::is_active() {
        crate::platform::suppress::set_suppress_motion(false);
    }
}

fn finish_restore_cursor() {
    RESTORE_CURSOR.lock().take();
    if !crate::domain::ball_scroll::is_active() {
        crate::platform::suppress::set_suppress_motion(false);
    }
}

pub fn restore_cursor_active() -> bool {
    RESTORE_CURSOR.lock().is_some()
}

/// End the forced-restore window now — for when no HID reports will expire it
/// (device gone / remap disabled), so the suppress tap stops eating motion.
pub fn finish_restored_cursor() {
    if restore_cursor_active() {
        finish_restore_cursor();
    }
}

pub fn maintain_restored_cursor() {
    if let Some((p, _)) = *RESTORE_CURSOR.lock() {
        settle_cursor_at(p);
    }
}

/// End the forced-restore window once stale ball motion has settled.
pub fn tick_restore_cursor(hid_dx: f64, hid_dy: f64) {
    let should_finish = RESTORE_CURSOR.lock().as_ref().is_some_and(|(_, started)| {
        let elapsed = started.elapsed();
        elapsed >= RESTORE_CURSOR_MAX
            || (elapsed >= RESTORE_CURSOR_MIN && hid_dx == 0.0 && hid_dy == 0.0)
    });
    if should_finish {
        finish_restore_cursor();
    }
}

pub fn expire_restored_cursor_if_due() {
    let due = RESTORE_CURSOR.lock().as_ref().is_some_and(|(_, started)| {
        started.elapsed() >= RESTORE_CURSOR_MAX
    });
    if due {
        finish_restore_cursor();
    }
}

/// ⌘Q from the event tap — no main-thread AppKit scheduling.
pub fn release_ball_scroll_pin_for_quit() {
    super::cursor_badge::abort_for_quit();
    release_pin_state();
}

fn release_pin_state() {
    CURSOR_FROZEN.store(false, Ordering::SeqCst);
    crate::platform::suppress::set_cursor_lock(None);
    RESTORE_CURSOR.lock().take();
    if let Some(p) = PINNED_CURSOR.lock().take() {
        settle_cursor_at(p);
    }
    crate::platform::suppress::set_suppress_motion(false);
}

pub fn move_by(dx: f64, dy: f64) {
    if dx == 0.0 && dy == 0.0 {
        return;
    }

    if restore_cursor_active() {
        if let Some((p, _)) = *RESTORE_CURSOR.lock() {
            settle_cursor_at(p);
        }
        return;
    }

    let from = cursor_pos();
    let point = clamp_to_displays(CGPoint::new(from.x + dx, from.y + dy));
    *cursor_state().lock() = point;

    let held = super::move_drag_buttons();
    let (etype, cg_btn, number) = held.drag_kind().unwrap_or((
        CGEventType::MouseMoved,
        CGMouseButton::Left,
        None,
    ));

    let Some(src) = hid_source() else {
        return;
    };
    if let Ok(e) = CGEvent::new_mouse_event(src, etype, point, cg_btn) {
        e.set_double_value_field(EventField::MOUSE_EVENT_DELTA_X, dx);
        e.set_double_value_field(EventField::MOUSE_EVENT_DELTA_Y, dy);
        e.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, dx.round() as i64);
        e.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, dy.round() as i64);
        if let Some(n) = number {
            e.set_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER, n);
        }
        if held.any() {
            e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, 1);
        }
        e.post(CGEventTapLocation::HID);
    }
}

/// One wheel/tilt notch at user multiplier 1.0.
/// Exclusive HID skips WindowServer scroll acceleration, so we bake a baseline;
/// the UI multiplier stacks on top (`base × speed`).
pub const SCROLL_BASE_VERTICAL_PX: f64 = 36.0;
pub const SCROLL_BASE_HORIZONTAL_PX: f64 = 36.0;
/// HID units → pixels at ball-scroll 1.0×. Higher = slower default than wheel notches.
const BALL_SCROLL_DIV: f64 = 16.0;

/// `continuous`: match trackpad-style gestures so a held horizontal scroll
/// is not dropped when another device is mid vertical scroll.
pub fn scroll_notches_ex(
    dx_notches: f64,
    dy_notches: f64,
    pointer: &crate::domain::profile::PointerSettings,
    continuous: bool,
) {
    let mut px = 0i32;
    let mut py = 0i32;
    if dx_notches != 0.0 {
        // Positive notch = tilt-right / scroll-right intent.
        // CGEvent axis2 is opposite that intent — base negate = toggle OFF (normal).
        // Toggle ON flips once more from that normal.
        let mut v = dx_notches * SCROLL_BASE_HORIZONTAL_PX * pointer.scroll_horizontal();
        v = -v;
        if pointer.invert_horizontal() {
            v = -v;
        }
        px = v.round() as i32;
        if px == 0 {
            px = if v >= 0.0 { 1 } else { -1 };
        }
    }
    if dy_notches != 0.0 {
        let mut v = dy_notches * SCROLL_BASE_VERTICAL_PX * pointer.scroll_vertical();
        if pointer.invert_vertical() {
            v = -v;
        }
        py = v.round() as i32;
        if py == 0 {
            py = if v >= 0.0 { 1 } else { -1 };
        }
    }
    post_scroll(px, py, continuous);
}

/// Ball HID deltas → independent X/Y scroll. Uses ball.speed only (not wheel speed).
/// Per ball-scroll session counters, logged when it ends (diagnoses "badge shown but
/// nothing scrolls": no HID motion vs. events not posted vs. dropped by a tap).
static BALL_REPORTS: AtomicU64 = AtomicU64::new(0);
static BALL_POSTED: AtomicU64 = AtomicU64::new(0);

/// Called when ball scroll turns off: log and reset the session counters.
pub fn log_ball_scroll_session() {
    let reports = BALL_REPORTS.swap(0, Ordering::Relaxed);
    let posted = BALL_POSTED.swap(0, Ordering::Relaxed);
    log::debug!("ball scroll session: motion reports {reports}, scroll posted {posted}");
}

pub fn scroll_ball(
    hid_dx: i16,
    hid_dy: i16,
    ball: &crate::domain::profile::BallScrollSettings,
) {
    if hid_dx == 0 && hid_dy == 0 {
        return;
    }
    BALL_REPORTS.fetch_add(1, Ordering::Relaxed);
    let scale = SCROLL_BASE_VERTICAL_PX / BALL_SCROLL_DIV * ball.speed();
    let mut py = hid_dy as f64 * scale;
    let mut px = hid_dx as f64 * scale;
    // CGEvent axis 2 is opposite HID +x (same as tilt-pan).
    px = -px;
    if ball.invert_vertical {
        py = -py;
    }
    if ball.invert_horizontal {
        px = -px;
    }
    // Light axis lock: a mostly-vertical roll should not drift sideways (and back).
    if px.abs() < py.abs() * 0.5 {
        px = 0.0;
    } else if py.abs() < px.abs() * 0.5 {
        py = 0.0;
    }
    // Phase-less continuous pixel scroll (smooth mouse, not trackpad): no gesture for
    // apps to latch to one scroller, rubber-band at edges, or ignore when they think
    // it never began.
    let dx = if px == 0.0 { 0 } else { round_scroll_px(px) };
    let dy = if py == 0.0 { 0 } else { round_scroll_px(py) };
    if post_scroll(dx, dy, true) {
        BALL_POSTED.fetch_add(1, Ordering::Relaxed);
    }
}

fn round_scroll_px(v: f64) -> i32 {
    if v == 0.0 {
        return 0;
    }
    let rounded = v.round() as i32;
    if rounded == 0 {
        if v >= 0.0 {
            1
        } else {
            -1
        }
    } else {
        rounded
    }
}

pub fn scroll_by_units_ex(
    dx_units: i32,
    dy_units: i32,
    pointer: &crate::domain::profile::PointerSettings,
    continuous: bool,
) {
    let dx_notches = if dx_units != 0 {
        dx_units as f64 / 3.0
    } else {
        0.0
    };
    let dy_notches = if dy_units != 0 {
        dy_units as f64 / 3.0
    } else {
        0.0
    };
    scroll_notches_ex(dx_notches, dy_notches, pointer, continuous);
}

/// Post a scroll that looks like a real mouse notch: pixel delta + line/fixed fields.
/// Returns whether an event was posted.
fn post_scroll(dx_px: i32, dy_px: i32, continuous: bool) -> bool {
    if dx_px == 0 && dy_px == 0 {
        return false;
    }
    let Some(src) = hid_source() else {
        return false;
    };
    // 2 wheels whenever horizontal is in play.
    let wheel_count = if dx_px != 0 { 2 } else { 1 };
    let dy_lines = ((dy_px as f64) / 10.0).round() as i32;
    let dx_lines = ((dx_px as f64) / 10.0).round() as i32;
    let Ok(e) = CGEvent::new_scroll_event(
        src,
        ScrollEventUnit::PIXEL,
        wheel_count,
        dy_px,
        dx_px,
        0,
    ) else {
        return false;
    };
    let dy_line_out = if dy_lines != 0 {
        dy_lines
    } else if dy_px != 0 {
        dy_px.signum()
    } else {
        0
    };
    let dx_line_out = if dx_lines != 0 {
        dx_lines
    } else if dx_px != 0 {
        dx_px.signum()
    } else {
        0
    };
    e.set_integer_value_field(
        EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_1,
        dy_line_out as i64,
    );
    e.set_integer_value_field(
        EventField::SCROLL_WHEEL_EVENT_POINT_DELTA_AXIS_1,
        dy_px as i64,
    );
    e.set_integer_value_field(
        EventField::SCROLL_WHEEL_EVENT_FIXED_POINT_DELTA_AXIS_1,
        (dy_line_out as i64) * 0x10000,
    );
    if wheel_count >= 2 {
        e.set_integer_value_field(
            EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_2,
            dx_line_out as i64,
        );
        e.set_integer_value_field(
            EventField::SCROLL_WHEEL_EVENT_POINT_DELTA_AXIS_2,
            dx_px as i64,
        );
        e.set_integer_value_field(
            EventField::SCROLL_WHEEL_EVENT_FIXED_POINT_DELTA_AXIS_2,
            (dx_line_out as i64) * 0x10000,
        );
    }
    e.set_integer_value_field(
        EventField::SCROLL_WHEEL_EVENT_IS_CONTINUOUS,
        i64::from(continuous),
    );
    e.post(CGEventTapLocation::Session);
    true
}
