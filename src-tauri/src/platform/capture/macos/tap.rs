use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::domain::ball_scroll;
use crate::domain::custom_mapping;
use crate::domain::gesture;
use crate::domain::profile::Activator;
use crate::platform::app_bus;
use crate::platform::inject;

use super::combo::{emit_combo_preview, note_capture_token, note_key_down, note_key_up, note_modifier_flags_changed};
use super::super::token::activator_capture_token;
use crate::domain::modifier::FLAG_COMMAND;
use super::keycodes::{
    chord_from_event, key_activator, modifier_down, CGEventRef, CGEventTapProxy,
    CGEventGetIntegerValueField, KEYBOARD_EVENT_AUTOREPEAT,
    KEYBOARD_EVENT_KEYCODE, KEY_DOWN, KEY_UP, FLAGS_CHANGED, MOUSE_EVENT_BUTTON_NUMBER,
};
use super::super::emit::{
    emit_activator, emit_activator_choice, emit_capture_left_pointer, emit_chord,
};
use super::super::session;
use super::super::types::{ActivatorCapture, ComboTriggerCapture};

/// Callbacks slower than this are logged (macOS disables a tap that stalls input).
const SLOW_CALLBACK: std::time::Duration = std::time::Duration::from_millis(10);

pub(crate) unsafe extern "C" fn tap_callback(
    proxy: CGEventTapProxy,
    etype: u32,
    event: CGEventRef,
    user: *mut c_void,
) -> CGEventRef {
    if etype == 0xFFFF_FFFE || etype == 0xFFFF_FFFF {
        let reason = if etype == 0xFFFF_FFFE { "timeout" } else { "user input" };
        log::warn!("key-capture tap disabled by {reason} — re-enabling");
        super::reenable_key_capture_tap();
        return event;
    }
    let started = std::time::Instant::now();
    let result = unsafe { handle_event(proxy, etype, event, user) };
    let elapsed = started.elapsed();
    if elapsed >= SLOW_CALLBACK {
        log::warn!(
            "slow key-capture tap callback: {} ms (event type {etype}, swallowed {})",
            elapsed.as_millis(),
            result.is_null()
        );
    }
    result
}

unsafe fn handle_event(
    _proxy: CGEventTapProxy,
    etype: u32,
    event: CGEventRef,
    _user: *mut c_void,
) -> CGEventRef {
    let _pool = crate::platform::autorelease::Pool::new();

    if etype == super::keycodes::SYSTEM_DEFINED {
        return handle_media_key(etype, event);
    }

    merge_held_modifiers(etype, event);
    strip_trigger_modifiers(etype, event);
    if etype == FLAGS_CHANGED && modifier_down(event).is_some_and(|(_, down)| down) {
        super::shortcut::note_modifier_down(event);
    }

    if crate::platform::input_monitor::enabled() {
        super::viewer::emit_viewer_event(etype, event);
    }

    if capture_for_device(etype, event) {
        return std::ptr::null_mut();
    }

    if session::capture_active() {
        let combo = session::combo_trigger_capture();
        // A proxy key standing for a mouse button is captured as that button —
        // in combo, activator and key-chord capture alike (never as e.g. "F20").
        if etype == KEY_DOWN || etype == KEY_UP {
            if let Some(alias) = key_activator(event).and_then(|a| proxy_alias(&a)) {
                let down = etype == KEY_DOWN;
                let autorepeat =
                    unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
                if combo {
                    if let Some(token) = activator_capture_token(&alias) {
                        note_capture_token(&token, down);
                        emit_combo_preview();
                    }
                    return std::ptr::null_mut();
                }
                if session::activator_capture() {
                    if down && !autorepeat {
                        emit_activator_choice(alias);
                    }
                    return std::ptr::null_mut();
                }
            }
        }
        if etype == KEY_UP {
            if combo {
                note_modifier_flags_changed(event);
                let code =
                    unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) } as u16;
                note_key_up(code);
                emit_combo_preview();
            }
            return std::ptr::null_mut();
        }
        if etype == FLAGS_CHANGED {
            note_modifier_flags_changed(event);
            emit_combo_preview();
            return std::ptr::null_mut();
        }
        if etype == KEY_DOWN {
            let autorepeat =
                unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
            if !autorepeat {
                if let Some(chord) = chord_from_event(event) {
                    if chord.escape {
                        if combo {
                            app_bus::emit(
                                "combo-trigger-capture",
                                ComboTriggerCapture {
                                    escape: true,
                                    rejected: None,
                                    combo: None,
                                },
                            );
                        } else {
                            emit_chord(chord);
                        }
                        return std::ptr::null_mut();
                    }
                    if combo {
                        note_modifier_flags_changed(event);
                        note_key_down(event);
                        emit_combo_preview();
                    } else {
                        emit_chord(chord);
                    }
                } else if combo {
                    note_modifier_flags_changed(event);
                    emit_combo_preview();
                }
            }
            return std::ptr::null_mut();
        }
        if session::activator_capture() && !session::combo_trigger_capture() {
            return handle_activator_capture(etype, event);
        }
        if session::combo_trigger_capture() {
            if let Some((activator, down)) = ball_scroll::mouse_from_event(
                etype,
                unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) },
            ) {
                if down && activator.is_left_click() {
                    emit_capture_left_pointer();
                } else if let Some(token) = activator_capture_token(&activator) {
                    note_capture_token(&token, down);
                    emit_combo_preview();
                }
                return std::ptr::null_mut();
            }
        }
        return event;
    }

    if session::activator_capture() && !session::combo_trigger_capture() {
        return handle_activator_capture(etype, event);
    }

    handle_watch(etype, event)
}

