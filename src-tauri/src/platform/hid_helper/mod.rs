//! Client for `linkly-hidd`, the root helper that merges keyboards into one virtual
//! keyboard so modifiers combine across keyboards even under Secure Input.
//!
//! While the feature is on, a background thread keeps a socket to the helper, sends the
//! keyboards to grab plus their key remaps, and pings every second. Closing the socket
//! (pause, quit, crash) makes the helper release every keyboard at once.

#[cfg(target_os = "macos")]
pub mod install;

/// Wire format shared with the helper crate (single source of truth).
#[path = "../../../hidd/src/protocol.rs"]
#[allow(dead_code)]
mod protocol;

use serde::Serialize;

pub const DRIVER_DAEMON: &str = "/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice/Applications/Karabiner-VirtualHIDDevice-Daemon.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Daemon";

/// Everything the settings panel shows.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperStatus {
    /// This build ships `linkly-hidd`.
    pub bundled: bool,
    pub driver_installed: bool,
    pub driver_activated: bool,
    /// LaunchDaemon installed for this app's helper.
    pub helper_installed: bool,
    /// Socket to the helper is up.
    pub connected: bool,
    /// Helper has Input Monitoring.
    pub access_granted: bool,
    pub keyboard_ready: bool,
    /// Device keys (`vid-pid`) the helper has seized / could not seize.
    pub grabbed: Vec<String>,
    pub denied: Vec<String>,
    /// External keyboards connected now (merging needs two or more).
    pub keyboard_count: usize,
}

#[cfg(target_os = "macos")]
pub use imp::*;

#[cfg(not(target_os = "macos"))]
mod stub {
    use super::HelperStatus;
    pub fn set_enabled(_enabled: bool) {}
    pub fn status() -> HelperStatus {
        HelperStatus::default()
    }
}
#[cfg(not(target_os = "macos"))]
pub use stub::*;

#[cfg(target_os = "macos")]
mod imp {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{LazyLock, Once};
    use std::thread;
    use std::time::Duration;

    use parking_lot::Mutex;

    use super::protocol::{ClientMessage, Config, DeviceId, ServerMessage, Status, SOCKET_PATH};
    use super::{install, HelperStatus};

    static START: Once = Once::new();
    static ENABLED: AtomicBool = AtomicBool::new(false);
    static CONNECTED: AtomicBool = AtomicBool::new(false);
    static LAST: LazyLock<Mutex<Option<Status>>> = LazyLock::new(|| Mutex::new(None));

    /// On while Linkly is not paused; without an installed helper the client just retries.
    pub fn set_enabled(enabled: bool) {
        ENABLED.store(enabled, Ordering::SeqCst);
        if enabled {
            START.call_once(|| {
                let _ = thread::Builder::new().name("link-hidd-client".into()).spawn(run);
            });
        }
    }

    pub fn status() -> HelperStatus {
        let connected = CONNECTED.load(Ordering::Relaxed);
        let last = if connected { LAST.lock().clone() } else { None };
        let keys = |ids: &[DeviceId]| ids.iter().map(DeviceId::key).collect::<Vec<_>>();
        HelperStatus {
            bundled: install::helper_path().is_some(),
            driver_installed: install::driver_installed(),
            driver_activated: last.as_ref().map_or_else(install::driver_activated, |s| s.driver_activated),
            helper_installed: install::helper_installed(),
            connected,
            // Seizing works only with access, whatever IOHIDCheckAccess reports for a daemon.
            access_granted: last.as_ref().is_some_and(|s| s.access_granted || !s.grabbed.is_empty()),
            keyboard_ready: last.as_ref().is_some_and(|s| s.keyboard_ready),
            grabbed: last.as_ref().map(|s| keys(&s.grabbed)).unwrap_or_default(),
            denied: last.as_ref().map(|s| keys(&s.denied)).unwrap_or_default(),
            keyboard_count: crate::platform::keyboards::external_keyboard_count(),
        }
    }

