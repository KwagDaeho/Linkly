use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::domain::device::ButtonId;
use crate::domain::device::DeviceIdentityKey;
use crate::domain::profile::{
    activator_options_same, effective_button_mappings, Action, Activator, ButtonBinding,
    ButtonMappingEntry, MouseClickButton, Profile,
};
use crate::domain::remap;

static ENTRIES: LazyLock<Mutex<Vec<ButtonMappingEntry>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

/// Inputs bound by the trigger device's own rows (not the common ones).
static DEVICE_SCOPED: LazyLock<Mutex<Vec<Activator>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// The live row for this input is the trigger device's own row.
pub fn is_device_scoped(activator: &Activator) -> bool {
    DEVICE_SCOPED.lock().iter().any(|a| a.same_as(activator))
}

/// HID worker is mid–button-mapping press (until release edge).
static CATALOG_BUTTONS_HELD: LazyLock<Mutex<HashSet<ButtonId>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn set_catalog_button_held(id: ButtonId, held: bool) {
    let mut guard = CATALOG_BUTTONS_HELD.lock();
    if held {
        guard.insert(id);
    } else {
        guard.remove(&id);
    }
}

pub fn is_catalog_button_held(id: ButtonId) -> bool {
    CATALOG_BUTTONS_HELD.lock().contains(&id)
}

pub fn clear_catalog_buttons_held() {
    CATALOG_BUTTONS_HELD.lock().clear();
}

fn entries_changed(prev: &[ButtonMappingEntry], next: &[ButtonMappingEntry]) -> bool {
    if prev.len() != next.len() {
        return true;
    }
    prev.iter().zip(next.iter()).any(|(a, b)| {
        a.id != b.id
            || !activator_options_same(&a.activator, &b.activator)
            || a.binding.long_press_enabled != b.binding.long_press_enabled
            || a.binding.auto_click != b.binding.auto_click
            || format!("{:?}", a.binding.click) != format!("{:?}", b.binding.click)
            || format!("{:?}", a.binding.long_press) != format!("{:?}", b.binding.long_press)
    })
}

pub fn sync_from_profile(
    profile: &Profile,
    trigger_device: Option<DeviceIdentityKey>,
) -> bool {
    *DEVICE_SCOPED.lock() = if profile.enabled {
        crate::domain::profile::device_scoped_activators(profile, trigger_device)
    } else {
        Vec::new()
    };
    let next = if profile.enabled {
        effective_button_mappings(profile, trigger_device)
            .into_iter()
            .filter(|entry| entry.is_valid())
            .collect()
    } else {
        Vec::new()
    };
    let mut guard = ENTRIES.lock();
    let changed = entries_changed(&guard, &next);
    *guard = next;
    changed
}

pub fn uses_os_watch() -> bool {
    ENTRIES.lock().iter().any(|entry| {
        entry.activator.as_ref().is_some_and(Activator::is_os_input)
    })
}

/// Some device has a row the event tap must match by sender.
pub fn has_device_rows() -> bool {
    ENTRIES.lock().iter().any(|e| matches!(e.activator, Some(Activator::OnDevice { .. })))
}

pub fn entry_by_id(id: &str) -> Option<ButtonMappingEntry> {
    ENTRIES.lock().iter().find(|e| e.id == id).cloned()
}

pub fn hid_button_for_activator(activator: &Activator) -> Option<ButtonId> {
    match activator {
        Activator::Device { button } => Some(*button),
        Activator::Mouse { button } => hid_button_for_mouse(button),
        Activator::OnDevice { input, .. } => hid_button_for_activator(input),
        Activator::Key { .. }
        | Activator::RawButton { .. }
        | Activator::Shortcut { .. }
        | Activator::Scroll { .. } => None,
    }
}

pub fn hid_button_for_mouse(button: &MouseClickButton) -> Option<ButtonId> {
    match button {
        MouseClickButton::Left => Some(ButtonId::Left),
        MouseClickButton::Right => Some(ButtonId::Right),
        MouseClickButton::Middle => Some(ButtonId::Middle),
        MouseClickButton::Back => Some(ButtonId::Back),
        MouseClickButton::Forward => Some(ButtonId::Forward),
        MouseClickButton::Other { .. } => None,
    }
}

pub fn find_mapping_for_button(id: ButtonId) -> Option<ButtonMappingEntry> {
    ENTRIES
        .lock()
        .iter()
        .find(|entry| {
            matches!(
                entry.activator,
                Some(Activator::Device { button }) if button == id
            )
        })
        .cloned()
}

/// Same binding the HID engine applies: synced list row, then `profile.buttons`.
pub fn catalog_button_binding(profile: &Profile, id: ButtonId) -> ButtonBinding {
    if let Some(entry) = find_mapping_for_button(id) {
        return entry.binding.clone();
    }
    profile
        .buttons
        .get(&id)
        .cloned()
        .unwrap_or_else(|| ButtonBinding::from_click(Action::Default))
}

pub fn find_trigger(trigger: &Activator) -> Option<ButtonMappingEntry> {
    ENTRIES
        .lock()
        .iter()
        .find(|entry| {
            entry
                .activator
                .as_ref()
                .is_some_and(|stored| stored.same_as(trigger))
        })
        .cloned()
}

/// True when this row must swallow OS clicks / drive HID (not plain OS passthrough).
pub fn entry_needs_app_handling(entry: &ButtonMappingEntry) -> bool {
    let inject_id = inject_button_for_entry(entry);
    if entry.binding.waits_for_long_press() || entry.binding.uses_auto_click() {
        return true;
    }
    !remap::action_is_native_for(inject_id, &entry.binding.click)
}

pub fn inject_button_for_entry(entry: &ButtonMappingEntry) -> ButtonId {
    match &entry.activator {
        Some(activator) => hid_button_for_activator(activator).unwrap_or(ButtonId::Left),
        None => ButtonId::Left,
    }
}
