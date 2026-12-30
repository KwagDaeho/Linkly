mod action;
mod activator;
mod ball_scroll;
mod binding;
mod effective;
mod gesture;
pub mod key_remap;
pub(crate) mod model;
mod pointer;

pub use action::{Action, MacroStep, MouseClickButton, SystemCommand};
pub use activator::{
    activator_options_same, Activator, ButtonMappingEntry, ComboActivator, CustomMappingEntry,
    ScrollDirection,
};
pub use ball_scroll::BallScrollSettings;
pub use binding::ButtonBinding;
pub use gesture::{GesturePoint, GestureSettings};
pub use effective::{
    device_scoped_activators, effective_button_mappings, effective_custom_mappings, effective_long_press_ms,
    long_press_threshold,
};
pub use model::{PointerTransform, Profile};
pub use pointer::PointerSettings;
