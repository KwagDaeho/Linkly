//! Held keys across all grabbed keyboards → the virtual keyboard's reports.
//!
//! Pure logic (no IOKit): every grabbed keyboard feeds key edges here; the union of held
//! usages becomes one keyboard / consumer / top-case report, so a modifier held on one
//! keyboard applies to keys typed on another.

use std::collections::{BTreeSet, HashMap, HashSet};

pub const KEYBOARD_PAGE: u32 = 0x07;
pub const CONSUMER_PAGE: u32 = 0x0C;
/// Apple vendor top case page; usage 0x03 is fn / globe.
pub const TOP_CASE_PAGE: u32 = 0xFF;
/// Apple vendor keyboard page (Mission Control, Launchpad …).
pub const APPLE_KEYBOARD_PAGE: u32 = 0xFF01;
const FN_KEY: Usage = (TOP_CASE_PAGE, 0x03);
/// USB vendor id macOS applies the fn / media F-row to.
pub const APPLE_VENDOR_ID: u16 = 0x05AC;

/// (usage page, usage).
pub type Usage = (u32, u32);

/// One keyboard's per-key remap (`hidutil` `UserKeyMapping` encoding: page << 32 | usage).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remap(HashMap<Usage, Usage>);

impl Remap {
    pub fn from_pairs(pairs: &[(u64, u64)]) -> Self {
        let split = |v: u64| ((v >> 32) as u32, (v & 0xFFFF_FFFF) as u32);
        Remap(pairs.iter().map(|(s, d)| (split(*s), split(*d))).collect())
    }

    /// Usage the key produces; `None` when the remap disables it (target usage 0).
    pub fn apply(&self, usage: Usage) -> Option<Usage> {
        let out = self.0.get(&usage).copied().unwrap_or(usage);
        (out.1 != 0).then_some(out)
    }
}

/// The three reports the virtual keyboard sends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reports {
    /// Bit n = usage 0xE0 + n.
    pub modifiers: u8,
    pub keys: Vec<u16>,
    pub consumer: Vec<u16>,
    pub top_case: Vec<u16>,
    pub apple_keyboard: Vec<u16>,
}

/// Whether a raw HID value is a real key edge worth forwarding.
pub fn is_key(page: u32, usage: u32, value: i64) -> bool {
    if value != 0 && value != 1 {
        return false;
    }
    match page {
        // 0x01–0x03 are rollover / error codes; 0xFFFFFFFF is an array field, not a key.
        KEYBOARD_PAGE => (0x04..=0xE7).contains(&usage),
        CONSUMER_PAGE => usage > 0 && usage <= 0xFFFF,
        TOP_CASE_PAGE => usage == 0x03,
        _ => false,
    }
}

/// What macOS makes of an Apple keyboard's F-row (F1–F12) in media mode: the
/// keyboard sends F-keys and the Apple keyboard driver turns them into these. Replayed
/// through the (non-Apple) virtual keyboard, macOS would not, so the helper does.
pub fn fn_media(usage: Usage) -> Option<Usage> {
    if usage.0 != KEYBOARD_PAGE {
        return None;
    }
    Some(match usage.1 {
        0x3A => (CONSUMER_PAGE, 0x70),       // F1 display brightness −
        0x3B => (CONSUMER_PAGE, 0x6F),       // F2 display brightness +
        0x3C => (APPLE_KEYBOARD_PAGE, 0x10), // F3 Mission Control
        0x3D => (APPLE_KEYBOARD_PAGE, 0x04), // F4 Launchpad
        0x3E => (TOP_CASE_PAGE, 0x09),       // F5 keyboard light −
        0x3F => (TOP_CASE_PAGE, 0x08),       // F6 keyboard light +
        0x40 => (CONSUMER_PAGE, 0xB4),       // F7 rewind / previous
        0x41 => (CONSUMER_PAGE, 0xCD),       // F8 play / pause
        0x42 => (CONSUMER_PAGE, 0xB3),       // F9 fast forward / next
        0x43 => (CONSUMER_PAGE, 0xE2),       // F10 mute
        0x44 => (CONSUMER_PAGE, 0xEA),       // F11 volume −
        0x45 => (CONSUMER_PAGE, 0xE9),       // F12 volume +
        _ => return None,
    })
}

