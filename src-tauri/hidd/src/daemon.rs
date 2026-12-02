//! Keeps the driver's own daemon (Karabiner-VirtualHIDDevice-Daemon) running.
//! If another app (e.g. Karabiner-Elements) already runs it, leave that one alone.

use std::process::{Child, Command};
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;

pub const DAEMON_PATH: &str = "/Library/Application Support/org.pqrs/Karabiner-DriverKit-VirtualHIDDevice/Applications/Karabiner-VirtualHIDDevice-Daemon.app/Contents/MacOS/Karabiner-VirtualHIDDevice-Daemon";
const DAEMON_NAME: &str = "Karabiner-VirtualHIDDevice-Daemon";

static CHILD: LazyLock<Mutex<Option<Child>>> = LazyLock::new(|| Mutex::new(None));

fn running_elsewhere() -> bool {
    Command::new("/usr/bin/pgrep")
        .args(["-x", DAEMON_NAME])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

pub fn supervise() {
    let _ = thread::Builder::new().name("hidd-vhid-daemon".into()).spawn(|| loop {
        let exited = {
            let mut child = CHILD.lock();
            match child.as_mut() {
                Some(c) => !matches!(c.try_wait(), Ok(None)),
                None => true,
            }
        };
        if exited && !running_elsewhere() {
            if !std::path::Path::new(DAEMON_PATH).exists() {
                log::warn!("driver daemon missing — is the driver installed?");
            } else {
                match Command::new(DAEMON_PATH).spawn() {
                    Ok(c) => {
                        log::info!("driver daemon started (pid {})", c.id());
                        *CHILD.lock() = Some(c);
                    }
                    Err(err) => log::warn!("driver daemon spawn failed: {err}"),
                }
            }
        }
        thread::sleep(Duration::from_secs(2));
    });
}

pub fn stop() {
    if let Some(mut child) = CHILD.lock().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}