/// An open device-tab capture: that device's buttons and wheel are the answer. Its keys are
/// read below the tap (`keyboards`), here they are only kept from acting.
fn capture_for_device(etype: u32, event: CGEventRef) -> bool {
    if !crate::platform::keyboards::capture_armed() {
        return false;
    }
    match etype {
        KEY_DOWN | KEY_UP | FLAGS_CHANGED => super::device_input::capture(event, None, false),
        super::device_input::SCROLL_WHEEL => super::device_input::wheel_notch(event)
            .is_some_and(|notch| super::device_input::capture(event, Some(&notch), true)),
        _ => ball_scroll::mouse_from_event(
            etype,
            unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) },
        )
        .filter(|(_, down)| *down)
        .is_some_and(|(button, _)| {
            if !button.is_left_click() {
                return super::device_input::capture(event, Some(&button), true);
            }
            // The left button may be on Cancel: the dialog decides.
            let ours = super::device_input::capture(event, None, true);
            if ours {
                emit_capture_left_pointer();
            }
            ours
        }),
    }
}

/// Media keys (`NX_SYSDEFINED`: an Apple-layout F-row without Fn, volume knobs …) are
/// triggers like any key, named after what they do (`KeyboardLightUp`, `VolumeUp` …).
fn handle_media_key(etype: u32, event: CGEventRef) -> CGEventRef {
    if crate::platform::input_monitor::enabled() {
        super::viewer::emit_viewer_event(etype, event);
    }
    let Some((name, down, repeat)) = super::viewer::system_key(event) else {
        return event;
    };
    if !super::viewer::media_key_is_trigger(name) {
        return event;
    }
    let activator = Activator::Key { name: name.into() };
    if down && !repeat && super::device_input::capture(event, Some(&activator), false) {
        return std::ptr::null_mut();
    }
    if session::capture_active() || session::activator_capture() {
        if session::combo_trigger_capture() {
            if !repeat {
                if let Some(token) = activator_capture_token(&activator) {
                    note_capture_token(&token, down);
                    emit_combo_preview();
                }
            }
            return std::ptr::null_mut();
        }
        if session::activator_capture() {
            if down && !repeat {
                emit_activator_choice(activator);
            }
            return std::ptr::null_mut();
        }
        return event;
    }
    // Combos win over a device's own trigger on the same key.
    if down {
        custom_mapping::note_os_down(&activator, repeat);
    } else {
        custom_mapping::note_os_up(&activator, repeat);
    }
    if custom_mapping::offer_os_trigger(&activator, down)
        || super::device_input::offer(event, &activator, false, down, repeat)
    {
        return std::ptr::null_mut();
    }
    let consumed = if down {
        gesture::on_os_down(&activator, repeat)
            || ball_scroll::on_os_down(&activator, repeat)
            || crate::domain::button_mapping::offer_os_trigger(&activator, true)
    } else {
        gesture::on_os_up(&activator, repeat)
            || ball_scroll::on_os_up(&activator, repeat)
            || crate::domain::button_mapping::offer_os_trigger(&activator, false)
    };
    if consumed {
        std::ptr::null_mut()
    } else {
        event
    }
}

