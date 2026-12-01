use crate::platform::capture;

#[tauri::command]
pub fn apply_capture_session(session: capture::CaptureSession) {
    capture::apply_capture_session(session);
}

#[tauri::command]
pub fn set_key_capture(active: bool) {
    capture::set_key_capture(active);
}

#[tauri::command]
pub fn set_activator_capture(active: bool) {
    capture::set_activator_capture(active);
}

#[tauri::command]
pub fn set_combo_activator_capture(active: bool) {
    capture::set_combo_activator_capture(active);
}

#[tauri::command]
pub fn set_combo_trigger_capture(active: bool) {
    capture::set_combo_trigger_capture(active);
}

#[tauri::command]
pub fn set_ui_modal(active: bool) {
    capture::set_ui_modal(active);
}

#[tauri::command]
pub fn merge_combo_capture_token(token: String) {
    capture::merge_combo_capture_token(token);
}

/// "Learn a hidden button": the next raw-only button press becomes the captured trigger.
#[tauri::command]
pub fn set_raw_button_learn(active: bool) {
    crate::platform::raw_buttons::set_learning(active);
}
