//! linkly-hidd — Linkly's HID helper (runs as root via launchd).
//!
//! Seizes the keyboards Linkly names and replays them through one virtual keyboard
//! (Karabiner-DriverKit-VirtualHIDDevice), so modifiers merge across keyboards even
//! where user-space taps see nothing (Secure Input, e.g. password fields).
//!
//! `linkly-hidd`                      serve (launchd)
//! `linkly-hidd client VID:PID… [VID:PID@DEG…] [--observe]`  test client: connect, grab
//! keyboards (and mice rotated DEG degrees), print messages

mod daemon;
mod ffi;
mod grabber;
mod keystate;
mod protocol;
mod server;

use std::sync::atomic::Ordering;
use std::sync::LazyLock;

/// Linkly version (from tauri.conf.json, set by build.rs).
pub const VERSION: &str = env!("LINKLY_VERSION");

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => serve(),
        Some("client") => client(&args[1..]),
        Some(other) => {
            eprintln!("unknown command {other:?}");
            std::process::exit(2);
        }
    }
}

extern "C" fn on_signal(_: libc::c_int) {
    grabber::STOP.store(true, Ordering::Relaxed);
}

fn serve() {
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("linkly-hidd must run as root");
        std::process::exit(1);
    }
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    LazyLock::force(&grabber::STARTED_AT);
    unsafe { ffi::IOHIDRequestAccess(1) };
    daemon::supervise();
    unsafe { ffi::vhid_start() };
    if let Err(err) = server::spawn() {
        log::error!("socket {}: {err}", protocol::SOCKET_PATH);
        std::process::exit(1);
    }
    log::info!("serving on {}", protocol::SOCKET_PATH);
    grabber::run();
    log::info!("stopping");
    grabber::release_all();
    let _ = std::fs::remove_file(protocol::SOCKET_PATH);
    daemon::stop();
    unsafe { ffi::vhid_stop() };
    log::info!("stopped");
    // Skip C++ static destructors: the pqrs dispatcher thread is still running and
    // tearing it down at exit aborts ("mutex lock failed"). Nothing left to flush.
    unsafe { libc::_exit(0) };
}

/// Minimal client for testing the helper without Linkly.
fn client(args: &[String]) {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let observe = args.iter().any(|a| a == "--observe");
    let parse = |a: &str| {
        let (v, p) = a.split_once(':')?;
        Some(protocol::DeviceId {
            vid: u16::from_str_radix(v.trim_start_matches("0x"), 16).ok()?,
            pid: u16::from_str_radix(p.trim_start_matches("0x"), 16).ok()?,
        })
    };
    let grab: Vec<protocol::DeviceId> = args
        .iter()
        .filter(|a| !a.contains('@'))
        .filter_map(|a| parse(a))
        .collect();
    let pointers: Vec<protocol::PointerGrab> = args
        .iter()
        .filter_map(|a| {
            let (id, deg) = a.split_once('@')?;
            Some(protocol::PointerGrab {
                device: parse(id)?,
                rotation: deg.parse().ok()?,
                ..Default::default()
            })
        })
        .collect();
    let mut stream = UnixStream::connect(protocol::SOCKET_PATH).unwrap_or_else(|err| {
        eprintln!("connect {}: {err}", protocol::SOCKET_PATH);
        std::process::exit(1);
    });
    let config = protocol::ClientMessage::Config(protocol::Config {
        enabled: true,
        grab,
        remap: Default::default(),
        observe,
        fn_keys_standard: false,
        pointers,
    });
    let line = serde_json::to_string(&config).unwrap() + "\n";
    stream.write_all(line.as_bytes()).unwrap();
    let mut pinger = stream.try_clone().unwrap();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if pinger.write_all(b"{\"type\":\"ping\"}\n").is_err() {
            return;
        }
    });
    for line in BufReader::new(stream).lines() {
        match line {
            Ok(line) => println!("{line}"),
            Err(_) => break,
        }
    }
    eprintln!("disconnected");
}
