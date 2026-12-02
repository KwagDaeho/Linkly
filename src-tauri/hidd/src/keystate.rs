//! Held keys across all grabbed keyboards → the virtual keyboard's reports.
//!
//! Pure logic (no IOKit): every grabbed keyboard feeds key edges here; the union of held
//! usages becomes one keyboard / consumer / top-case report, so a modifier held on one
//! keyboard applies to keys typed on another.

use std::collections::{BTreeSet, HashMap};

pub const KEYBOARD_PAGE: u32 = 0x07;
pub const CONSUMER_PAGE: u32 = 0x0C;
/// Apple vendor top case page; usage 0x03 is fn / globe.
pub const TOP_CASE_PAGE: u32 = 0xFF;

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
