use crate::domain::device::ButtonId;

use super::handler::ButtonMaps;
use super::os_trigger::ACTIVE_OS_ENTRIES;
use super::state::{self, find_mapping_for_button};

/// Block parallel HID edges when this catalog button is remapped / not OS-passthrough.
pub fn is_reserved_catalog_button(id: ButtonId) -> bool {
    if id.is_hidden_from_macos() {
        return state::is_catalog_button_held(id);
    }
    state::is_catalog_button_held(id)
        || find_mapping_for_button(id).is_some_and(|e| state::entry_needs_app_handling(&e))
}

pub(crate) fn reconcile_active_os(maps: &mut ButtonMaps) {
    maps.active_os.retain(|entry_id, _| {
        maps.pending.contains_key(entry_id)
            || maps.held.contains_key(entry_id)
            // Auto-click: forgetting it here would leave it repeating after the release.
            || maps.key_repeats.contains_key(entry_id)
            || maps.scroll_repeats.contains_key(entry_id)
    });
    let live: std::collections::HashSet<String> = maps.active_os.keys().cloned().collect();
    ACTIVE_OS_ENTRIES.lock().retain(|id| live.contains(id));
    if maps.active_os.is_empty() && maps.pending.is_empty() && maps.held.is_empty() {
        ACTIVE_OS_ENTRIES.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::domain::engine::input::ActionRepeat;
    use crate::domain::profile::{Action, Activator};

    #[test]
    fn a_repeating_trigger_stays_active_until_released() {
        let mut maps = ButtonMaps::default();
        let key = Activator::Key { name: "PlayPause".into() };
        maps.active_os.insert("repeating".into(), key.clone());
        maps.active_os.insert("done".into(), key);
        maps.key_repeats.insert(
            "repeating".into(),
            ActionRepeat { action: Action::DoubleClick, next_at: Instant::now() },
        );
        reconcile_active_os(&mut maps);
        assert!(maps.active_os.contains_key("repeating"));
        assert!(!maps.active_os.contains_key("done"));
    }
}
