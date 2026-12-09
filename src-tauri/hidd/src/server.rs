//! Unix socket for Linkly. Only processes signed with Linkly's certificate may connect;
//! one client at a time. Losing the client (disconnect or silence) releases keyboards.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::grabber;
use crate::protocol::{ClientMessage, ServerMessage, SOCKET_PATH};

/// Code requirement a client must satisfy ("Linkly Code Signing" leaf certificate).
pub const CLIENT_REQUIREMENT: &str =
    r#"certificate leaf = H"0f4a79fc5d34329c693a06e0a760df5a743fac1a""#;

/// Bumped per accepted client; a reader only clears state it still owns.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn spawn() -> std::io::Result<()> {
    let _ = std::fs::remove_file(SOCKET_PATH);
    let listener = UnixListener::bind(SOCKET_PATH)?;
    // Anyone may connect; the code-signature check decides who stays.
    std::fs::set_permissions(SOCKET_PATH, std::fs::Permissions::from_mode(0o666))?;
    thread::Builder::new().name("hidd-accept".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            accept(stream);
        }
    })?;
    Ok(())
}

fn peer_pid(stream: &UnixStream) -> Option<i32> {
    const SOL_LOCAL: libc::c_int = 0;
    const LOCAL_PEERPID: libc::c_int = 0x002;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERPID,
            &mut pid as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (rc == 0 && pid > 0).then_some(pid)
}

fn accept(stream: UnixStream) {
    let Some(pid) = peer_pid(&stream) else {
        log::warn!("client rejected: no peer pid");
        return;
    };
    if !crate::ffi::process_satisfies(pid, CLIENT_REQUIREMENT) {
        log::warn!("client rejected: pid {pid} is not signed by Linkly");
        return;
    }
    log::info!("client connected (pid {pid})");
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let (tx, rx) = mpsc::channel::<ServerMessage>();
    grabber::set_client(true);

    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let status_tx = tx.clone();
    grabber::set_reporter(Some(tx.clone()));
    // Writer: queued messages, plus a status line every quiet second (doubles as keep-alive).
    let _ = thread::Builder::new().name("hidd-write".into()).spawn(move || {
        loop {
            let message = match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Timeout) => ServerMessage::Status(grabber::status()),
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            };
            let Ok(mut line) = serde_json::to_string(&message) else {
                continue;
            };
            line.push('\n');
            if writer.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
    });

    let _ = thread::Builder::new().name("hidd-read".into()).spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            grabber::heard();
            match serde_json::from_str::<ClientMessage>(&line) {
                Ok(ClientMessage::Config(config)) => {
                    log::info!(
                        "config: enabled={} grab={} pointers={:?} observe={}",
                        config.enabled,
                        config.grab.len(),
                        config.pointers,
                        config.observe
                    );
                    grabber::set_observer(config.observe.then(|| status_tx.clone()));
                    grabber::set_config(config);
                }
                Ok(ClientMessage::Ping) => {}
                Ok(ClientMessage::Restart) => {
                    log::info!("restart requested");
                    grabber::STOP.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                Err(err) => log::warn!("bad client message: {err}"),
            }
        }
        if GENERATION.load(Ordering::SeqCst) == generation {
            log::info!("client disconnected");
            grabber::set_observer(None);
            grabber::set_reporter(None);
            grabber::set_client(false);
        }
    });
}
