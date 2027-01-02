//! Overlay behaviour and the defaults a new overlay button is seeded from.
//! A button's own stored values are its program entity's (domain), not settings.
//!
//! The Quick Access Hub's default button and its locked-face repair
//! live here too (today's persist shape): the hub is seeded through
//! the library door by `Writer::ensure_quick_access_hub`, the one
//! creation that bypasses the named-after-a-macro check.

use serde::{Deserialize, Serialize};
use sqyre_domain::{
    Bounded, CoordRef, Millis, OverlayButton, Rgb, ShowWhenFound, QUICK_ACCESS_HUB_ICON,
};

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
    /// Show a Stop button over every app while a macro runs, and a
    /// Continue button beside it while the macro waits for one.
    pub stop_button_during_runs: bool,
    /// Where the Stop button is, as the share of the way it can go from
    /// the left edge to the right.
    #[field(skip)]
    pub stop_button_x: f64,
    /// As `stop_button_x`, from the top edge to the bottom.
    #[field(skip)]
    pub stop_button_y: f64,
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
    #[field(kind = HexColor)]
    pub default_accent_color: String,
    /// Icon colour seeded into new buttons, as `#rrggbb` (empty = cream).
    #[field(kind = HexColor)]
    pub default_icon_color: String,
    /// Milliseconds between looks, for a button newly set to show when
    /// an item is found.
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
            stop_button_during_runs: true,
            stop_button_x: 1.0,
            stop_button_y: 0.5,
            default_button_size: 26.0,
            default_corner_radius: 8.0,
            default_border_width: 1.5,
            default_accent_color: String::new(),
            default_icon_color: String::new(),
            default_gate_interval_ms: 250,
        }
    }
}

/// Whether runs have a Stop button. A desktop stops them by its panic key.
#[cfg(target_os = "android")]
const STOP_BUTTON: bool = true;
#[cfg(not(target_os = "android"))]
const STOP_BUTTON: bool = false;

impl sqyre_domain::Unused for OverlaySettings {
    fn unused(&self, field: sqyre_domain::FieldId<Self>) -> bool {
        field == Self::STOP_BUTTON_DURING_RUNS && !STOP_BUTTON
    }
}

impl OverlaySettings {
    /// What a button looks for, and how, once it shows only when an item
    /// is found.
    pub fn new_gate(&self) -> ShowWhenFound {
        let ms = Bounded::GATE_INTERVAL.clamp(f64::from(self.default_gate_interval_ms));
        ShowWhenFound {
            interval: Millis(ms as i32),
            ..ShowWhenFound::default()
        }
    }

    /// A new button, as the New buttons settings say.
    pub fn new_button(&self) -> OverlayButton {
        let accent = Rgb::parse(&self.default_accent_color);
        OverlayButton {
            size: Bounded::BUTTON_SIZE.clamp(self.default_button_size),
            corner_radius: Bounded::CORNER_RADIUS.clamp(self.default_corner_radius),
            border_width: Bounded::BORDER_WIDTH.clamp(self.default_border_width),
            border_color: accent,
            icon_hover_color: accent,
            icon_color: Rgb::parse(&self.default_icon_color),
            ..OverlayButton::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stop_button_setting_shows_only_on_a_phone() {
        use sqyre_domain::Unused;
        let settings = OverlaySettings::default();
        let hidden = settings.unused(OverlaySettings::STOP_BUTTON_DURING_RUNS);
        assert_eq!(hidden, !STOP_BUTTON);
        assert!(!settings.unused(OverlaySettings::PRESS_STOPS_RUN));
    }

    #[test]
    fn a_new_button_takes_the_settings_and_untouched_ones_change_nothing() {
        assert_eq!(
            OverlaySettings::default().new_button(),
            OverlayButton::default()
        );
        let settings = OverlaySettings {
            default_button_size: 40.0,
            default_accent_color: "#102030".into(),
            default_icon_color: "nonsense".into(),
            ..OverlaySettings::default()
        };
        let button = settings.new_button();
        let accent = Some(sqyre_domain::Rgb::new(16, 32, 48));
        assert_eq!((button.size, button.border_color), (40.0, accent));
        assert_eq!((button.icon_hover_color, button.icon_color), (accent, None));
    }
}
