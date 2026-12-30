//! Client for `linkly-hidd`, the root helper that merges keyboards into one virtual
//! keyboard so modifiers combine across keyboards even under Secure Input.
//!
//! While the feature is on, a background thread keeps a socket to the helper, sends the
//! keyboards to grab plus their key remaps, and pings every second. Closing the socket
//! (pause, quit, crash) makes the helper release every keyboard at once.
//!
//! Mice turned on the desk (per-device rotation) are seized too and replayed through the
//! helper's virtual mouse with their motion rotated; their raw reports come back here so
//! the HID worker keeps reading buttons it can no longer read itself.

#[cfg(target_os = "macos")]
pub mod install;

/// Wire format shared with the helper crate (single source of truth).
#[path = "../../../hidd/src/protocol.rs"]
#[allow(dead_code)]
mod protocol;

fn grab(t: &crate::domain::profile::PointerTransform) -> protocol::PointerGrab {
    let hundredths = |s: f64| (s.clamp(1.0, 5.0) * 100.0).round() as u16;
    protocol::PointerGrab {
        device: protocol::DeviceId { vid: t.vid, pid: t.pid },
        rotation: t.rotation,
        flip_x: t.flip_x,
        flip_y: t.flip_y,
        scale_x: hundredths(t.scale_x),
        scale_y: hundredths(t.scale_y),
        scroll_x: hundredths(t.scroll_x),
        scroll_y: hundredths(t.scroll_y),
        invert_scroll_x: t.invert_scroll_x,
        invert_scroll_y: t.invert_scroll_y,
    }
}

/// Device motion → screen motion for a turned / mirrored / scaled device (the helper's math).
pub fn transform(t: &crate::domain::profile::PointerTransform, dx: i64, dy: i64) -> (f64, f64) {
    let grab = grab(t);
    let (x, y) = grab.apply(dx, dy);
    let (sx, sy) = grab.scales();
    (x as f64 * sx, y as f64 * sy)
}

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
    /// Virtual mouse up (rotation works).
    pub pointing_ready: bool,
    /// Rotated mice the helper has seized.
    pub pointers_grabbed: Vec<String>,
    /// Mice whose rotation / flips / multipliers the helper has not applied yet.
    pub pointers_pending: Vec<String>,
    /// External keyboards connected now (merging needs two or more).
    pub keyboard_count: usize,
}

#[cfg(target_os = "macos")]
pub use imp::*;

#[cfg(not(target_os = "macos"))]
mod stub {
    use super::HelperStatus;
    pub fn set_enabled(_enabled: bool) {}
    pub fn set_transforms(_transforms: Vec<crate::domain::profile::PointerTransform>) {}
    pub fn pointer_seized(_vid: u16, _pid: u16) -> bool {
        false
    }
    pub fn recv_report(_vid: u16, _pid: u16, _buf: &mut [u8], _timeout: std::time::Duration) -> usize {
        0
    }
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
    use std::collections::VecDeque;
    use std::sync::{LazyLock, Once};
    use std::thread;
    use std::time::{Duration, Instant};

    use parking_lot::Mutex;

    use super::protocol::{
        ClientMessage, Config, DeviceId, PointerGrab, ServerMessage, Status, SOCKET_PATH,
    };
    use super::{install, HelperStatus};
    use crate::domain::device_links::canonical;

    static START: Once = Once::new();
    static ENABLED: AtomicBool = AtomicBool::new(false);
    static CONNECTED: AtomicBool = AtomicBool::new(false);
    static LAST: LazyLock<Mutex<Option<Status>>> = LazyLock::new(|| Mutex::new(None));
    /// Mice to rotate / mirror, from the profile.
    static ROTATIONS: LazyLock<Mutex<Vec<PointerGrab>>> = LazyLock::new(|| Mutex::new(Vec::new()));
    /// Raw reports of seized mice, oldest first (bounded: the worker may be busy).
    static REPORTS: LazyLock<(Mutex<VecDeque<(DeviceId, Vec<u8>)>>, parking_lot::Condvar)> =
        LazyLock::new(|| (Mutex::new(VecDeque::new()), parking_lot::Condvar::new()));
    static LAST_POINTER: Mutex<Option<DeviceId>> = Mutex::new(None);
    const REPORT_BACKLOG: usize = 256;
    /// Wakes the connection loop so a changed config goes out at once.
    static WAKE: LazyLock<(Mutex<bool>, parking_lot::Condvar)> =
        LazyLock::new(|| (Mutex::new(false), parking_lot::Condvar::new()));

    fn wake() {
        let (flag, cv) = &*WAKE;
        *flag.lock() = true;
        cv.notify_all();
    }

    /// Sleep up to `timeout`, or until `wake`.
    fn nap(timeout: Duration) {
        let (flag, cv) = &*WAKE;
        let mut woken = flag.lock();
        if !*woken {
            cv.wait_for(&mut woken, timeout);
        }
        *woken = false;
    }