fn handle_activator_capture(etype: u32, event: CGEventRef) -> CGEventRef {
    if etype == KEY_DOWN {
        let autorepeat =
            unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
        if autorepeat {
            return std::ptr::null_mut();
        }
        if let Some(activator) = key_activator(event) {
            if matches!(&activator, Activator::Key { name } if name == "Escape") {
                emit_activator(ActivatorCapture {
                    escape: true,
                    rejected: None,
                    activator: None,
                });
            } else if let Some(sent) = super::shortcut::capture_key(event) {
                emit_activator_choice(sent);
            } else {
                emit_activator_choice(proxy_alias(&activator).unwrap_or(activator));
            }
        }
        return std::ptr::null_mut();
    }
    if etype == KEY_UP {
        return std::ptr::null_mut();
    }
    if etype == FLAGS_CHANGED {
        if let Some((activator, down)) = modifier_down(event) {
            if down {
                super::shortcut::capture_modifier(activator);
            }
        }
        return std::ptr::null_mut();
    }
    if etype == super::device_input::SCROLL_WHEEL {
        let Some(notch) = super::device_input::wheel_notch(event) else {
            return event;
        };
        if super::device_input::first_notch() {
            emit_activator_choice(notch);
        }
        return std::ptr::null_mut();
    }
    if let Some((activator, down)) = ball_scroll::mouse_from_event(
        etype,
        unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) },
    ) {
        if activator.is_left_click() {
            if down {
                if session::allow_left_activator() {
                    emit_capture_left_pointer();
                } else {
                    emit_activator_choice(activator);
                }
            }
            return std::ptr::null_mut();
        }
        if down {
            emit_activator_choice(activator);
        }
        return std::ptr::null_mut();
    }
    event
}

