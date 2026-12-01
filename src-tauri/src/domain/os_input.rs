//! Inputs that arrive outside the event tap (e.g. learned raw HID buttons) run the
//! same trigger pipeline as tap events: chords, gesture / ball-scroll keys, triggers.

use crate::domain::profile::Activator;
use crate::domain::{ball_scroll, button_mapping, custom_mapping, gesture};

/// One press (`down`) or release of `activator`.
pub fn dispatch(activator: &Activator, down: bool) {
    if down {
        custom_mapping::note_os_down(activator, false);
        if gesture::on_os_down(activator, false) || ball_scroll::on_os_down(activator, false) {
            return;
        }
    } else {
        custom_mapping::note_os_up(activator, false);
        if gesture::on_os_up(activator, false) || ball_scroll::on_os_up(activator, false) {
            return;
        }
    }
    let _ = custom_mapping::offer_os_trigger(activator, down)
        || button_mapping::offer_os_trigger(activator, down);
}
