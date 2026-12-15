//! Overlay behaviour and the defaults a new overlay button is seeded from.
//! A button's own stored values are its program entity's (domain), not settings.

use serde::{Deserialize, Serialize};

/// Global overlay preferences and new-button defaults.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_next_domain::Fields)]
#[serde(default)]
pub struct OverlaySettings {
    /// Pressing an overlay button while a macro runs stops the run.
    pub press_stops_run: bool,
    /// Include overlay buttons in search captures.
    pub buttons_in_detection: bool,
    /// Keep overlay buttons on screen while the Sqyre window is in front.
    pub buttons_over_sqyre: bool,
    /// Button size in points seeded into newly created buttons.
    #[field(kind = Bounded(Bounded::BUTTON_SIZE))]
    pub default_button_size: f64,
    /// Corner rounding in points seeded into newly created buttons.
    #[field(kind = Bounded(Bounded::CORNER_RADIUS))]
    pub default_corner_radius: f64,
    /// Border width in points seeded into newly created buttons.
    #[field(kind = Bounded(Bounded::BORDER_WIDTH))]
    pub default_border_width: f64,
    /// Border and hover colour seeded into new buttons, as `#rrggbb` (empty = gold).
    pub default_accent_color: String,
    /// Icon colour seeded into new buttons, as `#rrggbb` (empty = cream).
    pub default_icon_color: String,
    /// Visibility-gate poll interval in milliseconds seeded into new buttons.
    #[field(kind = Bounded(Bounded::GATE_INTERVAL))]
    #[field(advanced)]
    pub default_gate_interval_ms: i32,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            press_stops_run: true,
            buttons_in_detection: true,
            buttons_over_sqyre: false,
            default_button_size: 26.0,
            default_corner_radius: 8.0,
            default_border_width: 1.5,
            default_accent_color: String::new(),
            default_icon_color: String::new(),
            default_gate_interval_ms: 250,
        }
    }
}

impl sqyre_next_domain::Unused for OverlaySettings {}