/// Fn state and the F-row translation chosen at each key's press.
#[derive(Default)]
pub struct FnKeys {
    /// Devices holding fn.
    fn_held: HashSet<u64>,
    /// (device, physical usage) → usage sent at press (released as the same usage).
    pressed: HashMap<(u64, Usage), Usage>,
}

impl FnKeys {
    /// `physical` is the key as pressed, `mapped` after the device's remap. Apple
    /// keyboards' F-row becomes media keys unless fn is held, or the reverse when
    /// "use F1, F2 … as standard function keys" (`standard`) is on. A remapped key is
    /// left as remapped.
    pub fn translate(
        &mut self,
        device: u64,
        physical: Usage,
        mapped: Usage,
        down: bool,
        apple: bool,
        standard: bool,
    ) -> Usage {
        if physical == FN_KEY {
            if down {
                self.fn_held.insert(device);
            } else {
                self.fn_held.remove(&device);
            }
        }
        if !down {
            return self.pressed.remove(&(device, physical)).unwrap_or(mapped);
        }
        let fn_down = !self.fn_held.is_empty();
        let out = match fn_media(mapped) {
            Some(media) if apple && mapped == physical && fn_down == standard => media,
            _ => mapped,
        };
        if out != mapped {
            self.pressed.insert((device, physical), out);
        }
        out
    }

    pub fn forget(&mut self, device: u64) {
        self.fn_held.remove(&device);
        self.pressed.retain(|(d, _), _| *d != device);
    }
}

#[derive(Default)]
pub struct KeyState {
    /// device id → usages it currently holds (after remap).
    held: HashMap<u64, BTreeSet<Usage>>,
    last: Reports,
}

impl KeyState {
    /// Record an edge; returns the new reports when they changed.
    pub fn edge(&mut self, device: u64, usage: Usage, down: bool) -> Option<Reports> {
        let set = self.held.entry(device).or_default();
        if down {
            set.insert(usage);
        } else {
            set.remove(&usage);
        }
        self.publish()
    }

    /// A keyboard was released or unplugged: drop whatever it held.
    pub fn forget(&mut self, device: u64) -> Option<Reports> {
        self.held.remove(&device)?;
        self.publish()
    }

    pub fn clear(&mut self) -> Option<Reports> {
        self.held.clear();
        self.publish()
    }

    fn publish(&mut self) -> Option<Reports> {
        let next = self.reports();
        (next != self.last).then(|| {
            self.last = next.clone();
            next
        })
    }

