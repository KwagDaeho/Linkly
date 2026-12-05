use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::domain::modifier;
use crate::platform::input_monitor::{self, InputEventLine};
use crate::platform::input_sources::SourceKind;

use super::keycodes::{
    key_activator, key_activator_name, modifier_down, CGEventGetIntegerValueField, CGEventRef,
    FLAGS_CHANGED, KEY_DOWN, KEY_UP, KEYBOARD_EVENT_AUTOREPEAT, KEYBOARD_EVENT_KEYCODE, LEFT_DOWN,
    LEFT_UP, MOUSE_EVENT_BUTTON_NUMBER, OTHER_DOWN, OTHER_UP, RIGHT_DOWN, RIGHT_UP,
};

static LAST_CURSOR_EMIT_MS: AtomicU64 = AtomicU64::new(0);
const CURSOR_MIN_INTERVAL_MS: u64 = 50;
/// `kCGEventSourceUnixProcessID`.
const EVENT_SOURCE_UNIX_PROCESS_ID: u32 = 41;

#[repr(C)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
}

fn key_display_name(code: u16) -> String {
    modifier::side_name_from_keycode(code)
        .map(str::to_string)
        .unwrap_or_else(|| key_activator_name(code))
}

/// `kVK_Function` and `kCGEventFlagMaskSecondaryFn`.
const FN_KEYCODE: u16 = 0x3F;
const FLAG_SECONDARY_FN: u64 = 0x0080_0000;

/// `NX_SUBTYPE_AUX_CONTROL_BUTTONS`: data1 = key type << 16 | key state << 8 | repeat.
const AUX_CONTROL_BUTTONS: i16 = 8;

/// Undocumented `CGEventField`s of an `NX_SYSDEFINED` event: its subtype and `data1`
/// (probed on macOS 26: they match `NSEvent.subtype` / `NSEvent.data1`).
const SYSTEM_EVENT_SUBTYPE: u32 = 99;
const SYSTEM_EVENT_DATA1: u32 = 149;

/// Media key edge of an `NX_SYSDEFINED` event (F-row of an Apple layout without Fn).
///
/// Read straight from the CGEvent: `+[NSEvent eventWithCGEvent:]` runs the Text Input
/// caps-lock logic, which asserts the main queue and crashed the tap thread on Caps Lock.
pub(crate) fn system_key(event: CGEventRef) -> Option<(&'static str, bool, bool)> {
    let subtype = unsafe { CGEventGetIntegerValueField(event, SYSTEM_EVENT_SUBTYPE) };
    if subtype != i64::from(AUX_CONTROL_BUTTONS) {
        return None;
    }
    let data1 = unsafe { CGEventGetIntegerValueField(event, SYSTEM_EVENT_DATA1) };
    let key = (data1 >> 16) & 0xFFFF;
    let state = (data1 >> 8) & 0xFF;
    let repeat = data1 & 0x1 != 0;
    let down = match state {
        0x0A => true,
        0x0B => false,
        _ => return None,
    };
    // IOKit `NX_KEYTYPE_*`.
    let name = match key {
        0 => "VolumeUp",
        1 => "VolumeDown",
        2 => "BrightnessUp",
        3 => "BrightnessDown",
        4 => "CapsLock",
        5 => "Help",
        6 => "Power",
        7 => "Mute",
        10 => "NumLock",
        11 => "ContrastUp",
        12 => "ContrastDown",
        13 => "LaunchPanel",
        14 => "Eject",
        15 => "VideoMirror",
        16 => "PlayPause",
        17 => "NextTrack",
        18 => "PreviousTrack",
        19 => "FastForward",
        20 => "Rewind",
        21 => "KeyboardLightUp",
        22 => "KeyboardLightDown",
        23 => "KeyboardLightToggle",
        _ => return None,
    };
    Some((name, down, repeat))
}

/// Lock / power / help keys stay out of triggers (shown in the viewer only).
pub(crate) fn media_key_is_trigger(name: &str) -> bool {
    !matches!(name, "CapsLock" | "Power" | "Help" | "NumLock")
}

fn should_emit_cursor(ts_ms: u128) -> bool {
    let now = ts_ms as u64;
    let prev = LAST_CURSOR_EMIT_MS.load(Ordering::Relaxed);
    if now.saturating_sub(prev) < CURSOR_MIN_INTERVAL_MS {
        return false;
    }
    LAST_CURSOR_EMIT_MS.store(now, Ordering::Relaxed);
    true
}

