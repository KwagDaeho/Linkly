//! Keyboard registry (IOHIDManager), per-device key remaps applied with `hidutil`,
//! and per-device key capture for the remap editor.
//!
//! Key capture reads raw HID values from the chosen device only, so the captured key is
//! the physical one (before any `UserKeyMapping`). Mouse buttons, wheels and media keys of
//! that device are captured by the event tap (`capture_input`).

use serde::Serialize;

pub const KEY_CAPTURE_EVENT: &str = "key-remap-capture";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardInfo {
    pub device_key: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct KeyCapture {
    device_key: String,
    activator: crate::domain::profile::Activator,
}

#[cfg(target_os = "macos")]
pub use imp::*;

#[cfg(not(target_os = "macos"))]
mod stub {
    use super::*;
    use crate::domain::profile::{ButtonMappingEntry, Profile};
    pub fn start() {}
    pub fn set_profile(_profile: &Profile) {}
    pub fn proxy_rows() -> Vec<ButtonMappingEntry> {
        Vec::new()
    }
    pub fn proxy_alias(_name: &str) -> Option<crate::domain::profile::Activator> {
        None
    }
    pub fn label_of(device_key: &str) -> String {
        device_key.into()
    }
    pub fn is_proxy_key(_name: &str) -> bool {
        false
    }
    pub fn is_remap_output(_code: u16, _device: Option<&str>) -> bool {
        false
    }
    pub fn proxy_origin(_name: &str) -> Option<(String, String)> {
        None
    }
    pub fn connected_keyboards() -> Vec<KeyboardInfo> {
        Vec::new()
    }
    pub fn set_capture(_armed: bool, _device_key: Option<String>) {}
    pub fn clear_all() {}
    pub fn held_modifier_bits() -> u8 {
        0
    }
    pub fn modifier_flags_for_keycode_side(_bit_index: usize) -> u64 {
        0
    }
    pub fn modifier_flag_pair(_bit_index: usize) -> (u64, u64) {
        (0, 0)
    }
    pub fn merge_needed() -> bool {
        false
    }
    pub fn helper_targets() -> (
        Vec<KeyboardInfo>,
        std::collections::HashMap<String, Vec<(u64, u64)>>,
    ) {
        (Vec::new(), Default::default())
    }
    pub fn on_helper_key(_device_key: &str, _page: u32, _usage: u32, _down: bool) {}
    pub fn external_keyboard_count() -> usize {
        0
    }
}
#[cfg(not(target_os = "macos"))]
pub use stub::*;

#[cfg(target_os = "macos")]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::{LazyLock, Once, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    use parking_lot::Mutex;

    use super::{KeyCapture, KeyboardInfo, KEY_CAPTURE_EVENT};
    use crate::domain::device_links::canonical;
    use crate::domain::hid_keys;
    use crate::domain::profile::key_remap::{self, DeviceKeyPlan, KeyResolver};
    use crate::domain::profile::{Activator, ButtonMappingEntry, Profile};
    use crate::platform::app_bus;
    use crate::platform::iohid::{self, IOHIDDeviceRef, IOHIDValueRef, IOReturn};

    const KEYBOARD_PAGE: u32 = 0x07;
    /// Debounce bursts (multi-interface attach, rapid profile edits) into one pass.
    const RESYNC_DEBOUNCE: Duration = Duration::from_millis(250);
    /// The HID event service can appear after the IOHIDDevice match — apply again.
    const ATTACH_SECOND_PASS: Duration = Duration::from_millis(1500);

    static START: Once = Once::new();
    static RESYNC: OnceLock<Mutex<Sender<()>>> = OnceLock::new();
    static PLAN: LazyLock<Mutex<DeviceKeyPlan>> =
        LazyLock::new(|| Mutex::new(DeviceKeyPlan::default()));
    /// IOHIDDeviceRef (as usize) → keyboard; one keyboard may expose several interfaces.
    static KEYBOARDS: LazyLock<Mutex<HashMap<usize, KeyboardInfo>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    /// Interfaces of built-in keyboards (the HID helper leaves those to macOS).
    static BUILT_IN: LazyLock<Mutex<std::collections::HashSet<usize>>> =
        LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));
    /// device key → pairs last written with `hidutil` (absent = untouched by Linkly).
    static APPLIED: LazyLock<Mutex<HashMap<String, Vec<(u64, u64)>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    static CAPTURE_ARMED: AtomicBool = AtomicBool::new(false);
    /// Keyboard slot (IOHIDDeviceRef, or a helper keyboard id) → held modifier bits (bit n = usage 0xE0 + n), after remaps.
    static HELD_MODS: LazyLock<Mutex<HashMap<usize, u8>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    static HELD_BITS: AtomicU8 = AtomicU8::new(0);
    static CAPTURE_DEVICE: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
    /// Keys one report of the captured device brought down so far, and when.
    static CAPTURE_KEYS: Mutex<Option<(Instant, Vec<u16>)>> = Mutex::new(None);
    /// Keys of one report (a button that sends ⌘[) arrive within this; typed ones do not.
    const ONE_REPORT: Duration = Duration::from_millis(5);
    /// Device of the last key edge, for events that carry no sender (media keys).
    static LAST_EDGE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    const EDGE_FRESH: Duration = Duration::from_millis(500);

    pub fn start() {
        START.call_once(|| {
            let (tx, rx) = mpsc::channel::<()>();
            let _ = RESYNC.set(Mutex::new(tx));
            let _ = thread::Builder::new()
                .name("link-key-remap".into())
                .spawn(move || loop {
                    if rx.recv().is_err() {
                        return;
                    }
                    loop {
                        match rx.recv_timeout(RESYNC_DEBOUNCE) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    apply();
                });
            let _ = thread::Builder::new()
                .name("link-keyboards".into())
                .spawn(run_hid_manager);
        });
    }

    fn resync() {
        if let Some(tx) = RESYNC.get() {
            let _ = tx.lock().send(());
        }
    }

    fn usage_for_name(name: &str) -> Option<u16> {
        crate::platform::inject::key_code_for_name(name).and_then(hid_keys::usage_for_keycode)
    }

    /// Recompute per-keyboard remaps from the profile's device triggers.
    pub fn set_profile(profile: &Profile) {
        crate::platform::hid_helper::set_enabled(profile.enabled);
        let mouse_rows = profile
            .device_trigger_overrides
            .values()
            .flat_map(|bundle| bundle.button_mappings.iter().flatten())
            .any(|row| matches!(row.activator, Some(Activator::Mouse { .. })));
        if profile.enabled && (mouse_rows || !profile.custom_mappings.is_empty()) {
            crate::platform::input_sources::ensure_started();
        }
        let next = if profile.enabled {
            key_remap::plan(
                profile,
                &KeyResolver {
                    activator: &usage_for_name,
                    stroke: &usage_for_name,
                },
            )
        } else {
            DeviceKeyPlan::default()
        };
        let mut current = PLAN.lock();
        let changed = current.pairs != next.pairs;
        *current = next;
        drop(current);
        if changed {
            resync();
        }
    }

    /// Hidden trigger rows on proxy keys (merged into the live trigger list).
    pub fn proxy_rows() -> Vec<ButtonMappingEntry> {
        PLAN.lock().proxy_rows.clone()
    }

    /// Input a proxy key stands for (e.g. `F20` → mouse button 25), if any.
    pub fn proxy_alias(name: &str) -> Option<crate::domain::profile::Activator> {
        PLAN.lock().aliases.get(name).cloned()
    }

    /// A spare F-key Linkly uses as a stand-in for a device trigger (internal detail).
    pub fn is_proxy_key(name: &str) -> bool {
        PLAN.lock().origins.contains_key(name)
    }

    /// Physical key and keyboard label a proxy key relays (e.g. `F20` → `P`, "키보드 L").
    pub fn proxy_origin(name: &str) -> Option<(String, String)> {
        let (device_key, key) = PLAN.lock().origins.get(name).cloned()?;
        Some((key, label_of(&device_key)))
    }

    /// Display name of a connected device.
    pub fn label_of(device_key: &str) -> String {
        connected_keyboards()
            .into_iter()
            .find(|k| k.device_key == device_key)
            .map(|k| {
                crate::platform::input_sources::label_for(k.vendor_id, k.product_id, &k.product_name)
            })
            .unwrap_or_else(|| device_key.into())
    }

    /// Device that sent the key edge macOS is reporting right now.
    pub fn last_edge_device() -> Option<String> {
        let last = LAST_EDGE.lock();
        last.as_ref().filter(|(_, at)| at.elapsed() < EDGE_FRESH).map(|(key, _)| key.clone())
    }

    fn note_edge(device_key: &str) {
        *LAST_EDGE.lock() = Some((device_key.into(), Instant::now()));
    }

    pub fn connected_keyboards() -> Vec<KeyboardInfo> {
        let mut list: Vec<KeyboardInfo> = Vec::new();
        for info in KEYBOARDS.lock().values() {
            if !list.iter().any(|k| k.device_key == info.device_key) {
                list.push(info.clone());
            }
        }
        list.sort_by(|a, b| a.product_name.cmp(&b.product_name));
        list
    }

    /// External keyboards connected now. Interfaces of one keyboard count once; two
    /// keyboards sharing a vendor/product id are told apart by their product name.
    pub fn external_keyboard_count() -> usize {
        let built_in = BUILT_IN.lock();
        let mut seen: Vec<(String, String)> = Vec::new();
        for (device, info) in KEYBOARDS.lock().iter() {
            let id = (info.device_key.clone(), info.product_name.clone());
            if !built_in.contains(device) && !seen.contains(&id) {
                seen.push(id);
            }
        }
        seen.len()
    }

    /// Keyboards the HID helper should merge, with the remaps it must apply itself
    /// (`hidutil` mappings do not reach a seized keyboard).
    pub fn helper_targets() -> (Vec<KeyboardInfo>, HashMap<String, Vec<(u64, u64)>>) {
        (connected_keyboards(), PLAN.lock().pairs.clone())
    }

    /// Physical key edge reported by the HID helper (the keyboard is seized, so this
    /// process's own IOHID callbacks see nothing from it).
    pub fn on_helper_key(device_key: &str, page: u32, usage: u32, down: bool) {
        note_edge(device_key);
        if page != KEYBOARD_PAGE || !(0x04..=0xE7).contains(&usage) {
            return;
        }
        let Some(info) = connected_keyboards().into_iter().find(|k| k.device_key == device_key) else {
            return;
        };
        // Stable per-keyboard slot for held-modifier tracking (no IOHIDDeviceRef here).
        let slot = 0x8000_0000usize | (usize::from(info.vendor_id) << 16) | usize::from(info.product_id);
        handle_key(slot, info, usage, down);
    }

    /// Arm (or cancel) a one-shot capture of the next key pressed on `device_key`
    /// (`None` = any keyboard). The result is emitted as `KEY_CAPTURE_EVENT`.
    pub fn set_capture(armed: bool, device_key: Option<String>) {
        *CAPTURE_DEVICE.lock() = device_key;
        *CAPTURE_KEYS.lock() = None;
        CAPTURE_ARMED.store(armed, Ordering::SeqCst);
        if armed {
            crate::platform::capture::ensure_watch_tap();
            crate::platform::input_sources::ensure_started();
        }
    }

    pub fn capture_armed() -> bool {
        CAPTURE_ARMED.load(Ordering::SeqCst)
    }

    /// A capture is open for this device.
    pub fn capturing(device_key: &str) -> bool {
        capture_armed() && CAPTURE_DEVICE.lock().as_deref().is_none_or(|want| want == canonical(device_key))
    }

    /// Finish the open capture with `activator`.
    pub fn capture_input(device_key: String, activator: Activator) {
        if CAPTURE_ARMED.swap(false, Ordering::SeqCst) {
            let device_key = canonical(&device_key);
            app_bus::emit(KEY_CAPTURE_EVENT, KeyCapture { device_key, activator });
        }
    }

    /// The trigger for the keys of one report: a lone key, or a shortcut button.
    fn activator_for(usages: &[u16]) -> Option<Activator> {
        let name = |usage: u16| {
            hid_keys::keycode_for_usage(usage).map(crate::platform::capture::activator_name_for_keycode)
        };
        let mut modifiers: Vec<u16> =
            usages.iter().copied().filter(|u| (0xE0..=0xE7).contains(u)).collect();
        let key = usages.iter().copied().find(|u| !(0xE0..=0xE7).contains(u));
        match key {
            Some(key) if !modifiers.is_empty() => {
                modifiers.sort_unstable();
                Some(Activator::Shortcut {
                    modifiers: modifiers.into_iter().filter_map(name).collect(),
                    name: name(key)?,
                })
            }
            _ => Some(Activator::Key { name: name(*usages.first()?)? }),
        }
    }

    fn capture_key(device_key: String, usage: u16) {
        if hid_keys::keycode_for_usage(usage).is_none() {
            return;
        }
        let mut keys = CAPTURE_KEYS.lock();
        if let Some((since, usages)) = keys.as_mut() {
            if since.elapsed() <= ONE_REPORT {
                usages.push(usage);
            }
            return;
        }
        *keys = Some((Instant::now(), vec![usage]));
        drop(keys);
        thread::spawn(move || {
            thread::sleep(ONE_REPORT * 2);
            let keys = CAPTURE_KEYS.lock().take();
            if let Some(activator) = keys.and_then(|(_, usages)| activator_for(&usages)) {
                capture_input(device_key, activator);
            }
        });
    }

    /// Remaps live only while Linkly runs — drop them on quit.
    pub fn clear_all() {
        let applied: Vec<String> = APPLIED
            .lock()
            .drain()
            .filter(|(_, pairs)| !pairs.is_empty())
            .map(|(key, _)| key)
            .collect();
        for key in applied {
            run_hidutil(&key, &[]);
        }
    }

    fn apply() {
        let plan_pairs = PLAN.lock().pairs.clone();
        let keys: Vec<String> = connected_keyboards()
            .into_iter()
            .map(|k| k.device_key)
            .collect();
        for key in &keys {
            let want = plan_pairs.get(key).cloned().unwrap_or_default();
            let have = APPLIED.lock().get(key).cloned().unwrap_or_default();
            if want == have {
                continue;
            }
            if run_hidutil(key, &want) {
                APPLIED.lock().insert(key.clone(), want);
            }
        }
        APPLIED.lock().retain(|key, _| keys.contains(key));
    }

    fn run_hidutil(device_key: &str, pairs: &[(u64, u64)]) -> bool {
        let Some((vid, pid)) = device_key
            .split_once('-')
            .and_then(|(v, p)| Some((v.parse::<u16>().ok()?, p.parse::<u16>().ok()?)))
        else {
            return false;
        };
        let matching = format!(r#"{{"VendorID":{vid},"ProductID":{pid}}}"#);
        let entries: Vec<String> = pairs
            .iter()
            .map(|(src, dst)| {
                format!(
                    r#"{{"HIDKeyboardModifierMappingSrc":{src},"HIDKeyboardModifierMappingDst":{dst}}}"#
                )
            })
            .collect();
        let set = format!(r#"{{"UserKeyMapping":[{}]}}"#, entries.join(","));
        let started = std::time::Instant::now();
        match Command::new("/usr/bin/hidutil")
            .args(["property", "--matching", &matching, "--set", &set])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {
                log::info!(
                    "key remap: {device_key} ← {} pair(s) ({} ms)",
                    pairs.len(),
                    started.elapsed().as_millis()
                );
                true
            }
            Ok(status) => {
                log::warn!("hidutil failed for {device_key}: {status}");
                false
            }
            Err(err) => {
                log::warn!("hidutil spawn failed: {err}");
                false
            }
        }
    }

    fn run_hid_manager() {
        let matchings = [iohid::usage_matching(1, 6)];
        if !iohid::run_manager("keyboards", &matchings, on_match, on_remove, on_value) {
            log::error!("keyboards: IOHIDManagerCreate failed");
        }
    }

    fn keyboard_info(device: IOHIDDeviceRef) -> Option<KeyboardInfo> {
        let vendor_id = u16::try_from(iohid::device_int(device, "VendorID")?).ok()?;
        let product_id = u16::try_from(iohid::device_int(device, "ProductID")?).ok()?;
        let product_name = iohid::device_string(device, "Product")
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Keyboard".into());
        let lower = product_name.to_ascii_lowercase();
        if lower.contains("karabiner") || lower.contains("virtualhid") {
            return None;
        }
        Some(KeyboardInfo {
            device_key: format!("{vendor_id}-{product_id}"),
            vendor_id,
            product_id,
            product_name,
        })
    }

    extern "C" fn on_match(_: *mut c_void, _: IOReturn, _: *mut c_void, device: IOHIDDeviceRef) {
        let Some(info) = keyboard_info(device) else {
            return;
        };
        let key = info.device_key.clone();
        let built_in = iohid::device_bool(device, "Built-In").unwrap_or(false);
        log::info!(
            "keyboard attached: {key} ({}){}",
            info.product_name,
            if built_in { " built-in" } else { "" }
        );
        if built_in {
            BUILT_IN.lock().insert(device as usize);
        }
        crate::domain::device_links::note(info.vendor_id, info.product_id, &info.product_name);
        KEYBOARDS.lock().insert(device as usize, info);
        if merge_needed() {
            crate::platform::capture::ensure_watch_tap();
        }
        // A reconnected keyboard comes back without its mapping.
        APPLIED.lock().remove(&key);
        resync();
        let _ = thread::Builder::new()
            .name("key-remap-attach".into())
            .spawn(move || {
                thread::sleep(ATTACH_SECOND_PASS);
                APPLIED.lock().remove(&key);
                resync();
            });
    }

    extern "C" fn on_remove(_: *mut c_void, _: IOReturn, _: *mut c_void, device: IOHIDDeviceRef) {
        if HELD_MODS.lock().remove(&(device as usize)).is_some() {
            publish_held_flags();
        }
        BUILT_IN.lock().remove(&(device as usize));
        if KEYBOARDS.lock().remove(&(device as usize)).is_some() {
            resync();
        }
    }

    /// macOS keeps modifier state per keyboard (Shift on one keyboard does not shift a
    /// key typed on another). The event tap ORs these into key/mouse events.
    /// Bit n = HID usage 0xE0 + n is physically held on some keyboard (after remaps).
    pub fn held_modifier_bits() -> u8 {
        HELD_BITS.load(Ordering::Relaxed)
    }

    /// Merging only matters with more than one keyboard.
    pub fn merge_needed() -> bool {
        connected_keyboards().len() > 1
    }

    /// (generic CGEventFlags bit, device-dependent bit) for usage 0xE0 + n.
    const MODIFIER_FLAGS: [(u64, u64); 8] = [
        (0x0004_0000, 0x0000_0001), // left control
        (0x0002_0000, 0x0000_0002), // left shift
        (0x0008_0000, 0x0000_0020), // left option
        (0x0010_0000, 0x0000_0008), // left command
        (0x0004_0000, 0x0000_2000), // right control
        (0x0002_0000, 0x0000_0004), // right shift
        (0x0008_0000, 0x0000_0040), // right option
        (0x0010_0000, 0x0000_0010), // right command
    ];

    pub fn modifier_flags_for_keycode_side(bit_index: usize) -> u64 {
        let (generic, device) = modifier_flag_pair(bit_index);
        generic | device
    }

    /// (generic, device-dependent) CGEventFlags bits for usage 0xE0 + n.
    pub fn modifier_flag_pair(bit_index: usize) -> (u64, u64) {
        MODIFIER_FLAGS.get(bit_index).copied().unwrap_or((0, 0))
    }

    fn publish_held_flags() {
        let held = HELD_MODS.lock().values().fold(0u8, |acc, bits| acc | bits);
        HELD_BITS.store(held, Ordering::Relaxed);
    }

    /// Usage the key produces after Linkly's `hidutil` remap on that keyboard.
    fn effective_usage(device_key: &str, usage: u32) -> u32 {
        let src = 0x7_0000_0000u64 | u64::from(usage);
        APPLIED
            .lock()
            .get(device_key)
            .and_then(|pairs| pairs.iter().find(|(s, _)| *s == src))
            .map(|(_, dst)| (*dst & 0xFFFF) as u32)
            .unwrap_or(usage)
    }

    fn key_name(usage: u32) -> Option<String> {
        let code = hid_keys::keycode_for_usage(u16::try_from(usage).ok()?)?;
        Some(crate::platform::capture::activator_name_for_keycode(code))
    }

    /// Result key code → (keyboard label, released at) for keys a device remap produced.
    /// The viewer hides their OS copies: the trigger line already says what they became.
    static REMAP_OUT: LazyLock<Mutex<HashMap<u16, (String, Option<std::time::Instant>)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    /// The OS key-up can reach the viewer a moment after the physical release.
    const REMAP_OUT_GRACE: Duration = Duration::from_millis(500);

    fn note_remap_output(effective: u32, label: &str, down: bool) {
        let Some(code) = u16::try_from(effective)
            .ok()
            .and_then(hid_keys::keycode_for_usage)
        else {
            return;
        };
        let mut out = REMAP_OUT.lock();
        out.retain(|_, (_, up)| up.is_none_or(|at| at.elapsed() < REMAP_OUT_GRACE));
        if down {
            out.insert(code, (label.to_string(), None));
        } else if let Some(entry) = out.get_mut(&code) {
            entry.1 = Some(std::time::Instant::now());
        }
    }

    /// An OS key line (by key code) is the output of a remapped key on `device`.
    pub fn is_remap_output(code: u16, device: Option<&str>) -> bool {
        REMAP_OUT.lock().get(&code).is_some_and(|(label, up)| {
            device.is_none_or(|d| d == label)
                && up.is_none_or(|at| at.elapsed() < REMAP_OUT_GRACE)
        })
    }

    /// Event viewer for a key a device trigger remaps below the event tap: the physical
    /// key's Down, the trigger line, then its Up (the OS alone sees only the result).
    fn announce_physical(label: &str, usage: u32, effective: u32, down: bool) {
        use crate::platform::input_monitor;
        if !input_monitor::enabled() {
            return;
        }
        let Some(from) = key_name(usage) else {
            return;
        };
        input_monitor::publish_physical_key(label.to_string(), &from, down);
        if down {
            announce_remap(label, from, effective);
        }
    }

    /// Trigger line for a remap done by `hidutil`. Proxy keys with a hidden trigger row
    /// are announced when that row fires (`link_event`), so they are skipped here.
    fn announce_remap(label: &str, from: String, effective: u32) {
        use crate::domain::profile::{Action, Activator};
        use crate::platform::input_monitor;
        let action = if effective == 0 {
            Action::Disabled
        } else {
            let Some(to) = key_name(effective) else {
                return;
            };
            let plan = PLAN.lock();
            if plan.origins.contains_key(&to) {
                // Plain "key → mouse button" proxies never fire their row: show its action.
                if !plan.aliases.contains_key(&to) {
                    return;
                }
                let row = plan.proxy_rows.iter().find(|row| {
                    matches!(&row.activator, Some(Activator::Key { name }) if *name == to)
                });
                match row {
                    Some(row) => row.binding.click.clone(),
                    None => return,
                }
            } else {
                Action::KeyStroke { keys: vec![to] }
            }
        };
        let trigger = Activator::Key { name: from };
        let summary = format!(
            "link · {} → {}",
            input_monitor::activator_label(&trigger),
            crate::domain::link_event::format_action(&action)
        );
        input_monitor::publish_link(
            summary,
            input_monitor::LinkInfo {
                trigger: Some(trigger),
                gesture: false,
                action,
                long_press: false,
                scope: Some(label.to_string()),
            },
            Some(label.to_string()),
        );
    }

    fn note_modifier(slot: usize, device_key: &str, usage: u32, down: bool) {
        let effective = effective_usage(device_key, usage);
        if !(0xE0..=0xE7).contains(&effective) {
            return;
        }
        let bit = 1u8 << (effective - 0xE0);
        let mut held = HELD_MODS.lock();
        let entry = held.entry(slot).or_insert(0);
        if down {
            *entry |= bit;
        } else {
            *entry &= !bit;
        }
        drop(held);
        publish_held_flags();
    }

    extern "C" fn on_value(_: *mut c_void, _: IOReturn, _: *mut c_void, value: IOHIDValueRef) {
        let Some(value) = iohid::read_value(value) else {
            return;
        };
        // Media keys (consumer page, or Apple's own pages): events carry no sender.
        if matches!(value.page, 0x0C | 0xFF | 0xFF01) {
            if let Some(info) = KEYBOARDS.lock().get(&(value.device as usize)).cloned() {
                note_edge(&info.device_key);
                crate::platform::input_sources::note(
                    crate::platform::input_sources::SourceKind::Key,
                    crate::platform::input_sources::label_for(
                        info.vendor_id,
                        info.product_id,
                        &info.product_name,
                    ),
                );
            }
        }
        if value.page != KEYBOARD_PAGE {
            return;
        }
        let (usage, device, down) = (value.usage, value.device, value.value != 0);
        // 0x01–0x03 are rollover/error codes; usages past 0xE7 are not real keys.
        if !(0x04..=0xE7).contains(&usage) {
            return;
        }
        let Some(info) = KEYBOARDS.lock().get(&(device as usize)).cloned() else {
            return;
        };
        note_edge(&info.device_key);
        handle_key(device as usize, info, usage, down);
    }

    /// Viewer source, held modifiers and key capture for one physical key edge.
    /// `slot` identifies the keyboard interface for held-modifier tracking.
    fn handle_key(slot: usize, info: KeyboardInfo, usage: u32, down: bool) {
        let device_key = info.device_key;
        let label = crate::platform::input_sources::label_for(
            info.vendor_id,
            info.product_id,
            &info.product_name,
        );
        let effective = effective_usage(&device_key, usage);
        if effective != usage {
            // Before `note`: the viewer resolves the OS line's device from that note.
            note_remap_output(effective, &label, down);
        }
        crate::platform::input_sources::note(
            crate::platform::input_sources::SourceKind::Key,
            label.clone(),
        );
        if effective != usage {
            announce_physical(&label, usage, effective, down);
        }
        note_modifier(slot, &device_key, usage, down);
        if down && capturing(&device_key) {
            capture_key(device_key, usage as u16);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn one_report_is_one_button() {
            let back = Activator::Shortcut { modifiers: vec!["LeftMeta".into()], name: "[".into() };
            assert_eq!(activator_for(&[0x2F, 0xE3]), Some(back));
            let zoom = |usage| activator_for(&[usage, 0xE3]);
            assert_ne!(zoom(0x56), zoom(0x57));
            assert!(matches!(zoom(0x57), Some(Activator::Shortcut { name, .. }) if name == "keycode_69"));
            assert_eq!(activator_for(&[0xE3]), Some(Activator::Key { name: "LeftMeta".into() }));
            assert_eq!(activator_for(&[0x13]), Some(Activator::Key { name: "P".into() }));
        }
    }
}