    /// Mice to seize and replay turned / mirrored.
    pub fn set_transforms(transforms: Vec<crate::domain::profile::PointerTransform>) {
        let next: Vec<PointerGrab> = transforms.iter().map(super::grab).collect();
        let mut current = ROTATIONS.lock();
        if *current != next {
            *current = next;
            drop(current);
            wake();
        }
    }

    /// The helper holds this mouse: read its reports with `recv_report`, not IOKit.
    pub fn pointer_seized(vid: u16, pid: u16) -> bool {
        CONNECTED.load(Ordering::Relaxed)
            && LAST
                .lock()
                .as_ref()
                .is_some_and(|s| s.pointers_grabbed.contains(&DeviceId { vid, pid }))
    }

    /// Next forwarded report of this mouse into `buf` (length), or 0 after `timeout`.
    pub fn recv_report(vid: u16, pid: u16, buf: &mut [u8], timeout: Duration) -> usize {
        let id = DeviceId { vid, pid };
        let deadline = Instant::now() + timeout;
        let (queue, ready) = &*REPORTS;
        let mut queue = queue.lock();
        loop {
            while let Some((device, data)) = queue.pop_front() {
                if device == id {
                    let n = data.len().min(buf.len());
                    buf[..n].copy_from_slice(&data[..n]);
                    return n;
                }
            }
            if ready.wait_until(&mut queue, deadline).timed_out() {
                return 0;
            }
        }
    }

    /// The seized mouse behind an event of the helper's virtual mouse: the only one, or
    /// the one that reported last.
    pub fn active_pointer() -> Option<String> {
        let grabbed = LAST.lock().as_ref().map(|s| s.pointers_grabbed.clone())?;
        match grabbed.as_slice() {
            [only] => Some(only.key()),
            _ => LAST_POINTER.lock().filter(|id| grabbed.contains(id)).map(|id| id.key()),
        }
    }

    fn push_report(device: DeviceId, data: Vec<u8>) {
        *LAST_POINTER.lock() = Some(device);
        let (queue, ready) = &*REPORTS;
        let mut queue = queue.lock();
        if queue.len() >= REPORT_BACKLOG {
            queue.pop_front();
        }
        queue.push_back((device, data));
        ready.notify_one();
    }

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
            access_granted: last.as_ref().is_some_and(|s| {
                s.access_granted || !s.grabbed.is_empty() || !s.pointers_grabbed.is_empty()
            }),
            keyboard_ready: last.as_ref().is_some_and(|s| s.keyboard_ready),
            grabbed: last.as_ref().map(|s| keys(&s.grabbed)).unwrap_or_default(),
            denied: last.as_ref().map(|s| keys(&s.denied)).unwrap_or_default(),
            pointing_ready: last.as_ref().is_some_and(|s| s.pointing_ready),
            pointers_grabbed: last.as_ref().map(|s| keys(&s.pointers_grabbed)).unwrap_or_default(),
            pointers_pending: last.as_ref().map(pending_pointers).unwrap_or_default(),
            keyboard_count: crate::platform::keyboards::external_keyboard_count(),
        }
    }

    /// Wanted transforms the helper does not report as in effect (or stale ones it still applies).
    fn pending_pointers(status: &Status) -> Vec<String> {
        let wanted = ROTATIONS.lock().clone();
        let mut keys: Vec<String> = wanted
            .iter()
            .filter(|w| {
                // Another connection of the same device counts: only one is in use.
                !status.pointers.iter().any(|applied| {
                    let same = PointerGrab { device: w.device, ..*applied };
                    same == **w && canonical(&applied.device.key()) == canonical(&w.device.key())
                })
            })
            .map(|w| canonical(&w.device.key()))
            .collect();
        for applied in &status.pointers {
            if !wanted.iter().any(|w| w.device == applied.device) {
                keys.push(canonical(&applied.device.key()));
            }
        }
        keys.sort();
        keys.dedup();
        keys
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
            pointers: ROTATIONS.lock().clone(),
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
            let stale = LAST.lock().as_ref().is_some_and(|s| {
                !s.version.is_empty()
                    && (s.version != env!("CARGO_PKG_VERSION") || binary_newer_than(s.started_at))
            });
            if stale && !restart_asked {
                log::info!("hid helper is older than this Linkly — restarting it");
                restart_asked = send(&mut stream, &ClientMessage::Restart);
            }
            nap(Duration::from_secs(1));
        }
        let _ = stream.shutdown(std::net::Shutdown::Both);
        CONNECTED.store(false, Ordering::Relaxed);
        *LAST.lock() = None;
        log::info!("hid helper disconnected");
    }

    /// The bundled helper binary changed after the running helper started (same version,
    /// new build): it needs a restart to run the new code.
    fn binary_newer_than(started_at: u64) -> bool {
        install::helper_path()
            .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|modified| modified.as_secs() > started_at)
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
                Ok(ServerMessage::Report { device, data }) => push_report(device, data),
                Err(err) => log::debug!("hid helper: bad message: {err}"),
            }
        }
    }
}
