//! One device, several connections: a mouse reports a different product id over its dongle,
//! Bluetooth and a cable. Those ids share one set of settings, stored under one of them.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::domain::device::is_catalog_device;
use crate::domain::profile::Profile;
use crate::persistence::device_link_store;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceLinks {
    /// device key (`vid-pid`) → product name, for every device seen.
    names: BTreeMap<String, String>,
    /// device key → the key its settings are stored under.
    links: BTreeMap<String, String>,
}

static LINKS: LazyLock<Mutex<DeviceLinks>> =
    LazyLock::new(|| Mutex::new(device_link_store::load()));

/// The model number in a product name ("TB900 EQ BT" → "tb900").
fn model_number(name: &str) -> Option<String> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .find(|word| {
            word.len() >= 4
                && word.starts_with(|c: char| c.is_ascii_alphabetic())
                && word.chars().filter(char::is_ascii_digit).count() >= 2
                && !["usb", "ble", "bt"].iter().any(|p| word.starts_with(p))
        })
}

fn vendor(key: &str) -> &str {
    key.split('-').next().unwrap_or(key)
}

impl DeviceLinks {
    fn canonical<'a>(&'a self, key: &'a str) -> &'a str {
        self.links.get(key).map_or(key, String::as_str)
    }

    /// Link devices of one vendor and model. A group keeps the key it already has; a new one
    /// takes the key with the most settings.
    fn update(&mut self, profile: &Profile) -> bool {
        let mut groups: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        // A configured device not seen since links exist is known by the user's name for it.
        let named = profile
            .input_device_settings
            .iter()
            .filter(|(key, _)| !self.names.contains_key(*key))
            .filter_map(|(key, settings)| Some((key, settings.display_name.as_ref()?)));
        for (key, name) in self.names.iter().chain(named) {
            if let Some(model) = model_number(name) {
                groups.entry((vendor(key).into(), model)).or_default().push(key.clone());
            }
        }
        let before = self.links.clone();
        for keys in groups.into_values().filter(|keys| keys.len() > 1) {
            let current = keys.iter().find_map(|key| self.links.get(key));
            // Joining with triggers of its own while the group has none: it takes over.
            let heaviest = keys
                .iter()
                .rev()
                .filter(|key| !self.links.contains_key(*key))
                .max_by_key(|key| settings_weight(profile, key));
            let has_rows = |key: &&String| settings_weight(profile, key).0 > 0;
            let main = current
                .filter(has_rows)
                .or(heaviest.filter(has_rows))
                .or(current)
                .or(heaviest)
                .cloned();
            let Some(main) = main else { continue };
            self.links.remove(&main);
            for key in keys.into_iter().filter(|key| *key != main) {
                self.links.insert(key, main.clone());
            }
        }
        self.links != before
    }

    fn expand(&self, profile: &mut Profile) {
        for (key, main) in &self.links {
            match profile.input_device_settings.get(main).cloned() {
                Some(settings) => profile.input_device_settings.insert(key.clone(), settings),
                None => profile.input_device_settings.remove(key),
            };
            match profile.device_trigger_overrides.get(main).cloned() {
                Some(rows) => profile.device_trigger_overrides.insert(key.clone(), rows),
                None => profile.device_trigger_overrides.remove(key),
            };
        }
    }
}

fn settings_weight(profile: &Profile, key: &str) -> (usize, bool) {
    let rows = profile
        .device_trigger_overrides
        .get(key)
        .and_then(|bundle| bundle.button_mappings.as_ref())
        .map_or(0, Vec::len);
    let named = profile
        .input_device_settings
        .get(key)
        .is_some_and(|settings| settings.display_name.is_some());
    (rows, named)
}

/// A device showed up. A new one may be another connection of a known device.
pub fn note(vendor_id: u16, product_id: u16, name: &str) {
    if is_catalog_device(vendor_id, product_id) {
        return;
    }
    let key = format!("{vendor_id}-{product_id}");
    {
        let mut links = LINKS.lock();
        if links.names.get(&key).is_some_and(|known| known == name) {
            return;
        }
        links.names.insert(key, name.into());
        device_link_store::save(&links);
    }
    // Off this thread: callers sit in IOKit callbacks.
    let _ = std::thread::Builder::new()
        .name("device-links".into())
        .spawn(crate::domain::remap_session::resync);
}

