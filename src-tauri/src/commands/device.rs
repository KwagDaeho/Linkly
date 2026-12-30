use crate::app::state::AppState;
use crate::domain::device;
use crate::domain::engine;
use tauri::State;

#[tauri::command]
pub fn list_devices(state: State<'_, AppState>) -> Vec<device::InputDeviceStatus> {
    state.engine.input_devices()
}

#[tauri::command]
pub fn get_connected(state: State<'_, AppState>) -> Option<device::DeviceInfo> {
    state.engine.connected_device()
}

#[tauri::command]
pub fn get_last_report(state: State<'_, AppState>) -> Option<engine::LastReport> {
    state.engine.last_report()
}

#[tauri::command]
pub fn button_catalog() -> Vec<serde_json::Value> {
    device::ButtonId::ALL
        .into_iter()
        .map(|id| {
            serde_json::json!({
                "id": id,
                "hiddenFromMacos": id.is_hidden_from_macos(),
            })
        })
        .collect()
}

/// Mice, trackballs and external trackpads connected now (Pointer tab rotation list).
#[tauri::command]
pub fn list_pointing_devices() -> Vec<crate::platform::pointer_speed::PointingDevice> {
    let mut devices = crate::platform::pointer_speed::mice();
    #[cfg(target_os = "macos")]
    for seized in crate::platform::input_sources::seized_mice() {
        if !devices.iter().any(|d| d.device_key == seized.device_key) {
            devices.push(seized);
        }
    }
    devices.sort_by(|a, b| a.product_name.cmp(&b.product_name));
    devices.extend(crate::platform::trackpad_rotation::trackpads());
    one_per_device(devices, |d| &mut d.device_key)
}

#[tauri::command]
pub fn list_keyboards() -> Vec<crate::platform::keyboards::KeyboardInfo> {
    one_per_device(crate::platform::keyboards::connected_keyboards(), |k| &mut k.device_key)
}

/// Connections of one device (dongle, Bluetooth, cable) show as that device, once.
fn one_per_device<T>(devices: Vec<T>, key: impl Fn(&mut T) -> &mut String) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    devices
        .into_iter()
        .filter_map(|mut device| {
            let slot = key(&mut device);
            *slot = crate::domain::device_links::canonical(slot);
            seen.insert(slot.clone()).then_some(device)
        })
        .collect()
}

/// Arm/cancel a one-shot physical key capture on `device_key` (any keyboard if `None`).
#[tauri::command]
pub fn set_key_remap_capture(armed: bool, device_key: Option<String>) {
    crate::platform::keyboards::set_capture(armed, device_key);
}
