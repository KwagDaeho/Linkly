use std::fs;
use std::path::PathBuf;

use crate::constants::{APP_CONFIG_DIR, DEVICE_LINKS_FILENAME};
use crate::domain::device_links::DeviceLinks;

fn path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join(APP_CONFIG_DIR).join(DEVICE_LINKS_FILENAME))
}

pub fn load() -> DeviceLinks {
    path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save(links: &DeviceLinks) {
    let Some(path) = path() else { return };
    let saved = serde_json::to_string_pretty(links)
        .map_err(|e| e.to_string())
        .and_then(|raw| fs::write(path, raw).map_err(|e| e.to_string()));
    if let Err(err) = saved {
        log::warn!("device links not saved: {err}");
    }
}
