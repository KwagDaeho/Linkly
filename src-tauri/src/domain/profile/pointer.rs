use serde::{Deserialize, Serialize};

fn default_one() -> f64 {
    1.0
}

fn default_false() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerSettings {
    /// Pointer multiplier for both axes.
    #[serde(default = "default_one")]
    pub speed: f64,
    /// Legacy per-axis speeds (read for migration; see `speed()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_y: Option<f64>,
    pub acceleration: bool,
    /// Legacy unified scroll multiplier (used when axis-specific values are absent).
    #[serde(default = "default_one")]
    pub scroll_speed: f64,
    #[serde(default)]
    pub scroll_speed_vertical: Option<f64>,
    #[serde(default)]
    pub scroll_speed_horizontal: Option<f64>,
    /// Kept for older profiles; invert_* take precedence when present.
    #[serde(default = "default_false")]
    pub natural_scroll: bool,
    #[serde(default)]
    pub invert_vertical_scroll: Option<bool>,
    #[serde(default)]
    pub invert_horizontal_scroll: Option<bool>,
}

impl PointerSettings {
    /// Cursor speed for both axes. macOS scales the two axes together, so profiles
    /// that still carry separate speedX / speedY use the larger one.
    pub fn speed(&self) -> f64 {
        let x = self.speed_x.unwrap_or(self.speed);
        let y = self.speed_y.unwrap_or(self.speed);
        x.max(y).clamp(0.5, 5.0)
    }

    pub fn scroll_vertical(&self) -> f64 {
        self.scroll_speed_vertical
            .unwrap_or(self.scroll_speed)
            .clamp(0.05, 10.0)
    }

    pub fn scroll_horizontal(&self) -> f64 {
        self.scroll_speed_horizontal
            .unwrap_or(self.scroll_speed)
            .clamp(0.05, 10.0)
    }

    pub fn invert_vertical(&self) -> bool {
        self.invert_vertical_scroll.unwrap_or(false)
    }

    pub fn invert_horizontal(&self) -> bool {
        self.invert_horizontal_scroll.unwrap_or(false)
    }
}

impl Default for PointerSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            speed_x: None,
            speed_y: None,
            acceleration: true,
            scroll_speed: 1.0,
            scroll_speed_vertical: Some(1.0),
            scroll_speed_horizontal: Some(1.0),
            natural_scroll: false,
            invert_vertical_scroll: Some(false),
            invert_horizontal_scroll: Some(false),
        }
    }
}