pub(crate) fn emit_viewer_event(etype: u32, event: CGEventRef) {
    if !input_monitor::enabled() {
        return;
    }

    const SCROLL_WHEEL: u32 = 22;
    const SCROLL_DELTA_AXIS_1: u32 = 11;
    const SCROLL_DELTA_AXIS_2: u32 = 12;
    const MOUSE_MOVED: u32 = 5;
    const LEFT_MOUSE_DRAGGED: u32 = 6;
    const RIGHT_MOUSE_DRAGGED: u32 = 7;
    const OTHER_MOUSE_DRAGGED: u32 = 27;

    let ts_ms = crate::clock::unix_ms();

    let (kind, summary) = match etype {
        KEY_DOWN | KEY_UP => {
            let autorepeat =
                unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_AUTOREPEAT) } != 0;
            if autorepeat && etype == KEY_DOWN {
                return;
            }
            let code =
                unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) } as u16;
            let name = key_display_name(code);
            // Stand-in proxy keys are internal: the flow line shows the physical key and
            // what it became.
            if crate::platform::keyboards::is_proxy_key(&name) {
                return;
            }
            let phase = if etype == KEY_DOWN { "down" } else { "up" };
            let kind = if etype == KEY_DOWN {
                "keyDown".to_string()
            } else {
                "keyUp".to_string()
            };
            let prefix = if modifier::is_modifier_name(&name) {
                "mod"
            } else {
                "key"
            };
            let summary = format!("{prefix} {name} {phase}");
            (kind, summary)
        }
        FLAGS_CHANGED => {
            if let Some((activator, down)) = modifier_down(event) {
                let phase = if down { "down" } else { "up" };
                if let crate::domain::profile::Activator::Key { name } = activator {
                    let summary = format!("mod {name} {phase}");
                    ("flagsChanged".into(), summary)
                } else {
                    return;
                }
            } else {
                let code =
                    unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) } as u16;
                let summary = if code == FN_KEYCODE {
                    let flags = unsafe { super::keycodes::CGEventGetFlags(event) };
                    let phase = if flags & FLAG_SECONDARY_FN != 0 { "down" } else { "up" };
                    format!("mod Fn {phase}")
                } else {
                    format!("mod {}", key_display_name(code))
                };
                ("flagsChanged".into(), summary)
            }
        }
        LEFT_DOWN | LEFT_UP | RIGHT_DOWN | RIGHT_UP | OTHER_DOWN | OTHER_UP => {
            let btn =
                unsafe { CGEventGetIntegerValueField(event, MOUSE_EVENT_BUTTON_NUMBER) };
            let down = matches!(etype, LEFT_DOWN | RIGHT_DOWN | OTHER_DOWN);
            let phase = if down { "down" } else { "up" };
            let kind = if down {
                "mouseDown".to_string()
            } else {
                "mouseUp".to_string()
            };
            let summary = match etype {
                LEFT_DOWN | LEFT_UP => format!("mouse left {phase}"),
                RIGHT_DOWN | RIGHT_UP => format!("mouse right {phase}"),
                OTHER_DOWN | OTHER_UP => match btn {
                    2 => format!("mouse middle {phase}"),
                    3 => format!("mouse back {phase}"),
                    4 => format!("mouse forward {phase}"),
                    n if n >= 0 => format!("Button {} {phase}", n + 1),
                    _ => format!("mouse other {phase}"),
                },
                _ => format!("mouse event {phase}"),
            };
            (kind, summary)
        }
        super::keycodes::SYSTEM_DEFINED => {
            let Some((name, down, repeat)) = system_key(event) else {
                return;
            };
            if repeat && down {
                return;
            }
            let phase = if down { "down" } else { "up" };
            let kind = if down { "keyDown" } else { "keyUp" };
            (kind.to_string(), format!("key {name} {phase}"))
        }
        MOUSE_MOVED | LEFT_MOUSE_DRAGGED | RIGHT_MOUSE_DRAGGED | OTHER_MOUSE_DRAGGED => {
            if !should_emit_cursor(ts_ms) {
                return;
            }
            let loc = unsafe { CGEventGetLocation(event) };
            let summary = format!("cursor ({:.0},{:.0})", loc.x, loc.y);
            ("mouseMoved".into(), summary)
        }
        SCROLL_WHEEL => {
            let dy =
                unsafe { CGEventGetIntegerValueField(event, SCROLL_DELTA_AXIS_1) };
            let dx =
                unsafe { CGEventGetIntegerValueField(event, SCROLL_DELTA_AXIS_2) };
            let summary = format!("scroll Δ({dx},{dy})");
            ("scrollWheel".into(), summary)
        }
        _ => {
            if let Some(activator) = key_activator(event) {
                if let crate::domain::profile::Activator::Key { name } = activator {
                    let summary = format!("event {etype} · {name}");
                    (format!("cgEvent{etype}"), summary)
                } else {
                    return;
                }
            } else {
                let summary = format!("event type {etype}");
                (format!("cgEvent{etype}"), summary)
            }
        }
    };

    // Linkly's own injected events carry its pid; hardware events carry none.
    let pid = unsafe { CGEventGetIntegerValueField(event, EVENT_SOURCE_UNIX_PROCESS_ID) };
    let own = pid == i64::from(std::process::id());
    let source_kind = match etype {
        KEY_DOWN | KEY_UP | FLAGS_CHANGED | super::keycodes::SYSTEM_DEFINED => {
            Some(SourceKind::Key)
        }
        LEFT_DOWN | LEFT_UP | RIGHT_DOWN | RIGHT_UP | OTHER_DOWN | OTHER_UP => {
            Some(SourceKind::Button)
        }
        MOUSE_MOVED | LEFT_MOUSE_DRAGGED | RIGHT_MOUSE_DRAGGED | OTHER_MOUSE_DRAGGED
        | SCROLL_WHEEL => Some(SourceKind::Pointer),
        _ => None,
    };
    let line = InputEventLine {
        ts_ms,
        source: "os",
        kind,
        summary: summary.clone(),
        detail: summary,
        device: own.then(|| "Linkly".to_string()),
        link: None,
        device_hint: if own {
            None
        } else {
            source_kind.map(|k| (k, Instant::now()))
        },
        os_keycode: matches!(etype, KEY_DOWN | KEY_UP | FLAGS_CHANGED).then(|| {
            unsafe { CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE) as u16 }
        }),
    };
    input_monitor::publish(line);
}
