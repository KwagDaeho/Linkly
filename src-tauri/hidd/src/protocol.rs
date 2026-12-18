//! Newline-delimited JSON between Linkly (client) and the helper (server).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const SOCKET_PATH: &str = "/var/run/linkly-hidd.sock";
/// The client must send something this often, or the helper releases every keyboard.
pub const CLIENT_TIMEOUT_MS: u64 = 3000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId {
    pub vid: u16,
    pub pid: u16,
}

impl DeviceId {
    /// Linkly's device key format (`vid-pid`, decimal).
    pub fn key(&self) -> String {
        format!("{}-{}", self.vid, self.pid)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Grab nothing when false (paused / feature off).
    pub enabled: bool,
    /// Keyboards to merge into the virtual keyboard.
    pub grab: Vec<DeviceId>,
    /// device key → `UserKeyMapping` pairs, applied before merging.
    #[serde(default)]
    pub remap: HashMap<String, Vec<(u64, u64)>>,
    /// Stream physical key edges back (input viewer / key capture).
    #[serde(default)]
    pub observe: bool,
    /// The user's "Use F1, F2, etc. keys as standard function keys" (the root helper
    /// cannot read the user's preferences itself).
    #[serde(default)]
    pub fn_keys_standard: bool,
    /// Mice / trackballs to seize and replay through the virtual mouse, rotated.
    #[serde(default)]
    pub pointers: Vec<PointerGrab>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerGrab {
    pub device: DeviceId,
    /// Clockwise degrees the device is turned on the desk: 0, 90, 180 or 270.
    pub rotation: u16,
    /// Mirror the cursor's horizontal / vertical motion (after rotating).
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    /// Extra screen-axis multipliers in hundredths (100 = 1×; 0 means 1× too).
    #[serde(default)]
    pub scale_x: u16,
    #[serde(default)]
    pub scale_y: u16,
    /// Extra pan (horizontal) / wheel (vertical) multipliers in hundredths (0 means 1×).
    #[serde(default)]
    pub scroll_x: u16,
    #[serde(default)]
    pub scroll_y: u16,
    /// Reverse the pan / wheel (Linkly's common scroll invert is applied on top).
    #[serde(default)]
    pub invert_scroll_x: bool,
    #[serde(default)]
    pub invert_scroll_y: bool,
}

impl PointerGrab {
    /// Anything to change (otherwise the device stays with macOS).
    pub fn active(&self) -> bool {
        matches!(self.rotation, 90 | 180 | 270)
            || self.flip_x
            || self.flip_y
            || self.scale_x > 100
            || self.scale_y > 100
            || self.scroll_x > 100
            || self.scroll_y > 100
            || self.invert_scroll_x
            || self.invert_scroll_y
    }

    /// Device motion → screen motion, before the extra multipliers.
    pub fn apply(&self, dx: i64, dy: i64) -> (i64, i64) {
        let (x, y) = rotate(self.rotation, dx, dy);
        (if self.flip_x { -x } else { x }, if self.flip_y { -y } else { y })
    }

    /// Extra multipliers for the screen axes.
    pub fn scales(&self) -> (f64, f64) {
        let factor = |s: u16| if s == 0 { 1.0 } else { f64::from(s) / 100.0 };
        (factor(self.scale_x), factor(self.scale_y))
    }

    /// Pan / wheel multipliers, negative when reversed.
    pub fn scroll_factors(&self) -> (f64, f64) {
        let factor = |s: u16, invert: bool| {
            let f = if s == 0 { 1.0 } else { f64::from(s) / 100.0 };
            if invert { -f } else { f }
        };
        (factor(self.scroll_x, self.invert_scroll_x), factor(self.scroll_y, self.invert_scroll_y))
    }
}

/// Cursor motion of a device turned `rotation` degrees clockwise, in screen axes.
pub fn rotate(rotation: u16, dx: i64, dy: i64) -> (i64, i64) {
    match rotation {
        90 => (-dy, dx),
        180 => (-dx, -dy),
        270 => (dy, -dx),
        _ => (dx, dy),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    Config(Config),
    Ping,
    /// Exit so launchd restarts the helper from the (updated) bundle.
    Restart,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Linkly version the helper was built with (restart it when the app differs).
    pub version: String,
    /// Input Monitoring granted to the helper (seizing fails without it).
    pub access_granted: bool,
    pub driver_activated: bool,
    pub driver_connected: bool,
    pub version_mismatched: bool,
    pub keyboard_ready: bool,
    /// Keyboards currently seized.
    pub grabbed: Vec<DeviceId>,
    /// Keyboards that could not be seized (e.g. no Input Monitoring).
    pub denied: Vec<DeviceId>,
    #[serde(default)]
    pub pointing_ready: bool,
    /// Mice currently seized (replayed through the virtual mouse).
    #[serde(default)]
    pub pointers_grabbed: Vec<DeviceId>,
    /// Unix seconds the helper started (the client restarts it when its binary is newer).
    #[serde(default)]
    pub started_at: u64,
    /// Transforms in effect on the seized mice (what the client asked for, once applied).
    #[serde(default)]
    pub pointers: Vec<PointerGrab>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerMessage {
    Status(Status),
    /// Physical key edge before remap (only while `observe`).
    Key {
        device: DeviceId,
        page: u32,
        usage: u32,
        down: bool,
    },
    /// Raw input report of a seized mouse (Linkly no longer receives it from IOKit).
    Report { device: DeviceId, data: Vec<u8> },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip() {
        let line = r#"{"type":"config","enabled":true,"grab":[{"vid":1,"pid":2}],"remap":{"1-2":[[30064771138,30064771072]]}}"#;
        let ClientMessage::Config(config) = serde_json::from_str(line).unwrap() else {
            panic!("not a config");
        };
        assert!(config.enabled && !config.observe);
        assert_eq!(config.grab, vec![DeviceId { vid: 1, pid: 2 }]);
        assert_eq!(config.remap["1-2"], vec![(0x7_0000_0042, 0x7_0000_0000)]);
    }

    #[test]
    fn rotation_turns_device_axes_into_screen_axes() {
        // Turned 90° clockwise, the device's "up" (-y) points right on the desk.
        assert_eq!(rotate(90, 0, -1), (1, 0));
        assert_eq!(rotate(90, 1, 0), (0, 1));
        assert_eq!(rotate(180, 3, -2), (-3, 2));
        assert_eq!(rotate(270, 0, -1), (-1, 0));
        assert_eq!(rotate(0, 4, 5), (4, 5));
    }

    #[test]
    fn flips_mirror_after_rotating() {
        let id = DeviceId { vid: 1, pid: 2 };
        let grab = |rotation, flip_x, flip_y| PointerGrab { device: id, rotation, flip_x, flip_y, ..Default::default() };
        assert!(!grab(0, false, false).active());
        assert!(grab(0, true, false).active());
        assert_eq!(grab(0, true, false).apply(3, 4), (-3, 4));
        assert_eq!(grab(0, false, true).apply(3, 4), (3, -4));
        // Rotate first (device up → screen right), then mirror horizontally.
        assert_eq!(grab(90, true, false).apply(0, -1), (-1, 0));
        let scaled = PointerGrab { scale_x: 250, ..grab(0, false, false) };
        assert!(scaled.active());
        assert_eq!(scaled.scales(), (2.5, 1.0));
        let scroll = PointerGrab { scroll_y: 200, invert_scroll_x: true, ..grab(0, false, false) };
        assert!(scroll.active());
        assert_eq!(scroll.scroll_factors(), (-1.0, 2.0));
        let legacy: PointerGrab =
            serde_json::from_str(r#"{"device":{"vid":1,"pid":2},"rotation":90}"#).unwrap();
        assert_eq!(legacy, grab(90, false, false));
    }

    #[test]
    fn ping_and_key_shapes() {
        assert_eq!(
            serde_json::from_str::<ClientMessage>(r#"{"type":"ping"}"#).unwrap(),
            ClientMessage::Ping
        );
        let key = ServerMessage::Key {
            device: DeviceId { vid: 1, pid: 2 },
            page: 7,
            usage: 0x24,
            down: true,
        };
        assert_eq!(
            serde_json::to_string(&key).unwrap(),
            r#"{"type":"key","device":{"vid":1,"pid":2},"page":7,"usage":36,"down":true}"#
        );
    }
}
