//! Buttons that send a whole keyboard shortcut (mouse Back = ⌘[, zoom wheels = ⌘+ …).
//!
//! Such a button puts modifiers and key in one HID report, so both events carry almost the
//! same time; a typed shortcut takes tens of milliseconds. That gap tells them apart on any
//! device, and the typed shortcut keeps working normally.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use parking_lot::Mutex;

use crate::domain::custom_mapping;
use crate::domain::os_input;
use crate::domain::profile::Activator;
use crate::platform::keyboards::modifier_flag_pair;

use super::super::emit::emit_activator_choice;
use super::super::session;
use super::keycodes::{
    key_activator_name, CGEventGetFlags, CGEventGetIntegerValueField, CGEventRef,
    KEYBOARD_EVENT_KEYCODE,
};

/// Longest modifier → key gap of one button press. Events of one report carry the same
/// time; the unit differs by event and macOS version (ns, or 24 MHz ticks: up to 4 ms).
const TOGETHER: u64 = 100_000;
/// How long a captured modifier waits for the rest of a shortcut.
const CAPTURE_WAIT: Duration = Duration::from_millis(40);
/// macOS keycodes of the modifiers, in HID order (usage 0xE0 + n).
const MODIFIER_KEYCODES: [u16; 8] = [0x3b, 0x38, 0x3a, 0x37, 0x3e, 0x3c, 0x3d, 0x36];

/// When the last modifier went down.
static MODIFIER_AT: AtomicU64 = AtomicU64::new(0);
/// Shortcut buttons whose press was used, by keycode, until the key is released.
static PRESSED: Mutex<Vec<(u16, Activator)>> = Mutex::new(Vec::new());
/// Modifier seen by an open capture, and a serial so only its own timer commits it.
static WAITING: Mutex<(u64, Option<Activator>)> = Mutex::new((0, None));

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventGetTimestamp(event: CGEventRef) -> u64;
}

/// Events posted by an app (Linkly's own output included) carry its pid; a device's none.
fn from_device(event: CGEventRef) -> bool {
    const EVENT_SOURCE_UNIX_PROCESS_ID: u32 = 41;
    unsafe { CGEventGetIntegerValueField(event, EVENT_SOURCE_UNIX_PROCESS_ID) == 0 }
}

fn keycode(event: CGEventRef) -> u16 {
    unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) as u16 }
}

/// Modifiers held according to `flags`: bit n = HID usage 0xE0 + n.
fn sides(flags: u64) -> u8 {
    (0..8usize)
        .filter(|i| flags & modifier_flag_pair(*i).1 != 0)
        .fold(0, |bits, i| bits | 1 << i)
}

fn sent_together(modifier_at: u64, key_at: u64) -> bool {
    modifier_at != 0 && key_at.saturating_sub(modifier_at) <= TOGETHER
}

pub(super) fn note_modifier_down(event: CGEventRef) {
    if from_device(event) {
        MODIFIER_AT.store(unsafe { CGEventGetTimestamp(event) }, Ordering::Relaxed);
    }
}

/// The shortcut a key-down completes when one button sent all of it, and its modifier sides.
fn from_key_down(event: CGEventRef) -> Option<(Activator, u8)> {
    let at = unsafe { CGEventGetTimestamp(event) };
    if !from_device(event) || !sent_together(MODIFIER_AT.load(Ordering::Relaxed), at) {
        return None;
    }
    let sides = sides(unsafe { CGEventGetFlags(event) });
    if sides == 0 {
        return None;
    }
    let modifiers = (0..8usize)
        .filter(|i| sides & (1 << i) != 0)
        .filter_map(|i| crate::domain::modifier::side_name_from_keycode(MODIFIER_KEYCODES[i]))
        .map(String::from)
        .collect();
    let name = key_activator_name(keycode(event));
    log::debug!("shortcut button: sides {sides:#x} + {name}");
    Some((Activator::Shortcut { modifiers, name }, sides))
}

/// Key-down outside capture: the modifier sides of a shortcut button that a trigger used.
pub(super) fn press(event: CGEventRef) -> Option<u8> {
    let (activator, sides) = from_key_down(event)?;
    // Combos see the key itself, and win over a single trigger on the same button.
    let key = Activator::Key { name: key_activator_name(keycode(event)) };
    custom_mapping::note_os_down(&key, false);
    if custom_mapping::offer_os_trigger(&key, true) {
        remember(event, key);
        return Some(sides);
    }
    let activator = super::device_input::sender_trigger(event, &activator, false)
        .into_iter()
        .chain([activator])
        .find(|a| os_input::dispatch(a, true))?;
    remember(event, activator);
    Some(sides)
}

fn remember(event: CGEventRef, trigger: Activator) {
    let code = keycode(event);
    let mut pressed = PRESSED.lock();
    pressed.retain(|(c, _)| *c != code);
    pressed.push((code, trigger));
}

/// The key belongs to a used shortcut button that is still down (autorepeat).
pub(super) fn is_pressed(event: CGEventRef) -> bool {
    let code = keycode(event);
    PRESSED.lock().iter().any(|(c, _)| *c == code)
}

/// Key-up of a used shortcut button.
pub(super) fn release(event: CGEventRef) -> bool {
    let code = keycode(event);
    let activator = {
        let mut pressed = PRESSED.lock();
        let Some(index) = pressed.iter().position(|(c, _)| *c == code) else {
            return false;
        };
        pressed.remove(index).1
    };
    custom_mapping::note_os_up(&Activator::Key { name: key_activator_name(code) }, false);
    os_input::dispatch(&activator, false);
    true
}

/// Capture: a modifier went down. It is the trigger itself unless a key follows at once.
pub(super) fn capture_modifier(activator: Activator) {
    let serial = {
        let mut waiting = WAITING.lock();
        if waiting.1.is_some() {
            return;
        }
        waiting.0 += 1;
        waiting.1 = Some(activator);
        waiting.0
    };
    std::thread::spawn(move || {
        std::thread::sleep(CAPTURE_WAIT);
        let modifier = {
            let mut waiting = WAITING.lock();
            if waiting.0 != serial {
                return;
            }
            waiting.1.take()
        };
        if let Some(modifier) = modifier.filter(|_| session::activator_capture()) {
            emit_activator_choice(modifier);
        }
    });
}

/// Capture: what a key-down stands for — a shortcut button, or the modifier typed just
/// before it. `None`: the key itself.
pub(super) fn capture_key(event: CGEventRef) -> Option<Activator> {
    let modifier = WAITING.lock().1.take();
    from_key_down(event).map(|(shortcut, _)| shortcut).or(modifier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_simultaneous_keys_are_one_button() {
        assert!(sent_together(1_000, 1_000));
        assert!(sent_together(1_000, 1_000 + TOGETHER));
        assert!(!sent_together(1_000, 1_000 + 20 * 24_000));
        assert!(!sent_together(0, 1_000));
    }

    #[test]
    fn sides_follow_the_device_bits() {
        assert_eq!(sides(0x0010_0008), 1 << 3);
        assert_eq!(sides(0x0010_0010 | 0x0002_0002), 1 << 7 | 1 << 1);
        assert_eq!(sides(0), 0);
    }
}
