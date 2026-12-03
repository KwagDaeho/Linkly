//! Seizes the chosen keyboards and replays their keys through the virtual keyboard.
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
    seized: bool,
    /// Seize already failed for this config (no retry storm every tick).
    denied: bool,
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
static RUN_LOOP: LazyLock<Mutex<usize>> = LazyLock::new(|| Mutex::new(0));
/// Milliseconds since start of the last client message (0 = none yet).
static LAST_HEARD: AtomicU64 = AtomicU64::new(0);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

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
    if desired.config.grab != config.grab {
        for device in DEVICES.lock().values_mut() {
            device.denied = false;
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
        let matchings = CFArray::from_CFTypes(&[usage_matching(0x01, 0x06), usage_matching(0x0C, 0x01)]);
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
    DEVICES.lock().insert(
        device as usize,
        Device {
            id,
            seized: false,
            denied: false,
        },
    );
    log::info!("keyboard attached {}", id.key());
}

extern "C" fn on_remove(_: *mut c_void, _: IOReturn, _: *mut c_void, device: IOHIDDeviceRef) {
    if let Some(dev) = DEVICES.lock().remove(&(device as usize)) {
        log::info!("keyboard removed {}", dev.id.key());
    }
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
    let (want, enabled) = {
        let desired = DESIRED.lock();
        let on = desired.config.enabled && desired.client_alive && client_fresh() && ready;
        let want: HashSet<DeviceId> = if on {
            desired.config.grab.iter().copied().collect()
        } else {
            HashSet::new()
        };
        (want, on)
    };
    let run_loop = *RUN_LOOP.lock() as *const c_void;
    let mut released = Vec::new();
    {
        let mut devices = DEVICES.lock();
        for (&ptr, dev) in devices.iter_mut() {
            let device = ptr as IOHIDDeviceRef;
            let should = want.contains(&dev.id);
            if should && !dev.seized && !dev.denied {
                if seize(device, run_loop) {
                    dev.seized = true;
                    log::info!("seized {}", dev.id.key());
                } else {
                    dev.denied = true;
                }
            } else if !should && dev.seized {
                release(device, run_loop);
                dev.seized = false;
                released.push(ptr as u64);
                log::info!("released {}", dev.id.key());
            }
        }
        let mut status = STATUS.lock();
        status.version = crate::VERSION.to_string();
        status.access_granted = ffi::access_granted();
        status.keyboard_ready = ready;
        unsafe {
            status.driver_activated = ffi::vhid_driver_activated();
            status.driver_connected = ffi::vhid_driver_connected();
            status.version_mismatched = ffi::vhid_version_mismatched();
        }
        status.grabbed = unique(devices.values().filter(|d| d.seized).map(|d| d.id));
        status.denied = unique(devices.values().filter(|d| d.denied).map(|d| d.id));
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

fn seize(device: IOHIDDeviceRef, run_loop: *const c_void) -> bool {
    unsafe {
        let rc = ffi::IOHIDDeviceOpen(device, ffi::OPTIONS_SEIZE);
        if rc != 0 {
            log::warn!("IOHIDDeviceOpen(seize) failed {rc:#x}");
            return false;
        }
        ffi::IOHIDDeviceRegisterInputValueCallback(device, Some(on_value), std::ptr::null_mut());
        ffi::IOHIDDeviceScheduleWithRunLoop(device, run_loop, kCFRunLoopDefaultMode as _);
    }
    true
}

fn release(device: IOHIDDeviceRef, run_loop: *const c_void) {
    unsafe {
        ffi::IOHIDDeviceRegisterInputValueCallback(device, None, std::ptr::null_mut());
        ffi::IOHIDDeviceUnscheduleFromRunLoop(device, run_loop, kCFRunLoopDefaultMode as _);
        ffi::IOHIDDeviceClose(device, ffi::OPTIONS_SEIZE);
    }
}

/// Release every keyboard now (shutdown path; call on the run loop thread or after it stopped).
pub fn release_all() {
    let run_loop = *RUN_LOOP.lock() as *const c_void;
    let mut devices = DEVICES.lock();
    for (&ptr, dev) in devices.iter_mut() {
        if dev.seized {
            release(ptr as IOHIDDeviceRef, run_loop);
            dev.seized = false;
        }
    }
    if let Some(reports) = KEYS.lock().clear() {
        ffi::post(&reports);
    }
}
