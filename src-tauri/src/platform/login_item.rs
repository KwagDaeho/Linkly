//! macOS System Settings “Login Items” (separate from Tauri LaunchAgent autostart).

/// Walks the list backwards by index (deleting while iterating forwards skipped items,
/// and a per-item `try` hid failures). Returns how many were removed.
#[cfg(target_os = "macos")]
const REMOVE_LOGIN_ITEMS_SCRIPT: &str = r#"
tell application "System Events"
  set removed to 0
  set allNames to name of every login item
  repeat with i from (count of allNames) to 1 by -1
    set itemName to (item i of allNames) as text
    set itemPath to ""
    try
      set itemPath to (path of login item i) as text
    end try
    if itemName is "Linkly" or itemName is "[DEV] Linkly" or itemName is "Elecom Huge Custom" or itemPath contains "Linkly.app" then
      delete login item i
      set removed to removed + 1
    end if
  end repeat
  return removed
end tell
"#;

#[cfg(target_os = "macos")]
pub fn remove_stale_login_items() {
    use std::process::Command;
    let out = Command::new("osascript")
        .arg("-e")
        .arg(REMOVE_LOGIN_ITEMS_SCRIPT)
        .output();
    match out {
        Ok(result) if result.status.success() => {
            let removed = String::from_utf8_lossy(&result.stdout);
            log::info!("removed {} macOS login item(s) for Linkly", removed.trim());
        }
        Ok(result) => {
            let stderr = String::from_utf8_lossy(&result.stderr);
            log::warn!("login item cleanup osascript failed: {stderr}");
        }
        Err(err) => log::warn!("login item cleanup spawn failed: {err}"),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn remove_stale_login_items() {}
