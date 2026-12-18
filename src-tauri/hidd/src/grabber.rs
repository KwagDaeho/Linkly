//! Seizes the chosen keyboards and replays their keys through the virtual keyboard, and
//! the chosen mice through the virtual mouse (motion rotated for a turned device).
//!
//! Everything IOKit runs on one run loop thread. Other threads only change the desired
//! state; a 100 ms timer on that loop reconciles seized devices with it, so a stalled
//! client or a lost virtual keyboard releases every keyboard within a tick.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::LazyLock;
use std::time::Instant;

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::date::CFAbsoluteTimeGetCurrent;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::runloop::{kCFRunLoopDefaultMode, CFRunLoop, CFRunLoopTimer, CFRunLoopTimerRef};
use core_foundation::string::CFString;
use parking_lot::Mutex;

use crate::ffi::{self, IOHIDDeviceRef, IOHIDValueRef, IOReturn};
use crate::keystate::{self, KeyState, Remap};
use crate::protocol::{Config, DeviceId, ServerMessage, Status};

struct Device {
    id: DeviceId,
    /// Mouse / trackball (primary usage Generic Desktop · Mouse) rather than a keyboard.
    pointer: bool,
    seized: bool,
    /// Seize already failed for this config (no retry storm every tick).
    denied: bool,
    /// Buttons held on this mouse (bit n-1 = button n).
    buttons: u32,
    /// IOKit writes each input report here while the mouse is seized.
    report: Vec<u8>,
    /// Fractions left over by the extra multipliers (carried into the next motion).
    carry: (f64, f64),
    /// Same for the scroll multipliers (pan, wheel).
    scroll_carry: (f64, f64),
}

#[derive(Default)]
struct Desired {
    config: Config,
    /// Client is connected and recently heard from.
    client_alive: bool,
}

static DESIRED: LazyLock<Mutex<Desired>> = LazyLock::new(|| Mutex::new(Desired::default()));
static DEVICES: LazyLock<Mutex<HashMap<usize, Device>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static KEYS: LazyLock<Mutex<KeyState>> = LazyLock::new(|| Mutex::new(KeyState::default()));
static FN_KEYS: LazyLock<Mutex<keystate::FnKeys>> =
    LazyLock::new(|| Mutex::new(keystate::FnKeys::default()));
static REMAPS: LazyLock<Mutex<HashMap<DeviceId, Remap>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status::default()));
static OBSERVER: LazyLock<Mutex<Option<Sender<ServerMessage>>>> = LazyLock::new(|| Mutex::new(None));
/// Raw reports of seized mice go to the connected client (it can no longer read them).
static REPORTER: LazyLock<Mutex<Option<Sender<ServerMessage>>>> = LazyLock::new(|| Mutex::new(None));
static RUN_LOOP: LazyLock<Mutex<usize>> = LazyLock::new(|| Mutex::new(0));
/// Milliseconds since start of the last client message (0 = none yet).
static LAST_HEARD: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
pub static STARTED_AT: LazyLock<u64> = LazyLock::new(|| {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
});

pub fn set_config(config: Config) {
    let remaps = config
        .grab
        .iter()
        .map(|id| {
            let pairs = config.remap.get(&id.key()).cloned().unwrap_or_default();
            (*id, Remap::from_pairs(&pairs))
        })
        .collect();
    *REMAPS.lock() = remaps;
    let mut desired = DESIRED.lock();
    let keyboards_changed = desired.config.grab != config.grab;
    let pointers_changed = desired.config.pointers != config.pointers;
    if keyboards_changed || pointers_changed {
        for device in DEVICES.lock().values_mut() {
            if (device.pointer && pointers_changed) || (!device.pointer && keyboards_changed) {
                device.denied = false;
            }
        }
    }
    desired.config = config;
}

pub fn set_client(alive: bool) {
    DESIRED.lock().client_alive = alive;
    if alive {
        heard();
    }
}

