//! Buttons that send no normal event (undeclared bits in a mouse's HID report, like
//! the catalog trackball's Fn keys), made usable on any mouse.
//!
//! Learning (armed while any trigger capture is open): a bit that turns on and off on its own (no
//! other bit of that byte changing meanwhile — pointer motion changes several) becomes
//! a `RawButton` activator. Runtime: edges of the bits used in the profile run the
//! normal trigger pipeline (`domain::os_input`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::domain::profile::{Activator, Profile};

/// A real press is held at least this long and at most this long.
const PRESS_MIN: Duration = Duration::from_millis(30);
const PRESS_MAX: Duration = Duration::from_secs(3);

static LEARNING: AtomicBool = AtomicBool::new(false);
/// `RawButton` activators the profile uses (only their edges are dispatched).
static WATCHED: LazyLock<Mutex<Vec<Activator>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// (device ref, report id) → last report bytes.
static LAST: LazyLock<Mutex<HashMap<(usize, u32), Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// device ref → (device key `vid-pid`, product name).
static DEVICES: LazyLock<Mutex<HashMap<usize, (String, String)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct Candidate {
    device: usize,
    report: u32,
    byte: usize,
    bit: u8,
    since: Instant,
}
static CANDIDATE: Mutex<Option<Candidate>> = Mutex::new(None);

pub fn set_learning(active: bool) {
    LEARNING.store(active, Ordering::SeqCst);
    *CANDIDATE.lock() = None;
    if active {
        crate::platform::input_sources::ensure_started();
    }
}

/// Profile changed: remember which raw bits to dispatch.
pub fn sync_from_profile(profile: &Profile) {
    let mut watched = Vec::new();
    let mut push = |activator: &Option<Activator>| {
        if let Some(a @ Activator::RawButton { .. }) = activator {
            watched.push(a.clone());
        }
    };
    for entry in &profile.button_mappings {
        push(&entry.activator);
    }
    for entry in &profile.custom_mappings {
        push(&entry.activator.trigger);
    }
    push(&profile.ball_scroll.hold_activator);
    push(&profile.ball_scroll.toggle_activator);
    push(&profile.gestures.hold_activator);
    push(&profile.gestures.toggle_activator);
    let any = !watched.is_empty();
    *WATCHED.lock() = watched;
    if any {
        crate::platform::input_sources::ensure_started();
    }
}

/// A pointing device appeared (called on the input-sources run loop).
pub fn attach(device: usize, vendor_id: u16, product_id: u16, product: &str) {
    // The catalog trackball's extra buttons have built-in support.
    if crate::domain::device::is_catalog_device(vendor_id, product_id) {
        return;
    }
    DEVICES
        .lock()
        .insert(device, (format!("{vendor_id}-{product_id}"), product.to_string()));
}

pub fn detach(device: usize) {
    DEVICES.lock().remove(&device);
    LAST.lock().retain(|(dev, _), _| *dev != device);
}

/// Wanted only for attached (non-catalog) devices.
pub fn wants(device: usize) -> bool {
    DEVICES.lock().contains_key(&device)
}

/// One raw input report from `device`.
pub fn on_report(device: usize, report_id: u32, bytes: &[u8]) {
    let Some((device_key, name)) = DEVICES.lock().get(&device).cloned() else {
        return;
    };
    let previous = LAST
        .lock()
        .insert((device, report_id), bytes.to_vec())
        .unwrap_or_else(|| vec![0; bytes.len()]);
    let learning = LEARNING.load(Ordering::SeqCst);
    let watched = WATCHED.lock().clone();
    if !learning && watched.is_empty() {
        return;
    }
    for (byte, (&now, &before)) in bytes.iter().zip(previous.iter()).enumerate() {
        let changed = now ^ before;
        if changed == 0 {
            continue;
        }
        let lone = changed.count_ones() == 1;
        for bit in 0..8u8 {
            if changed & (1 << bit) == 0 {
                continue;
            }
            let down = now & (1 << bit) != 0;
            let index = (byte * 8) as u16 + u16::from(bit);
            if learning {
                learn_edge(device, report_id, byte, bit, down, lone, &device_key, &name);
            }
            for activator in &watched {
                if let Activator::RawButton { device: d, report, bit: b, .. } = activator {
                    if *d == device_key && u32::from(*report) == report_id && *b == index {
                        crate::platform::input_monitor::publish_raw_button(&name, index, down);
                        crate::domain::os_input::dispatch(activator, down);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn learn_edge(
    device: usize,
    report: u32,
    byte: usize,
    bit: u8,
    down: bool,
    lone: bool,
    device_key: &str,
    name: &str,
) {
    let mut candidate = CANDIDATE.lock();
    let same = candidate.as_ref().is_some_and(|c| {
        c.device == device && c.report == report && c.byte == byte && c.bit == bit
    });
    if down {
        // A new lone press starts a candidate; noise in the candidate's byte drops it.
        if lone {
            *candidate = Some(Candidate { device, report, byte, bit, since: Instant::now() });
        } else if candidate.as_ref().is_some_and(|c| c.device == device && c.byte == byte) {
            *candidate = None;
        }
        return;
    }
    if !same || !lone {
        if candidate.as_ref().is_some_and(|c| c.device == device && c.byte == byte) {
            *candidate = None;
        }
        return;
    }
    let Some(since) = candidate.take().map(|c| c.since) else {
        return;
    };
    if !(PRESS_MIN..=PRESS_MAX).contains(&since.elapsed()) {
        return;
    }
    // A declared button (left / right / …) also reports a HID button value; hidden
    // ones don't. Never learn a button macOS already delivers as a click.
    if crate::platform::input_sources::near(crate::platform::input_sources::SourceKind::Button, since)
        .is_some()
    {
        return;
    }
    let activator = Activator::RawButton {
        device: device_key.to_string(),
        report: report.min(255) as u8,
        bit: (byte * 8) as u16 + u16::from(bit),
        name: Some(name.to_string()),
    };
    log::info!("raw button learned: {activator:?}");
    crate::platform::capture::emit_learned_activator(activator);
}
