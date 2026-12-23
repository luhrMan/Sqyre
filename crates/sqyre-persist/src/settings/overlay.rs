//! Overlay behaviour and the defaults a new overlay button is seeded from.
//! A button's own stored values are its program entity's (domain), not settings.
//!
//! The Quick Access Hub's default button and its locked-face repair
//! live here too (today's persist shape): the hub is seeded through
//! the library door by `Writer::ensure_quick_access_hub`, the one
//! creation that bypasses the named-after-a-macro check.

use serde::{Deserialize, Serialize};
use sqyre_domain::{Bounded, CoordRef, OverlayButton, QUICK_ACCESS_HUB_ICON};

/// Hub icon opacity at seed time (today's `DEFAULT_QUICK_ACCESS_OPACITY`).
const HUB_OPACITY: u8 = 220;

/// The hub button seeded into `General`: brand face (hit disk only, no
/// chrome), docked at the right edge middle of the fallback screen —
/// the host snaps it to the live monitor from there.
pub fn default_quick_access_hub_button() -> OverlayButton {
    let size: f64 = Bounded::BUTTON_SIZE.clamp(26.0);
    let (mon_w, mon_h) = (1920.0f64, 1080.0f64);
    let side = size.min(mon_w).min(mon_h).max(1.0);
    OverlayButton {
        enabled: true,
        icon: QUICK_ACCESS_HUB_ICON.to_string(),
        point: CoordRef::default(),
        x: mon_w - side,
        y: (mon_h - side) * 0.5,
        size,
        // Hit disk only — the face paints the brand logo with no chrome.
        corner_radius: Bounded::CORNER_RADIUS.clamp(size * 0.5),
        border_width: 0.0,
        border_color: None,
        border_alpha: 0,
        bg_color: None,
        bg_alpha: 0,
        icon_color: None,
        icon_alpha: HUB_OPACITY,
        icon_hover_color: None,
        show_when_found: None,
    }
}

/// Restore the hub's locked face (brand icon, no point, clear chrome).
/// Returns `true` when anything changed.
pub fn repair_quick_access_hub(btn: &mut OverlayButton) -> bool {
    let before = btn.clone();
    btn.icon = QUICK_ACCESS_HUB_ICON.to_string();
    btn.point = CoordRef::default();
    btn.border_width = 0.0;
    btn.border_alpha = 0;
    btn.bg_alpha = 0;
    *btn != before
}

/// Global overlay preferences and new-button defaults.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct OverlaySettings {
    /// Pressing an overlay button while a macro runs stops the run.
    #[field(section = "Buttons")]
    pub press_stops_run: bool,
    /// Include overlay buttons in search captures.
    pub buttons_in_detection: bool,
    /// Keep overlay buttons on screen while the Sqyre window is in front.
    pub buttons_over_sqyre: bool,
    /// Button size in points seeded into newly created buttons.
    #[field(kind = Bounded(Bounded::BUTTON_SIZE), section = "New buttons")]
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

impl sqyre_domain::Unused for OverlaySettings {}
