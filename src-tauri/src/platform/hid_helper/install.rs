//! Install / remove the HID helper (root LaunchDaemon) and the virtual HID driver.
//!
//! One administrator prompt installs both. A classic `/Library/LaunchDaemons` plist is
//! used instead of `SMAppService`: with Linkly's self-signed certificate, SMAppService
//! refuses to launch a daemon whose binary changed (every update).

use std::path::{Path, PathBuf};
use std::process::Command;

pub const LABEL: &str = "com.kwagdaeho.linkly.hidd";
const PLIST_PATH: &str = "/Library/LaunchDaemons/com.kwagdaeho.linkly.hidd.plist";
const LOG_PATH: &str = "/Library/Logs/Linkly/hidd.log";

const DRIVER_VERSION: &str = "8.9.0";
const DRIVER_PKG_SHA256: &str = "bf2416f20094346fc5400a9b82a595ca857aa51d683ceed386f1c91b47663df8";
const DRIVER_MANAGER: &str =
    "/Applications/.Karabiner-VirtualHIDDevice-Manager.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Manager";
const DRIVER_BUNDLE_ID: &str = "org.pqrs.Karabiner-DriverKit-VirtualHIDDevice";

/// `linkly-hidd` next to the app executable (absent in `tauri dev` without a bundle).
pub fn helper_path() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.parent()?.join("linkly-hidd");
    path.is_file().then_some(path)
}

pub fn driver_installed() -> bool {
    Path::new(DRIVER_MANAGER).is_file() && Path::new(crate::platform::hid_helper::DRIVER_DAEMON).is_file()
}

pub fn driver_activated() -> bool {
    Command::new("/usr/bin/systemextensionsctl")
        .arg("list")
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|line| line.contains(DRIVER_BUNDLE_ID) && line.contains("[activated enabled]"))
        })
        .unwrap_or(false)
}

/// The daemon plist exists and points at this app's helper.
pub fn helper_installed() -> bool {
    let (Ok(plist), Some(helper)) = (std::fs::read_to_string(PLIST_PATH), helper_path()) else {
        return false;
    };
    plist.contains(&xml_escape(&helper.to_string_lossy()))
}

fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn plist_body(helper: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>Program</key>
	<string>{}</string>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>StandardErrorPath</key>
	<string>{LOG_PATH}</string>
</dict>
</plist>
"#,
        xml_escape(&helper.to_string_lossy())
    )
}

/// Single-quote for `/bin/sh`.
fn sh_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', r"'\''"))
}

fn work_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("linkly-hidd-install");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("임시 폴더 생성 실패: {e}"))?;
    Ok(dir)
}

fn download_driver(dir: &Path) -> Result<PathBuf, String> {
    let pkg = dir.join(format!("Karabiner-DriverKit-VirtualHIDDevice-{DRIVER_VERSION}.pkg"));
    let url = format!(
        "https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice/releases/download/v{DRIVER_VERSION}/Karabiner-DriverKit-VirtualHIDDevice-{DRIVER_VERSION}.pkg"
    );
    let ok = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--max-time", "120", "-o"])
        .arg(&pkg)
        .arg(&url)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("드라이버를 내려받지 못했습니다. 인터넷 연결을 확인해 주세요.".into());
    }
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(&pkg)
        .output()
        .map_err(|e| format!("드라이버 검증 실패: {e}"))?;
    let digest = String::from_utf8_lossy(&out.stdout);
    if digest.split_whitespace().next() != Some(DRIVER_PKG_SHA256) {
        return Err("내려받은 드라이버의 해시가 맞지 않아 설치를 중단했습니다.".into());
    }
    Ok(pkg)
}

/// Run `script` as root behind the macOS administrator prompt.
fn run_as_admin(script_path: &Path, prompt: &str) -> Result<(), String> {
    let command = format!("/bin/sh {}", sh_quote(&script_path.to_string_lossy()));
    let apple = format!(
        "do shell script \"{}\" with prompt \"{}\" with administrator privileges",
        command.replace('\\', "\\\\").replace('"', "\\\""),
        prompt.replace('"', "\\\"")
    );
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", &apple])
        .output()
        .map_err(|e| format!("osascript 실행 실패: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains("-128") {
        return Err("관리자 암호 입력이 취소되었습니다.".into());
    }
    Err(format!("설치 명령 실패: {}", err.trim()))
}

/// Download the driver if needed, install it and the helper daemon (one admin prompt),
/// then ask macOS to activate the driver.
pub fn install() -> Result<(), String> {
    let helper = helper_path().ok_or("이 빌드에는 헬퍼가 포함되어 있지 않습니다.")?;
    let dir = work_dir()?;
    let pkg = if driver_installed() {
        None
    } else {
        Some(download_driver(&dir)?)
    };
    let plist_tmp = dir.join(format!("{LABEL}.plist"));
    std::fs::write(&plist_tmp, plist_body(&helper)).map_err(|e| format!("설정 파일 작성 실패: {e}"))?;

    let mut script = String::from("set -e\n");
    if let Some(pkg) = &pkg {
        script += &format!("/usr/sbin/installer -pkg {} -target /\n", sh_quote(&pkg.to_string_lossy()));
    }
    script += "mkdir -p /Library/Logs/Linkly\n";
    script += &format!("/bin/launchctl bootout system/{LABEL} 2>/dev/null || true\n");
    script += &format!(
        "cp {} {PLIST_PATH}\nchown root:wheel {PLIST_PATH}\nchmod 644 {PLIST_PATH}\n",
        sh_quote(&plist_tmp.to_string_lossy())
    );
    script += &format!("/bin/launchctl bootstrap system {PLIST_PATH}\n");
    let script_path = dir.join("install.sh");
    std::fs::write(&script_path, script).map_err(|e| format!("설치 스크립트 작성 실패: {e}"))?;

    let result = run_as_admin(&script_path, "Linkly가 다중 키보드 사용을 위한 드라이버 및 헬퍼를 설치합니다.");
    let _ = std::fs::remove_dir_all(&dir);
    result?;

    if !driver_activated() {
        // Shows macOS's "system extension blocked" prompt; approval happens in Settings.
        let _ = Command::new(DRIVER_MANAGER).arg("activate").status();
    }
    log::info!("hid helper installed ({})", helper.display());
    Ok(())
}

/// Stop and remove the helper daemon. The driver stays (other apps may use it).
pub fn uninstall() -> Result<(), String> {
    let dir = work_dir()?;
    let script = format!(
        "/bin/launchctl bootout system/{LABEL} 2>/dev/null || true\nrm -f {PLIST_PATH}\n"
    );
    let script_path = dir.join("uninstall.sh");
    std::fs::write(&script_path, script).map_err(|e| format!("제거 스크립트 작성 실패: {e}"))?;
    let result = run_as_admin(&script_path, "Linkly가 키보드 합치기 헬퍼를 제거합니다.");
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// System Settings → Login Items & Extensions (driver extension approval).
pub fn open_driver_settings() -> Result<(), String> {
    for url in [
        "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
        "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension",
    ] {
        if tauri_plugin_opener::open_url(url, None::<&str>).is_ok() {
            return Ok(());
        }
    }
    Err("시스템 설정을 열지 못했습니다.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_points_at_helper() {
        let body = plist_body(Path::new("/Applications/Linkly.app/Contents/MacOS/linkly-hidd"));
        assert!(body.contains("<string>/Applications/Linkly.app/Contents/MacOS/linkly-hidd</string>"));
        assert!(body.contains(LABEL));
    }

    #[test]
    fn shell_quote_escapes_single_quotes() {
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
    }
}