pub fn heard() {
    LAST_HEARD.store(START.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
}

pub fn set_observer(tx: Option<Sender<ServerMessage>>) {
    *OBSERVER.lock() = tx;
}

pub fn set_reporter(tx: Option<Sender<ServerMessage>>) {
    *REPORTER.lock() = tx;
}

pub fn status() -> Status {
    STATUS.lock().clone()
}

/// Run the IOKit loop on the current thread (blocks).
pub fn run() {
    unsafe {
        let manager = ffi::IOHIDManagerCreate(std::ptr::null(), ffi::MANAGER_INDEPENDENT_DEVICES);
        if manager.is_null() {
            log::error!("IOHIDManagerCreate failed");
            return;
        }
        let matchings = CFArray::from_CFTypes(&[
            usage_matching(0x01, 0x06),
            usage_matching(0x0C, 0x01),
            usage_matching(0x01, 0x02),
        ]);
        ffi::IOHIDManagerSetDeviceMatchingMultiple(manager, matchings.as_concrete_TypeRef() as _);
        ffi::IOHIDManagerRegisterDeviceMatchingCallback(manager, on_match, std::ptr::null_mut());
        ffi::IOHIDManagerRegisterDeviceRemovalCallback(manager, on_remove, std::ptr::null_mut());
        let run_loop = CFRunLoop::get_current();
        *RUN_LOOP.lock() = run_loop.as_concrete_TypeRef() as usize;
        ffi::IOHIDManagerScheduleWithRunLoop(
            manager,
            run_loop.as_concrete_TypeRef() as _,
            kCFRunLoopDefaultMode as _,
        );
        let rc = ffi::IOHIDManagerOpen(manager, 0);
        if rc != 0 {
            log::warn!("IOHIDManagerOpen returned {rc:#x}");
        }
        let timer = CFRunLoopTimer::new(
            CFAbsoluteTimeGetCurrent() + 0.1,
            0.1,
            0,
            0,
            on_tick,
            std::ptr::null_mut(),
        );
        run_loop.add_timer(&timer, kCFRunLoopDefaultMode);
        let observer = ffi::CFRunLoopObserverCreate(
            std::ptr::null(),
            ffi::RUN_LOOP_BEFORE_WAITING,
            1,
            0,
            flush_pointer,
            std::ptr::null_mut(),
        );
        if !observer.is_null() {
            ffi::CFRunLoopAddObserver(
                run_loop.as_concrete_TypeRef() as _,
                observer,
                kCFRunLoopDefaultMode as _,
            );
        }
        CFRunLoop::run_current();
    }
}

fn usage_matching(page: i32, usage: i32) -> CFDictionary<CFType, CFType> {
    CFDictionary::from_CFType_pairs(&[
        (CFString::new("DeviceUsagePage").as_CFType(), CFNumber::from(page).as_CFType()),
        (CFString::new("DeviceUsage").as_CFType(), CFNumber::from(usage).as_CFType()),
    ])
}

fn device_int(device: IOHIDDeviceRef, key: &str) -> Option<i64> {
    let key = CFString::new(key);
    let value = unsafe { ffi::IOHIDDeviceGetProperty(device, key.as_concrete_TypeRef() as _) };
    if value.is_null() {
        return None;
    }
    unsafe { CFType::wrap_under_get_rule(value as _) }
        .downcast::<CFNumber>()?
        .to_i64()
}

/// Built-in keyboards stay with macOS (fn / brightness / Touch ID handling).
fn is_built_in(device: IOHIDDeviceRef) -> bool {
    let key = CFString::new("Built-In");
    let value = unsafe { ffi::IOHIDDeviceGetProperty(device, key.as_concrete_TypeRef() as _) };
    if value.is_null() {
        return false;
    }
    let value = unsafe { CFType::wrap_under_get_rule(value as _) };
    value
        .downcast::<core_foundation::boolean::CFBoolean>()
        .map(bool::from)
        .or_else(|| value.downcast::<CFNumber>().and_then(|n| n.to_i64()).map(|n| n != 0))
        .unwrap_or(false)
}

fn is_virtual(device: IOHIDDeviceRef) -> bool {
    let key = CFString::new("Product");
    let value = unsafe { ffi::IOHIDDeviceGetProperty(device, key.as_concrete_TypeRef() as _) };
    if value.is_null() {
        return false;
    }
    unsafe { CFType::wrap_under_get_rule(value as _) }
        .downcast::<CFString>()
        .map(|name| {
            let name = name.to_string().to_ascii_lowercase();
            name.contains("karabiner") || name.contains("virtualhid")
        })
        .unwrap_or(false)
}

extern "C" fn on_match(_: *mut c_void, _: IOReturn, _: *mut c_void, device: IOHIDDeviceRef) {
    if is_virtual(device) || is_built_in(device) {
        return;
    }
    let (Some(vid), Some(pid)) = (device_int(device, "VendorID"), device_int(device, "ProductID")) else {
        return;
    };
    let id = DeviceId {
        vid: vid as u16,
        pid: pid as u16,
    };
    let pointer = device_int(device, "PrimaryUsagePage") == Some(0x01)
        && device_int(device, "PrimaryUsage") == Some(0x02);
    let report_size = device_int(device, "MaxInputReportSize").unwrap_or(64).clamp(8, 1024) as usize;
    DEVICES.lock().insert(
        device as usize,
        Device {
            id,
            pointer,
            seized: false,
            denied: false,
            buttons: 0,
            report: vec![0; report_size],
            carry: (0.0, 0.0),
            scroll_carry: (0.0, 0.0),
        },
    );
    log::info!("{} attached {}", if pointer { "mouse" } else { "keyboard" }, id.key());
}

extern "C" fn on_remove(_: *mut c_void, _: IOReturn, _: *mut c_void, device: IOHIDDeviceRef) {
    let mut devices = DEVICES.lock();
    if let Some(dev) = devices.remove(&(device as usize)) {
        log::info!("device removed {}", dev.id.key());
        if dev.seized && dev.pointer && dev.buttons != 0 {
            post_pointer(held_buttons(&devices), 0, 0, 0);
        }
    }
    drop(devices);
    FN_KEYS.lock().forget(device as u64);
    if let Some(reports) = KEYS.lock().forget(device as u64) {
        ffi::post(&reports);
    }
}

extern "C" fn on_value(_: *mut c_void, _: IOReturn, sender: *mut c_void, value: IOHIDValueRef) {
    let (page, usage, amount) = unsafe {
        let element = ffi::IOHIDValueGetElement(value);
        if element.is_null() {
            return;
        }
        (
            ffi::IOHIDElementGetUsagePage(element),
            ffi::IOHIDElementGetUsage(element),
            ffi::IOHIDValueGetIntegerValue(value) as i64,
        )
    };
    if !keystate::is_key(page, usage, amount) {
        return;
    }
    let Some(id) = DEVICES.lock().get(&(sender as usize)).map(|d| d.id) else {
        return;
    };
    let down = amount == 1;
    if let Some(tx) = OBSERVER.lock().as_ref() {
        let _ = tx.send(ServerMessage::Key {
            device: id,
            page,
            usage,
            down,
        });
    }
    let mapped = REMAPS
        .lock()
        .get(&id)
        .map_or(Some((page, usage)), |remap| remap.apply((page, usage)));
    let Some(mapped) = mapped else {
        return;
    };
    let standard = DESIRED.lock().config.fn_keys_standard;
    let mapped = FN_KEYS.lock().translate(
        sender as u64,
        (page, usage),
        mapped,
        down,
        id.vid == keystate::APPLE_VENDOR_ID,
        standard,
    );
    if let Some(reports) = KEYS.lock().edge(sender as u64, mapped, down) {
        if !unsafe { ffi::vhid_keyboard_ready() } {
            log::warn!("key dropped: virtual keyboard not ready ({usage:#x} down={down})");
        }
        let started = std::time::Instant::now();
        ffi::post(&reports);
        let elapsed = started.elapsed();
        if elapsed >= std::time::Duration::from_millis(10) {
            log::warn!("slow post: {} ms", elapsed.as_millis());
        }
    }
}

/// One element of a seized mouse: replay it through the virtual mouse.
extern "C" fn on_pointer_value(_: *mut c_void, _: IOReturn, sender: *mut c_void, value: IOHIDValueRef) {
    let (page, usage, amount) = unsafe {
        let element = ffi::IOHIDValueGetElement(value);
        if element.is_null() {
            return;
        }
        (
            ffi::IOHIDElementGetUsagePage(element),
            ffi::IOHIDElementGetUsage(element),
            ffi::IOHIDValueGetIntegerValue(value) as i64,
        )
    };
    let (mut dx, mut dy, mut wheel, mut pan) = (0, 0, 0, 0);
    match (page, usage) {
        (0x01, 0x30) => dx = amount,
        (0x01, 0x31) => dy = amount,
        (0x01, 0x38) => wheel = amount,
        (0x0C, 0x238) => pan = amount,
        (0x09, 1..=32) => {}
        _ => return,
    }
    // DEVICES before DESIRED is never held together (set_config locks them the other way).
    let (id, buttons) = {
        let mut devices = DEVICES.lock();
        let Some(dev) = devices.get_mut(&(sender as usize)) else {
            return;
        };
        if page == 0x09 {
            let bit = 1u32 << (usage - 1);
            let before = dev.buttons;
            dev.buttons = if amount != 0 { dev.buttons | bit } else { dev.buttons & !bit };
            if dev.buttons == before {
                return;
            }
        }
        let id = dev.id;
        (id, held_buttons(&devices))
    };
    let grab = DESIRED
        .lock()
        .config
        .pointers
        .iter()
        .find(|p| p.device == id)
        .copied()
        .unwrap_or_default();
    if dx == 0 && dy == 0 && wheel == 0 && pan == 0 && page != 0x09 {
        return;
    }
    let (x, y) = grab.apply(dx, dy);
    let (x, y) = scale(sender as usize, grab.scales(), x, y, false);
    let (pan, wheel) = scale(sender as usize, grab.scroll_factors(), pan, wheel, true);
    // One report's X, Y, wheel arrive as separate values; macOS accelerates by the time
    // between events, so they go out together once the run loop has delivered them all.
    let mut pending = PENDING.lock();
    pending.x += x;
    pending.y += y;
    pending.wheel += wheel;
    pending.pan += pan;
    pending.buttons = buttons;
    pending.dirty = true;
}

/// Multiply screen motion (or pan / wheel when `scroll`), carrying fractions per device so
/// slow motion is not lost.
fn scale(device: usize, (sx, sy): (f64, f64), x: i64, y: i64, scroll: bool) -> (i64, i64) {
    if sx == 1.0 && sy == 1.0 {
        return (x, y);
    }
    let mut devices = DEVICES.lock();
    let Some(dev) = devices.get_mut(&device) else {
        return (x, y);
    };
    let carry = if scroll { &mut dev.scroll_carry } else { &mut dev.carry };
    let fx = x as f64 * sx + carry.0;
    let fy = y as f64 * sy + carry.1;
    let (ox, oy) = (fx.trunc(), fy.trunc());
    *carry = (fx - ox, fy - oy);
    (ox as i64, oy as i64)
}

#[derive(Default)]
struct Pending {
    x: i64,
    y: i64,
    wheel: i64,
    pan: i64,
    buttons: u32,
    dirty: bool,
}

static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(|| Mutex::new(Pending::default()));

/// Run loop about to sleep: post what this pass of mouse values added up to.
extern "C" fn flush_pointer(_: *mut c_void, _: usize, _: *mut c_void) {
    let pending = std::mem::take(&mut *PENDING.lock());
    if !pending.dirty {
        return;
    }
    post_pointer(pending.buttons, pending.x, pending.y, pending.wheel);
    if pending.pan != 0 {
        post_pan(pending.buttons, pending.pan);
    }
}

/// Buttons held across every seized mouse (they share one virtual mouse).
fn held_buttons(devices: &HashMap<usize, Device>) -> u32 {
    devices.values().filter(|d| d.seized && d.pointer).fold(0, |b, d| b | d.buttons)
}

/// Post motion / wheel, split into reports of at most ±127 per axis. Returns false
/// when the virtual mouse is not ready.
fn post_pointer(buttons: u32, mut x: i64, mut y: i64, mut wheel: i64) -> bool {
    if !unsafe { ffi::vhid_pointing_ready() } {
        return false;
    }
    loop {
        let (sx, sy, sw) = (x.clamp(-127, 127), y.clamp(-127, 127), wheel.clamp(-127, 127));
        unsafe { ffi::vhid_post_pointing(buttons, sx as i8, sy as i8, sw as i8, 0) };
        x -= sx;
        y -= sy;
        wheel -= sw;
        if x == 0 && y == 0 && wheel == 0 {
            return true;
        }
    }
}

fn post_pan(buttons: u32, mut pan: i64) {
    while pan != 0 {
        let step = pan.clamp(-127, 127);
        unsafe { ffi::vhid_post_pointing(buttons, 0, 0, 0, step as i8) };
        pan -= step;
    }
}

/// Raw input report of a seized mouse → the client (its button mapping reads these).
extern "C" fn on_report(
    _: *mut c_void,
    _: IOReturn,
    sender: *mut c_void,
    _: u32,
    _: u32,
    report: *mut u8,
    length: isize,
) {
    if report.is_null() || length <= 0 {
        return;
    }
    let Some(tx) = REPORTER.lock().clone() else {
        return;
    };
    let Some(id) = DEVICES.lock().get(&(sender as usize)).map(|d| d.id) else {
        return;
    };
    let data = unsafe { std::slice::from_raw_parts(report, length as usize) }.to_vec();
    let _ = tx.send(ServerMessage::Report { device: id, data });
}

/// Set from a signal handler; the next tick stops the loop so `run` returns.
pub static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_tick(_: CFRunLoopTimerRef, _: *mut c_void) {
    if STOP.load(Ordering::Relaxed) {
        CFRunLoop::get_current().stop();
        return;
    }
    reconcile();
}

fn client_fresh() -> bool {
    let last = LAST_HEARD.load(Ordering::Relaxed);
    last != 0
        && (START.elapsed().as_millis() as u64 + 1).saturating_sub(last)
            <= crate::protocol::CLIENT_TIMEOUT_MS
}

/// Seize what should be seized, release the rest.
fn reconcile() {
    let ready = unsafe { ffi::vhid_keyboard_ready() };
    let pointing_ready = unsafe { ffi::vhid_pointing_ready() };
    let desired_pointers = DESIRED.lock().config.pointers.clone();
    let (want, want_pointers, enabled) = {
        let desired = DESIRED.lock();
        let live = desired.config.enabled && desired.client_alive && client_fresh();
        let on = live && ready;
        let want: HashSet<DeviceId> = if on {
            desired.config.grab.iter().copied().collect()
        } else {
            HashSet::new()
        };
        let any_pointer = desired.config.pointers.iter().any(|p| p.active());
        unsafe { ffi::vhid_set_pointing(live && any_pointer) };
        let want_pointers: HashSet<DeviceId> = if live && pointing_ready {
            desired.config.pointers.iter().filter(|p| p.active()).map(|p| p.device).collect()
        } else {
            HashSet::new()
        };
        (want, want_pointers, on)
    };
    let run_loop = *RUN_LOOP.lock() as *const c_void;
    let mut released = Vec::new();
    {
        let mut devices = DEVICES.lock();
        for (&ptr, dev) in devices.iter_mut() {
            let device = ptr as IOHIDDeviceRef;
            let should = if dev.pointer {
                want_pointers.contains(&dev.id)
            } else {
                want.contains(&dev.id)
            };
            if should && !dev.seized && !dev.denied {
                if seize(device, dev, run_loop) {
                    dev.seized = true;
                    log::info!("seized {}", dev.id.key());
                } else {
                    dev.denied = true;
                }
            } else if !should && dev.seized {
                release(device, dev, run_loop);
                dev.seized = false;
                if !dev.pointer {
                    released.push(ptr as u64);
                }
                log::info!("released {}", dev.id.key());
            }
        }
        let mut status = STATUS.lock();
        let last_sent = status.clone();
        status.version = crate::VERSION.to_string();
        status.started_at = *STARTED_AT;
        status.access_granted = ffi::access_granted();
        status.keyboard_ready = ready;
        unsafe {
            status.driver_activated = ffi::vhid_driver_activated();
            status.driver_connected = ffi::vhid_driver_connected();
            status.version_mismatched = ffi::vhid_version_mismatched();
        }
        status.pointing_ready = pointing_ready;
        status.grabbed = unique(devices.values().filter(|d| d.seized && !d.pointer).map(|d| d.id));
        status.pointers_grabbed =
            unique(devices.values().filter(|d| d.seized && d.pointer).map(|d| d.id));
        status.denied = unique(devices.values().filter(|d| d.denied).map(|d| d.id));
        // DESIRED is read above: never lock it while holding DEVICES (set_config nests the other way).
        status.pointers = desired_pointers
            .iter()
            .filter(|p| status.pointers_grabbed.contains(&p.device))
            .copied()
            .collect();
        // Push changes now (the server's own status line comes once a quiet second).
        if *status != last_sent {
            if let Some(tx) = REPORTER.lock().as_ref() {
                let _ = tx.send(ServerMessage::Status(status.clone()));
            }
        }
        drop(status);
        if POINTER_BUTTONS_DROPPED.swap(false, Ordering::Relaxed) {
            post_pointer(held_buttons(&devices), 0, 0, 0);
        }
    }
    let mut keys = KEYS.lock();
    for &device in &released {
        FN_KEYS.lock().forget(device);
    }
    for device in released {
        if let Some(reports) = keys.forget(device) {
            ffi::post(&reports);
        }
    }
    if !enabled {
        if let Some(reports) = keys.clear() {
            ffi::post(&reports);
        }
    }
}

fn unique(ids: impl Iterator<Item = DeviceId>) -> Vec<DeviceId> {
    let mut out: Vec<DeviceId> = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Set by `release` when a mouse let go with buttons held (the next tick posts the rest).
static POINTER_BUTTONS_DROPPED: AtomicBool = AtomicBool::new(false);

fn seize(device: IOHIDDeviceRef, dev: &mut Device, run_loop: *const c_void) -> bool {
    unsafe {
        let rc = ffi::IOHIDDeviceOpen(device, ffi::OPTIONS_SEIZE);
        if rc != 0 {
            log::warn!("IOHIDDeviceOpen(seize) failed {rc:#x}");
            return false;
        }
        if dev.pointer {
            dev.buttons = 0;
            ffi::IOHIDDeviceRegisterInputValueCallback(device, Some(on_pointer_value), std::ptr::null_mut());
            ffi::IOHIDDeviceRegisterInputReportCallback(
                device,
                dev.report.as_mut_ptr(),
                dev.report.len() as isize,
                Some(on_report),
                std::ptr::null_mut(),
            );
        } else {
            ffi::IOHIDDeviceRegisterInputValueCallback(device, Some(on_value), std::ptr::null_mut());
        }
        ffi::IOHIDDeviceScheduleWithRunLoop(device, run_loop, kCFRunLoopDefaultMode as _);
    }
    true
}

fn release(device: IOHIDDeviceRef, dev: &mut Device, run_loop: *const c_void) {
    unsafe {
        ffi::IOHIDDeviceRegisterInputValueCallback(device, None, std::ptr::null_mut());
        if dev.pointer {
            ffi::IOHIDDeviceRegisterInputReportCallback(
                device,
                dev.report.as_mut_ptr(),
                dev.report.len() as isize,
                None,
                std::ptr::null_mut(),
            );
        }
        ffi::IOHIDDeviceUnscheduleFromRunLoop(device, run_loop, kCFRunLoopDefaultMode as _);
        ffi::IOHIDDeviceClose(device, ffi::OPTIONS_SEIZE);
    }
    if dev.pointer && dev.buttons != 0 {
        dev.buttons = 0;
        POINTER_BUTTONS_DROPPED.store(true, Ordering::Relaxed);
    }
}

/// Release every keyboard now (shutdown path; call on the run loop thread or after it stopped).
pub fn release_all() {
    let run_loop = *RUN_LOOP.lock() as *const c_void;
    let mut devices = DEVICES.lock();
    for (&ptr, dev) in devices.iter_mut() {
        if dev.seized {
            release(ptr as IOHIDDeviceRef, dev, run_loop);
            dev.seized = false;
        }
    }
    if let Some(reports) = KEYS.lock().clear() {
        ffi::post(&reports);
    }
    post_pointer(0, 0, 0, 0);
}