fn handle_watch(etype: u32, event: CGEventRef) -> CGEventRef {
    if etype == super::device_input::SCROLL_WHEEL {
        let used = super::device_input::wheel_notch(event)
            .is_some_and(|notch| super::device_input::offer_notch(event, &notch));
        return if used { std::ptr::null_mut() } else { event };
    }
    let button_number = unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) };
    if let Some((activator, down)) = ball_scroll::mouse_from_event(etype, button_number)
        .filter(|_| crate::platform::event_device::is_tap_only_click(event))
    {
        if down {
            custom_mapping::note_os_down(&activator, false);
        } else {
            custom_mapping::note_os_up(&activator, false);
        }
        if custom_mapping::offer_os_trigger(&activator, down) {
            return std::ptr::null_mut();
        }
    } else if let Some((button_id, down)) =
        custom_mapping::button_edge_from_event(etype, button_number)
    {
        let flags = unsafe { super::keycodes::CGEventGetFlags(event) };
        if custom_mapping::should_swallow_os_button(button_id, flags, down) {
            if down {
                custom_mapping::note_os_button_swallowed(button_id);
            } else {
                custom_mapping::note_os_button_released(button_id);
            }
            return std::ptr::null_mut();
        }
    }
    if etype == KEY_DOWN {
        let autorepeat =
            unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
        if autorepeat {
            if super::shortcut::is_pressed(event) {
                return std::ptr::null_mut();
            }
        } else if let Some(sides) = super::shortcut::press(event) {
            // The button's modifiers must not colour clicks and keys while it is held.
            TRIGGER_MODS_HELD.fetch_or(sides, Ordering::Relaxed);
            return std::ptr::null_mut();
        }
        if let Some(activator) = key_activator(event) {
            if !autorepeat {
                let flags = unsafe { super::keycodes::CGEventGetFlags(event) };
                // This tap is system-wide: ⌘Q quits Linkly only when Linkly is the
                // active app, not when the user quits some other app.
                if matches!(&activator, Activator::Key { name } if name == "Q")
                    && flags & FLAG_COMMAND != 0
                    && app_bus::own_app_is_active()
                {
                    ball_scroll::arm_app_quit();
                }
                ball_scroll::yield_modifier_hold_for_chord(&activator);
                if matches!(&activator, Activator::Key { name } if name == "Escape")
                    && gesture::on_escape()
                {
                    return std::ptr::null_mut();
                }
            }
            // A proxy key standing for a mouse button acts as that button first;
            // unclaimed, its own row injects the button.
            if let Some(alias) = proxy_alias(&activator) {
                custom_mapping::note_os_down(&alias, autorepeat);
                if gesture::on_os_down(&alias, autorepeat)
                    || ball_scroll::on_os_down(&alias, autorepeat)
                    || custom_mapping::offer_os_trigger(&alias, true)
                    || crate::domain::button_mapping::offer_os_trigger(&alias, true)
                {
                    return std::ptr::null_mut();
                }
            }
            custom_mapping::note_os_down(&activator, autorepeat);
            if gesture::on_os_down(&activator, autorepeat)
                || ball_scroll::on_os_down(&activator, autorepeat)
            {
                return std::ptr::null_mut();
            }
            if custom_mapping::offer_os_trigger(&activator, true)
                || crate::domain::button_mapping::offer_os_trigger(&activator, true)
            {
                return std::ptr::null_mut();
            }
            if let Activator::Key { name } = &activator {
                if inject::should_block_chord_modifier(name) {
                    return std::ptr::null_mut();
                }
                if custom_mapping::should_swallow_os_key(name) {
                    return std::ptr::null_mut();
                }
            }
        }
        return event;
    }
    if etype == KEY_UP {
        if super::shortcut::release(event) {
            return std::ptr::null_mut();
        }
        let autorepeat =
            unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
        if let Some(activator) = key_activator(event) {
            if let Some(alias) = proxy_alias(&activator) {
                custom_mapping::note_os_up(&alias, autorepeat);
                if gesture::on_os_up(&alias, autorepeat)
                    || ball_scroll::on_os_up(&alias, autorepeat)
                    || custom_mapping::offer_os_trigger(&alias, false)
                    || crate::domain::button_mapping::offer_os_trigger(&alias, false)
                {
                    return std::ptr::null_mut();
                }
            }
            custom_mapping::note_os_up(&activator, autorepeat);
            if gesture::on_os_up(&activator, autorepeat)
                || ball_scroll::on_os_up(&activator, autorepeat)
            {
                return std::ptr::null_mut();
            }
            if custom_mapping::offer_os_trigger(&activator, false)
                || crate::domain::button_mapping::offer_os_trigger(&activator, false)
            {
                return std::ptr::null_mut();
            }
            if let Activator::Key { name } = &activator {
                if inject::should_block_chord_modifier(name) {
                    return std::ptr::null_mut();
                }
                if custom_mapping::should_swallow_os_key(name) {
                    return std::ptr::null_mut();
                }
            }
        }
        return event;
    }
    if etype == FLAGS_CHANGED {
        if let Some((activator, down)) = modifier_down(event) {
            if let Activator::Key { name } = &activator {
                if inject::should_block_chord_modifier(name) {
                    return std::ptr::null_mut();
                }
            }
            let side = hid_modifier_index(
                unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) } as u16,
            );
            if !down {
                if let Some(index) = side {
                    TRIGGER_MODS_HELD.fetch_and(!(1 << index), Ordering::Relaxed);
                }
            }
            if down {
                custom_mapping::note_os_down(&activator, false);
                if gesture::on_os_down(&activator, false)
                    || ball_scroll::on_os_down(&activator, false)
                {
                    return std::ptr::null_mut();
                }
                if custom_mapping::offer_os_trigger(&activator, true)
                    || crate::domain::button_mapping::offer_os_trigger(&activator, true)
                {
                    if let Some(index) = side {
                        TRIGGER_MODS_HELD.fetch_or(1 << index, Ordering::Relaxed);
                    }
                    return std::ptr::null_mut();
                }
            } else {
                custom_mapping::note_os_up(&activator, false);
                if gesture::on_os_up(&activator, false)
                    || ball_scroll::on_os_up(&activator, false)
                {
                    return std::ptr::null_mut();
                }
                if custom_mapping::offer_os_trigger(&activator, false)
                    || crate::domain::button_mapping::offer_os_trigger(&activator, false)
                {
                    return std::ptr::null_mut();
                }
            }
        }
        return event;
    }
    if let Some((activator, down)) = ball_scroll::mouse_from_event(
        etype,
        unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) },
    ) {
        if super::device_input::offer(event, &activator, true, down, false) {
            return std::ptr::null_mut();
        }
        let handled = if down {
            gesture::on_os_down(&activator, false) || ball_scroll::on_os_down(&activator, false)
        } else {
            gesture::on_os_up(&activator, false) || ball_scroll::on_os_up(&activator, false)
        };
        if handled {
            return std::ptr::null_mut();
        }
        if custom_mapping::offer_os_trigger(&activator, down)
            || crate::domain::button_mapping::offer_os_trigger(&activator, down)
        {
            return std::ptr::null_mut();
        }
    }
    event
}