    fn reports(&self) -> Reports {
        let all: BTreeSet<Usage> = self.held.values().flatten().copied().collect();
        let mut out = Reports::default();
        for (page, usage) in all {
            let code = usage as u16;
            match page {
                KEYBOARD_PAGE if (0xE0..=0xE7).contains(&usage) => {
                    out.modifiers |= 1 << (usage - 0xE0);
                }
                KEYBOARD_PAGE => out.keys.push(code),
                CONSUMER_PAGE => out.consumer.push(code),
                TOP_CASE_PAGE => out.top_case.push(code),
                APPLE_KEYBOARD_PAGE => out.apple_keyboard.push(code),
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT_L: Usage = (KEYBOARD_PAGE, 0xE1);
    const KEY_7: Usage = (KEYBOARD_PAGE, 0x24);

    #[test]
    fn shift_on_one_keyboard_applies_to_another() {
        let mut state = KeyState::default();
        state.edge(1, SHIFT_L, true);
        let reports = state.edge(2, KEY_7, true).unwrap();
        assert_eq!(reports.modifiers, 0b10);
        assert_eq!(reports.keys, vec![0x24]);
    }

    #[test]
    fn same_key_on_two_keyboards_stays_held_until_both_release() {
        let mut state = KeyState::default();
        state.edge(1, KEY_7, true);
        assert!(state.edge(2, KEY_7, true).is_none());
        assert!(state.edge(1, KEY_7, false).is_none());
        assert_eq!(state.edge(2, KEY_7, false).unwrap(), Reports::default());
    }

    #[test]
    fn forgetting_a_keyboard_releases_its_keys() {
        let mut state = KeyState::default();
        state.edge(1, SHIFT_L, true);
        assert_eq!(state.forget(1).unwrap(), Reports::default());
        assert!(state.forget(1).is_none());
    }

    #[test]
    fn routes_consumer_and_fn() {
        let mut state = KeyState::default();
        state.edge(1, (CONSUMER_PAGE, 0xE9), true);
        let reports = state.edge(1, (TOP_CASE_PAGE, 0x03), true).unwrap();
        assert_eq!(reports.consumer, vec![0xE9]);
        assert_eq!(reports.top_case, vec![0x03]);
    }

    #[test]
    fn remap_rewrites_and_disables() {
        let remap = Remap::from_pairs(&[
            (0x7_0000_0042, 0x7_0000_0000),
            (0x7_0000_0013, 0x7_0000_006F),
        ]);
        assert_eq!(remap.apply((KEYBOARD_PAGE, 0x42)), None);
        assert_eq!(remap.apply((KEYBOARD_PAGE, 0x13)), Some((KEYBOARD_PAGE, 0x6F)));
        assert_eq!(remap.apply(KEY_7), Some(KEY_7));
    }

    const F1: Usage = (KEYBOARD_PAGE, 0x3A);

    #[test]
    fn apple_f_row_is_media_unless_fn() {
        let mut fk = FnKeys::default();
        assert_eq!(fk.translate(1, F1, F1, true, true, false), (CONSUMER_PAGE, 0x70));
        assert_eq!(fk.translate(1, F1, F1, false, true, false), (CONSUMER_PAGE, 0x70));
        fk.translate(1, FN_KEY, FN_KEY, true, true, false);
        assert_eq!(fk.translate(1, F1, F1, true, true, false), F1);
        assert_eq!(fk.translate(1, F1, F1, false, true, false), F1);
    }

    #[test]
    fn standard_function_keys_setting_flips_it() {
        let mut fk = FnKeys::default();
        assert_eq!(fk.translate(1, F1, F1, true, true, true), F1);
        fk.translate(1, FN_KEY, FN_KEY, true, true, true);
        assert_eq!(fk.translate(1, F1, F1, true, true, true), (CONSUMER_PAGE, 0x70));
    }

    #[test]
    fn release_matches_press_when_fn_changes_mid_press() {
        let mut fk = FnKeys::default();
        let media = fk.translate(1, F1, F1, true, true, false);
        fk.translate(1, FN_KEY, FN_KEY, true, true, false);
        assert_eq!(fk.translate(1, F1, F1, false, true, false), media);
    }

    #[test]
    fn other_keyboards_and_remapped_keys_untouched() {
        let mut fk = FnKeys::default();
        assert_eq!(fk.translate(1, F1, F1, true, false, false), F1);
        assert_eq!(fk.translate(1, F1, KEY_7, true, true, false), KEY_7);
    }

    #[test]
    fn routes_apple_keyboard_page() {
        let mut state = KeyState::default();
        let reports = state.edge(1, (APPLE_KEYBOARD_PAGE, 0x10), true).unwrap();
        assert_eq!(reports.apple_keyboard, vec![0x10]);
    }

    #[test]
    fn filters_non_keys() {
        assert!(!is_key(KEYBOARD_PAGE, 0xFFFF_FFFF, 22));
        assert!(!is_key(KEYBOARD_PAGE, 0x01, 1));
        assert!(!is_key(KEYBOARD_PAGE, 0x24, 2));
        assert!(is_key(KEYBOARD_PAGE, 0x24, 1));
        assert!(is_key(TOP_CASE_PAGE, 0x03, 0));
        assert!(!is_key(0x01, 0x30, 1));
    }
}