/// The key a device's settings are stored and shown under.
pub fn canonical(key: &str) -> String {
    LINKS.lock().canonical(key).into()
}

/// The profile as the input code needs it: every connection of a device has its settings.
pub fn expand(profile: &Profile) -> Profile {
    let mut links = LINKS.lock();
    if links.update(profile) {
        log::info!("device links: {:?}", links.links);
        device_link_store::save(&links);
    }
    let mut expanded = profile.clone();
    links.expand(&mut expanded);
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::model::{DeviceTriggerOverride, InputDeviceSettings};
    use crate::domain::profile::ButtonMappingEntry;

    const DONGLE: &str = "1149-33340";
    const BLUETOOTH: &str = "1149-33341";
    const CABLE: &str = "1149-33339";

    fn links(names: &[(&str, &str)]) -> DeviceLinks {
        DeviceLinks {
            names: names.iter().map(|(k, n)| ((*k).into(), (*n).into())).collect(),
            ..Default::default()
        }
    }

    fn configured(key: &str) -> Profile {
        let mut profile = Profile::default();
        profile.device_trigger_overrides.insert(
            key.into(),
            DeviceTriggerOverride {
                button_mappings: Some(vec![ButtonMappingEntry {
                    id: "row".into(),
                    activator: None,
                    binding: crate::domain::profile::ButtonBinding::from_click(
                        crate::domain::profile::Action::Default,
                    ),
                }]),
                ..Default::default()
            },
        );
        profile
    }

    #[test]
    fn connections_of_one_model_share_the_configured_key() {
        let mut links = links(&[
            (DONGLE, "Expert Mouse Pro TB900 EQ 2.4GHz"),
            (BLUETOOTH, "TB900 EQ BT"),
        ]);
        let mut profile = configured(DONGLE);
        profile.input_device_settings.insert(
            BLUETOOTH.into(),
            InputDeviceSettings { rotation: 90, ..Default::default() },
        );
        assert!(links.update(&profile));
        assert_eq!(links.canonical(BLUETOOTH), DONGLE);
        assert_eq!(links.canonical(DONGLE), DONGLE);

        links.expand(&mut profile);
        assert!(profile.device_trigger_overrides.contains_key(BLUETOOTH));
        // The dongle has no rotation, so neither has Bluetooth.
        assert!(!profile.input_device_settings.contains_key(BLUETOOTH));

        // A connection seen later joins the same key.
        links.names.insert(CABLE.into(), "Expert Mouse Pro TB900 EQ".into());
        // …even with triggers of its own.
        let mut both = configured(CABLE);
        both.device_trigger_overrides.extend(configured(DONGLE).device_trigger_overrides);
        assert!(links.update(&both));
        assert_eq!(links.canonical(CABLE), DONGLE);
        assert_eq!(links.canonical(DONGLE), DONGLE);
    }

    #[test]
    fn a_configured_connection_seen_last_keeps_its_settings() {
        let mut links = links(&[(BLUETOOTH, "TB900 EQ BT"), (CABLE, "TB900 EQ")]);
        links.update(&Profile::default());
        assert_eq!(links.canonical(BLUETOOTH), links.canonical(CABLE));
        links.names.insert(DONGLE.into(), "TB900 EQ 2.4GHz".into());
        links.update(&configured(DONGLE));
        for key in [DONGLE, BLUETOOTH, CABLE] {
            assert_eq!(links.canonical(key), DONGLE);
        }
    }

    #[test]
    fn a_device_not_seen_yet_is_known_by_its_display_name() {
        let mut links = links(&[(BLUETOOTH, "TB900 EQ BT")]);
        let mut profile = configured(DONGLE);
        profile.input_device_settings.insert(
            DONGLE.into(),
            InputDeviceSettings { display_name: Some("TB900".into()), ..Default::default() },
        );
        links.update(&profile);
        assert_eq!(links.canonical(BLUETOOTH), DONGLE);
    }

    #[test]
    fn other_devices_stay_apart() {
        let mut links = links(&[
            (DONGLE, "Expert Mouse Pro TB900 EQ 2.4GHz"),
            ("1149-1", "Expert Mouse TB800 EQ"),
            ("1133-2", "TB900"),
            ("1133-3", "USB Receiver 2.4GHz"),
            ("1133-4", "Wireless Receiver 2.4GHz"),
        ]);
        assert!(!links.update(&Profile::default()));
        assert!(links.links.is_empty());
    }
}