/// macOS keeps modifier state per keyboard: ⇧ held on one keyboard does not shift a key
/// typed on another (Karabiner hid this by merging keyboards into one virtual device).
/// OR the modifiers physically held on any keyboard into key and click events.
fn merge_held_modifiers(etype: u32, event: CGEventRef) {
    use super::keycodes::{
        CGEventGetFlags, CGEventSetFlags, LEFT_DOWN, LEFT_UP, OTHER_DOWN, OTHER_UP, RIGHT_DOWN,
        RIGHT_UP,
    };
    let held = crate::platform::keyboards::held_modifier_bits();
    if held == 0 {
        return;
    }
    // Linkly's own synthetic events carry exactly the modifiers they mean.
    const EVENT_SOURCE_UNIX_PROCESS_ID: u32 = 41;
    let source_pid = unsafe { CGEventGetIntegerValueField(event, EVENT_SOURCE_UNIX_PROCESS_ID) };
    if source_pid == i64::from(std::process::id()) {
        return;
    }
    let mut extra = 0u64;
    for index in 0..8usize {
        if held & (1 << index) == 0 || modifier_is_trigger(index) {
            continue;
        }
        extra |= crate::platform::keyboards::modifier_flags_for_keycode_side(index);
    }
    if extra == 0 {
        return;
    }
    match etype {
        KEY_DOWN | KEY_UP | LEFT_DOWN | LEFT_UP | RIGHT_DOWN | RIGHT_UP | OTHER_DOWN
        | OTHER_UP => {}
        FLAGS_CHANGED => {
            // The event's own modifier is authoritative (its release must not be undone).
            let code = unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) } as u16;
            if let Some(index) = hid_modifier_index(code) {
                extra &= !crate::platform::keyboards::modifier_flags_for_keycode_side(index);
            }
        }
        _ => return,
    }
    let flags = unsafe { CGEventGetFlags(event) };
    if extra & !flags != 0 {
        unsafe { CGEventSetFlags(event, flags | extra) };
    }
}

/// Sides (HID modifier index bits) whose press a trigger swallowed and that are still held.
static TRIGGER_MODS_HELD: AtomicU8 = AtomicU8::new(0);

