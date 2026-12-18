use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::device::ButtonId;

use super::action::{Action, MouseClickButton};
use super::activator::{ButtonMappingEntry, CustomMappingEntry};
use super::ball_scroll::BallScrollSettings;
use super::binding::ButtonBinding;
use super::gesture::GestureSettings;
use super::pointer::PointerSettings;

fn default_long_press_ms() -> u64 {
    450
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDeviceSettings {
    #[serde(default)]
    pub individual_link_enabled: bool,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub hidden: bool,
    /// Mouse / trackball / external trackpad turned on the desk: clockwise degrees (0, 90, 180, 270).
    #[serde(default)]
    pub rotation: u16,
    /// Mirror the cursor's horizontal / vertical motion (after rotating).
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    /// Extra horizontal / vertical cursor multipliers on top of the speed (1–5×).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    /// Extra horizontal / vertical scroll multipliers on top of the common speed (1–5×).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_scale_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_scale_y: Option<f64>,
    /// Scroll this device the opposite way of the common invert setting.
    #[serde(default)]
    pub invert_scroll_x: bool,
    #[serde(default)]
    pub invert_scroll_y: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTriggerOverride {
    #[serde(default)]
    pub button_mappings: Option<Vec<ButtonMappingEntry>>,
    #[serde(default)]
    pub custom_mappings: Option<Vec<CustomMappingEntry>>,
    #[serde(default)]
    pub long_press_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub buttons: HashMap<ButtonId, ButtonBinding>,
    pub pointer: PointerSettings,
    /// Ball movement → scroll while a toggle/hold activator is on.
    #[serde(default)]
    pub ball_scroll: BallScrollSettings,
    /// Draw a shape while a hold/toggle activator is on → fire its action.
    #[serde(default)]
    pub gestures: GestureSettings,
    /// Modifier/key + catalog button combos with their own bindings.
    #[serde(default)]
    pub custom_mappings: Vec<CustomMappingEntry>,
    /// Captured input → binding rows (UI list mappings).
    #[serde(default)]
    pub button_mappings: Vec<ButtonMappingEntry>,
    /// When true, remap engine is active.
    pub enabled: bool,
    /// Launch with the main window hidden (menu bar / tray only).
    #[serde(default)]
    pub start_minimized: bool,
    /// No menu bar icon; the window comes back from the Dock or Finder.
    #[serde(default)]
    pub hide_menu_bar_icon: bool,
    /// Hold duration before long-press fires (ms).
    #[serde(default = "default_long_press_ms")]
    pub long_press_ms: u64,
    #[serde(default)]
    pub input_device_settings: HashMap<String, InputDeviceSettings>,
    #[serde(default)]
    pub device_trigger_overrides: HashMap<String, DeviceTriggerOverride>,
}

/// Rotation / mirroring of one pointing device's motion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerTransform {
    pub vid: u16,
    pub pid: u16,
    pub rotation: u16,
    pub flip_x: bool,
    pub flip_y: bool,
    /// Extra screen-axis multipliers (1–5).
    pub scale_x: f64,
    pub scale_y: f64,
    /// Extra scroll multipliers (1–5) and reversals, on top of the common scroll settings.
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub invert_scroll_x: bool,
    pub invert_scroll_y: bool,
}

impl PointerTransform {
    fn new(vid: u16, pid: u16, settings: Option<&InputDeviceSettings>) -> Self {
        let scale = |s: Option<f64>| s.unwrap_or(1.0).clamp(1.0, 5.0);
        Self {
            vid,
            pid,
            rotation: settings.map_or(0, |s| s.rotation),
            flip_x: settings.is_some_and(|s| s.flip_x),
            flip_y: settings.is_some_and(|s| s.flip_y),
            scale_x: scale(settings.and_then(|s| s.scale_x)),
            scale_y: scale(settings.and_then(|s| s.scale_y)),
            scroll_x: scale(settings.and_then(|s| s.scroll_scale_x)),
            scroll_y: scale(settings.and_then(|s| s.scroll_scale_y)),
            invert_scroll_x: settings.is_some_and(|s| s.invert_scroll_x),
            invert_scroll_y: settings.is_some_and(|s| s.invert_scroll_y),
        }
    }

    pub fn active(&self) -> bool {
        matches!(self.rotation, 90 | 180 | 270)
            || self.flip_x
            || self.flip_y
            || self.scale_x > 1.0
            || self.scale_y > 1.0
            || self.scroll_x > 1.0
            || self.scroll_y > 1.0
            || self.invert_scroll_x
            || self.invert_scroll_y
    }

    /// Horizontal / vertical scroll multipliers for this device, negative when reversed.
    pub fn scroll_factors(&self) -> (f64, f64) {
        let signed = |f: f64, invert: bool| if invert { -f } else { f };
        (signed(self.scroll_x, self.invert_scroll_x), signed(self.scroll_y, self.invert_scroll_y))
    }
}

/// Apple's Bluetooth / USB vendor ids. The only Apple pointing devices offered are external
/// trackpads, which the HID helper must never take over.
const fn is_apple(vid: u16) -> bool {
    matches!(vid, 0x004c | 0x05ac)
}

impl Profile {
    /// Every mouse / trackball whose motion the user changed (Pointer tab), for the HID helper.
    pub fn pointer_transforms(&self) -> Vec<PointerTransform> {
        self.changed_devices(|vid| !is_apple(vid))
    }

    /// Every external trackpad whose motion the user changed (Pointer tab).
    pub fn trackpad_transforms(&self) -> Vec<PointerTransform> {
        self.changed_devices(is_apple)
    }

    fn changed_devices(&self, wanted: impl Fn(u16) -> bool) -> Vec<PointerTransform> {
        let mut out: Vec<_> = self
            .input_device_settings
            .iter()
            .filter_map(|(key, settings)| {
                let (vid, pid) = key.split_once('-')?;
                let transform =
                    PointerTransform::new(vid.parse().ok()?, pid.parse().ok()?, Some(settings));
                (transform.active() && wanted(transform.vid)).then_some(transform)
            })
            .collect();
        // Map order varies: keep it stable so an unchanged profile compares equal.
        out.sort_by_key(|t| (t.vid, t.pid));
        out
    }

    /// This device's transform (identity when none).
    pub fn pointer_transform(&self, vid: u16, pid: u16) -> PointerTransform {
        PointerTransform::new(vid, pid, self.input_device_settings.get(&format!("{vid}-{pid}")))
    }
}

impl Default for Profile {
    fn default() -> Self {
        let mut buttons = HashMap::new();
        for id in ButtonId::ALL {
            let action = match id {
                ButtonId::Fn1 => Action::MouseClick {
                    button: MouseClickButton::Middle,
                },
                _ => Action::Default,
            };
            buttons.insert(id, ButtonBinding::from_click(action));
        }

        Self {
            name: "Default".into(),
            buttons,
            pointer: PointerSettings::default(),
            ball_scroll: BallScrollSettings::default(),
            gestures: GestureSettings::default(),
            custom_mappings: Vec::new(),
            button_mappings: Vec::new(),
            enabled: true,
            start_minimized: false,
            hide_menu_bar_icon: false,
            long_press_ms: default_long_press_ms(),
            input_device_settings: HashMap::new(),
            device_trigger_overrides: HashMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InputDeviceSettings, Profile};

    #[test]
    fn trackpads_never_reach_the_hid_helper() {
        let mut profile = Profile::default();
        let turned = || InputDeviceSettings { rotation: 90, ..Default::default() };
        profile.input_device_settings.insert("76-613".into(), turned());
        profile.input_device_settings.insert("1390-284".into(), turned());
        let mice = profile.pointer_transforms();
        assert_eq!(mice.len(), 1);
        assert_eq!(mice[0].vid, 1390);
        let trackpads = profile.trackpad_transforms();
        assert_eq!(trackpads.len(), 1);
        assert_eq!((trackpads[0].vid, trackpads[0].rotation), (76, 90));
    }
}
