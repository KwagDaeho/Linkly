//! Newline-delimited JSON between Linkly (client) and the helper (server).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const SOCKET_PATH: &str = "/var/run/linkly-hidd.sock";
/// The client must send something this often, or the helper releases every keyboard.
pub const CLIENT_TIMEOUT_MS: u64 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