/// Swallowing a modifier's flagsChanged does not clear its bit from the HID system's
/// flags: later keys would still carry it (Right ⌘ as a trigger + A = ⌘A). Drop it.
fn strip_trigger_modifiers(etype: u32, event: CGEventRef) {
    use super::keycodes::{
        CGEventGetFlags, CGEventSetFlags, LEFT_DOWN, LEFT_UP, OTHER_DOWN, OTHER_UP, RIGHT_DOWN,
        RIGHT_UP,
    };
    let held = TRIGGER_MODS_HELD.load(Ordering::Relaxed);
    if held == 0
        || !matches!(
            etype,
            KEY_DOWN | KEY_UP | FLAGS_CHANGED | LEFT_DOWN | LEFT_UP | RIGHT_DOWN | RIGHT_UP
                | OTHER_DOWN | OTHER_UP
        )
    {
        return;
    }
    // Linkly's own synthetic events carry exactly the modifiers they mean.
    const EVENT_SOURCE_UNIX_PROCESS_ID: u32 = 41;
    let source_pid = unsafe { CGEventGetIntegerValueField(event, EVENT_SOURCE_UNIX_PROCESS_ID) };
    if source_pid == i64::from(std::process::id()) {
        return;
    }
    let flags = unsafe { CGEventGetFlags(event) };
    let stripped = strip_sides(flags, held, crate::platform::keyboards::modifier_flag_pair);
    if stripped != flags {
        unsafe { CGEventSetFlags(event, stripped) };
    }
}

/// Clear each held side's device bit, and its generic bit unless the other side is down.
fn strip_sides(flags: u64, sides: u8, pair: impl Fn(usize) -> (u64, u64)) -> u64 {
    let mut out = flags;
    for index in 0..8usize {
        if sides & (1 << index) != 0 {
            out &= !pair(index).1;
        }
    }
    for index in 0..8usize {
        if sides & (1 << index) == 0 {
            continue;
        }
        let generic = pair(index).0;
        let other_side_down = (0..8usize)
            .any(|other| other != index && pair(other).0 == generic && out & pair(other).1 != 0);
        if !other_side_down {
            out &= !generic;
        }
    }
    out
}

/// macOS modifier keycode → HID modifier index (usage 0xE0 + n).
fn hid_modifier_index(code: u16) -> Option<usize> {
    Some(match code {
        0x3b => 0,
        0x38 => 1,
        0x3a => 2,
        0x37 => 3,
        0x3e => 4,
        0x3c => 5,
        0x3d => 6,
        0x36 => 7,
        _ => return None,
    })
}

/// A modifier bound as a single trigger is swallowed, so the OS never sees it held —
/// do not merge it into other keys either.
fn modifier_is_trigger(index: usize) -> bool {
    let Some(name) = crate::domain::hid_keys::keycode_for_usage(0xE0 + index as u16)
        .and_then(crate::domain::modifier::side_name_from_keycode)
    else {
        return false;
    };
    crate::domain::button_mapping::find_trigger(&Activator::Key { name: name.into() })
        .is_some_and(|entry| !entry.binding.click.is_noop())
}

fn proxy_alias(activator: &Activator) -> Option<Activator> {
    match activator {
        Activator::Key { name } => crate::platform::keyboards::proxy_alias(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::strip_sides;

    const PAIRS: [(u64, u64); 8] = [
        (0x0004_0000, 0x0000_0001),
        (0x0002_0000, 0x0000_0002),
        (0x0008_0000, 0x0000_0020),
        (0x0010_0000, 0x0000_0008),
        (0x0004_0000, 0x0000_2000),
        (0x0002_0000, 0x0000_0004),
        (0x0008_0000, 0x0000_0040),
        (0x0010_0000, 0x0000_0010),
    ];
    const RIGHT_CMD: u8 = 1 << 7;

    #[test]
    fn drops_a_trigger_command() {
        let pair = |i: usize| PAIRS[i];
        assert_eq!(strip_sides(0x0010_0010 | 0x100, RIGHT_CMD, pair), 0x100);
    }

    #[test]
    fn keeps_the_other_command_side() {
        let pair = |i: usize| PAIRS[i];
        let both = 0x0010_0000 | 0x08 | 0x10;
        assert_eq!(strip_sides(both, RIGHT_CMD, pair), 0x0010_0000 | 0x08);
    }

    #[test]
    fn leaves_other_modifiers() {
        let pair = |i: usize| PAIRS[i];
        let cmd_shift = 0x0010_0010 | 0x0002_0002;
        assert_eq!(strip_sides(cmd_shift, RIGHT_CMD, pair), 0x0002_0002);
    }
}
