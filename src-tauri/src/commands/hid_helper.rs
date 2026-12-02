use crate::platform::hid_helper::{self, HelperStatus};

/// `async`: shells out to `systemextensionsctl`.
#[tauri::command]
pub async fn hid_helper_status() -> HelperStatus {
    hid_helper::status()
}

/// `async`: downloads the driver and waits on the administrator prompt.
#[tauri::command]
pub async fn hid_helper_install() -> Result<HelperStatus, String> {
    #[cfg(target_os = "macos")]
    hid_helper::install::install()?;
    Ok(hid_helper::status())
}

#[tauri::command]
pub async fn hid_helper_uninstall() -> Result<HelperStatus, String> {
    #[cfg(target_os = "macos")]
    hid_helper::install::uninstall()?;
    Ok(hid_helper::status())
}

#[tauri::command]
pub fn open_driver_extension_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return hid_helper::install::open_driver_settings();
    #[cfg(not(target_os = "macos"))]
    Ok(())
}
