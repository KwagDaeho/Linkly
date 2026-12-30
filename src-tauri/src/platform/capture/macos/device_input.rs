//! Triggers and capture that depend on which device sent the event, and wheel notches.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::domain::button_mapping;
use crate::domain::os_input;
use crate::domain::profile::{Activator, ScrollDirection};
use crate::platform::{event_device, keyboards};

use super::keycodes::{CGEventGetIntegerValueField, CGEventRef};

pub(super) const SCROLL_WHEEL: u32 = 22;

/// `activator` as a trigger of the device that sent `event`, when any device has rows.
pub(super) fn sender_trigger(
    event: CGEventRef,
    activator: &Activator,
    pointer: bool,
) -> Option<Activator> {
    if !button_mapping::has_device_rows() {
        return None;
    }
    Some(activator.on_device(&event_device::device_key(event, pointer)?))
}

/// Offer an input to its device's own triggers. True: used, swallow the event.
pub(super) fn offer(
    event: CGEventRef,
    activator: &Activator,
    pointer: bool,
    down: bool,
    repeat: bool,
) -> bool {
    if down && !repeat {
        return sender_trigger(event, activator, pointer)
            .is_some_and(|trigger| button_mapping::offer_os_trigger(&trigger, true));
    }
    let Some(held) = button_mapping::pressed_on_device(activator) else {
        return false;
    };
    if !down {
        button_mapping::offer_os_trigger(&held, false);
    }
    true
}

/// An open device capture takes this input when that device sent it.
pub(super) fn capture(event: CGEventRef, activator: Option<&Activator>, pointer: bool) -> bool {
    if !keyboards::capture_armed() {
        return false;
    }
    let Some(device) = event_device::device_key(event, pointer).filter(|d| keyboards::capturing(d))
    else {
        return false;
    };
    if let Some(activator) = activator {
        keyboards::capture_input(device, activator.clone());
    }
    true
}

/// The wheel notch in a scroll event. Trackpads, app-made and Linkly's own scrolls: none.
pub(super) fn wheel_notch(event: CGEventRef) -> Option<Activator> {
    const DELTA_Y: u32 = 11;
    const DELTA_X: u32 = 12;
    const SOURCE_PID: u32 = 41;
    const CONTINUOUS: u32 = 88;
    let field = |field| unsafe { CGEventGetIntegerValueField(event, field) };
    if field(CONTINUOUS) != 0 || field(SOURCE_PID) != 0 {
        return None;
    }
    direction(field(DELTA_X), field(DELTA_Y)).map(|direction| Activator::Scroll { direction })
}

fn direction(x: i64, y: i64) -> Option<ScrollDirection> {
    if x == 0 && y == 0 {
        return None;
    }
    Some(match (y.abs() >= x.abs(), x > 0, y > 0) {
        (true, _, true) => ScrollDirection::Up,
        (true, _, false) => ScrollDirection::Down,
        (false, true, _) => ScrollDirection::Left,
        (false, false, _) => ScrollDirection::Right,
    })
}

/// A wheel notch is a whole press. True: a trigger used it.
pub(super) fn offer_notch(event: CGEventRef, notch: &Activator) -> bool {
    let used = sender_trigger(event, notch, true)
        .into_iter()
        .chain([notch.clone()])
        .find(|a| os_input::dispatch(a, true));
    if let Some(trigger) = &used {
        os_input::dispatch(trigger, false);
    }
    used.is_some()
}

/// One capture per spin: a wheel sends many notches.
pub(super) fn first_notch() -> bool {
    static LAST_MS: AtomicU64 = AtomicU64::new(0);
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    const QUIET: Duration = Duration::from_millis(400);
    let now = START.elapsed().as_millis() as u64 + 1_000;
    let last = LAST_MS.swap(now, Ordering::Relaxed);
    now - last >= QUIET.as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_direction() {
        assert_eq!(direction(0, 3), Some(ScrollDirection::Up));
        assert_eq!(direction(0, -1), Some(ScrollDirection::Down));
        assert_eq!(direction(4, 0), Some(ScrollDirection::Left));
        assert_eq!(direction(-15, 0), Some(ScrollDirection::Right));
        assert_eq!(direction(0, 0), None);
    }
}