    fn config() -> Config {
        let (keyboards, remap) = crate::platform::keyboards::helper_targets();
        // One keyboard: nothing to merge, so leave it with macOS.
        let merge = crate::platform::keyboards::external_keyboard_count() >= 2;
        Config {
            enabled: true,
            grab: keyboards
                .iter()
                .filter(|_| merge)
                .map(|k| DeviceId {
                    vid: k.vendor_id,
                    pid: k.product_id,
                })
                .collect(),
            remap,
            observe: true,
            fn_keys_standard: fn_keys_standard(),
        }
    }

    /// "Use F1, F2, etc. keys as standard function keys" (System Settings → Keyboard).
    fn fn_keys_standard() -> bool {
        use core_foundation::base::TCFType;
        use core_foundation::number::CFNumber;
        use core_foundation::string::CFString;
        use core_foundation::string::CFStringRef;
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            static kCFPreferencesAnyApplication: CFStringRef;
            fn CFPreferencesAppSynchronize(app: CFStringRef) -> u8;
            fn CFPreferencesCopyAppValue(
                key: CFStringRef,
                app: CFStringRef,
            ) -> core_foundation::base::CFTypeRef;
        }
        let key = CFString::new("com.apple.keyboard.fnState");
        unsafe {
            CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
            let value = CFPreferencesCopyAppValue(
                key.as_concrete_TypeRef(),
                kCFPreferencesAnyApplication,
            );
            if value.is_null() {
                return false;
            }
            core_foundation::base::CFType::wrap_under_create_rule(value)
                .downcast::<CFNumber>()
                .and_then(|n| n.to_i64())
                .is_some_and(|n| n != 0)
        }
    }

    fn send(stream: &mut UnixStream, message: &ClientMessage) -> bool {
        let Ok(mut line) = serde_json::to_string(message) else {
            return false;
        };
        line.push('\n');
        stream.write_all(line.as_bytes()).is_ok()
    }

    fn run() {
        loop {
            if !ENABLED.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(300));
                continue;
            }
            match UnixStream::connect(SOCKET_PATH) {
                Ok(stream) => serve(stream),
                Err(_) => thread::sleep(Duration::from_secs(2)),
            }
        }
    }

    /// One connection: push config on change, ping, read status / key edges.
    fn serve(mut stream: UnixStream) {
        let Ok(reader) = stream.try_clone() else {
            return;
        };
        CONNECTED.store(true, Ordering::Relaxed);
        log::info!("hid helper connected");
        let reader_thread = thread::Builder::new()
            .name("link-hidd-read".into())
            .spawn(move || read(reader));

        let mut sent: Option<Config> = None;
        let mut restart_asked = false;
        loop {
            if !ENABLED.load(Ordering::SeqCst) {
                break;
            }
            let next = config();
            let ok = if sent.as_ref() != Some(&next) {
                let ok = send(&mut stream, &ClientMessage::Config(next.clone()));
                sent = Some(next);
                ok
            } else {
                send(&mut stream, &ClientMessage::Ping)
            };
            if !ok || reader_thread.as_ref().is_ok_and(|t| t.is_finished()) {
                break;
            }
            let stale = LAST
                .lock()
                .as_ref()
                .is_some_and(|s| !s.version.is_empty() && s.version != env!("CARGO_PKG_VERSION"));
            if stale && !restart_asked {
                log::info!("hid helper is from another Linkly version — restarting it");
                restart_asked = send(&mut stream, &ClientMessage::Restart);
            }
            thread::sleep(Duration::from_secs(1));
        }
        let _ = stream.shutdown(std::net::Shutdown::Both);
        CONNECTED.store(false, Ordering::Relaxed);
        *LAST.lock() = None;
        log::info!("hid helper disconnected");
    }

    fn read(stream: UnixStream) {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else {
                return;
            };
            match serde_json::from_str::<ServerMessage>(&line) {
                Ok(ServerMessage::Status(status)) => *LAST.lock() = Some(status),
                Ok(ServerMessage::Key {
                    device,
                    page,
                    usage,
                    down,
                }) => crate::platform::keyboards::on_helper_key(&device.key(), page, usage, down),
                Err(err) => log::debug!("hid helper: bad message: {err}"),
            }
        }
    }
}
