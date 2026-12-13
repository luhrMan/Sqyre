//! Every Sqyre design colour, resolved against one accent.
//!
//! Values are the inventory of today's `sqyre-ui` token palette
//! (`theme/tokens.rs` at the copy commit). Rules: the accent ramp marks
//! focus, hover and selection only; status colours mark status only;
//! `canvas*`/`viz_*` belong to imagery, never chrome.

use crate::color::{Color, TEXT_ON_LIGHT, TEXT_STRONG};

/// Sqyre gold (`#dc9d2e`): the brand colour and the default accent.
pub const BRAND_GOLD: Color = Color::rgb(0xdc, 0x9d, 0x2e);

/// The whole palette for one accent. Built only by [`Palette::new`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Text on [`Self::accent_selected`]; overlay button glyph default.
    pub brand_cream: Color,
    /// Active accent: window stroke, hover/active strokes, links, cursor.
    pub accent: Color,
    /// Section frame fill (α 13).
    pub accent_wash: Color,
    /// Tag chips, hovered weak fill, related-row owner highlight (α 28).
    pub accent_tint: Color,
    /// Hovered widget fill (α 0x35).
    pub accent_hover: Color,
    /// Selection fill, selected rows and grid cells, frame stroke (α 0x40).
    pub accent_selected: Color,
    /// Pressed widget fill (α 0x50).
    pub accent_pressed: Color,
    /// Separators, panel splitters, open-widget stroke, window border (α 0x80).
    pub accent_line: Color,

    /// Window and panel fill.
    pub surface: Color,
    /// Resting button fill; neutral hairline.
    pub control: Color,
    /// Labels, captions, dim states.
    pub text_muted: Color,
    /// Interactive text.
    pub text: Color,
    /// Hovered text, headings, text on dark fills.
    pub text_strong: Color,
    /// Text on light fills.
    pub text_on_light: Color,

    /// Error text and invalid strokes.
    pub danger: Color,
    /// Invalid tree row background.
    pub danger_tint: Color,
    /// Warning advisories, unresolved refs.
    pub warning: Color,
    /// OK status line text.
    pub success: Color,
    /// Execution progress sweep behind a running row.
    pub success_tint: Color,
    /// Start macro / add controls, include (`+`) outline.
    pub run_start: Color,
    /// Image Search include section fill.
    pub run_start_tint: Color,
    /// Stop macro / remove controls.
    pub run_stop: Color,
    /// Image Search exclude section fill.
    pub run_stop_tint: Color,
    /// Execution cursor and other non-accent "where it is" markers.
    pub info: Color,
    /// Execution cursor row; selections drawn over imagery.
    pub info_tint: Color,
    /// Strokes over screenshots: collection bounds, cell selection, OCR boxes.
    pub info_line: Color,
    /// Numbers, booleans, `null` in the YAML Macro Builder.
    pub syntax_literal: Color,

    /// Backing under a capture; monitor-map desktop.
    pub canvas: Color,
    /// Monitor fill; preview status / unavailable placeholders.
    pub canvas_raised: Color,
    /// Captions on canvas, monitor labels.
    pub canvas_label: Color,
    /// Transparency checkerboard light square.
    pub checker_light: Color,
    /// Transparency checkerboard dark square.
    pub checker_dark: Color,
    /// Behind preview chips and in-image editors.
    pub scrim: Color,
    /// Behind labels painted on screenshots.
    pub scrim_label: Color,
    /// Floating macro / recording overlay panel.
    pub overlay_panel: Color,
    /// Underlay behind captures and capture outlines (reads over any image).
    pub capture_underlay: Color,

    /// MatchCheck best match passing (visualization only).
    pub viz_pass: Color,
    /// MatchCheck best match below tolerance (visualization only).
    pub viz_fail: Color,
    /// MatchCheck secondary within tolerance (visualization only).
    pub viz_within: Color,
}

impl Palette {
    /// The palette for `accent`, with every tint derived from it.
    pub fn new(accent: Color) -> Self {
        let danger = Color::rgb(220, 80, 80);
        let run_start = Color::rgb(0x36, 0xa2, 0x58);
        let run_stop = Color::rgb(0xe4, 0x41, 0x34);
        let info = Color::rgb(90, 160, 240);
        Self {
            brand_cream: Color::rgb(0xf5, 0xe6, 0xc0),
            accent,
            accent_wash: accent.with_alpha(13),
            accent_tint: accent.with_alpha(28),
            accent_hover: accent.with_alpha(0x35),
            accent_selected: accent.with_alpha(0x40),
            accent_pressed: accent.with_alpha(0x50),
            accent_line: accent.with_alpha(0x80),
            surface: Color::gray(27),
            control: Color::gray(60),
            text_muted: Color::gray(140),
            text: Color::gray(180),
            text_strong: TEXT_STRONG,
            text_on_light: TEXT_ON_LIGHT,
            danger,
            danger_tint: danger.with_alpha(45),
            warning: Color::rgb(220, 160, 60),
            success: Color::rgb(80, 160, 80),
            success_tint: Color::rgba(90, 200, 130, 90),
            run_start,
            run_start_tint: run_start.with_alpha(40),
            run_stop,
            run_stop_tint: run_stop.with_alpha(40),
            info,
            info_tint: info.with_alpha(70),
            info_line: Color::rgb(120, 180, 255),
            syntax_literal: Color::rgb(110, 160, 230),
            canvas: Color::gray(20),
            canvas_raised: Color::gray(36),
            canvas_label: Color::gray(200),
            checker_light: Color::gray(200),
            checker_dark: Color::gray(120),
            scrim: Color::rgba(16, 16, 16, 170),
            scrim_label: Color::rgba(0, 0, 0, 150),
            overlay_panel: Color::rgba(20, 18, 14, 230),
            capture_underlay: Color::rgb(0, 0, 0),
            viz_pass: Color::rgb(80, 255, 120),
            viz_fail: Color::rgb(255, 200, 60),
            viz_within: Color::rgb(120, 230, 180),
        }
    }

    /// The palette for the brand gold accent.
    pub fn brand() -> Self {
        Self::new(BRAND_GOLD)
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::brand()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_ramp_is_one_hue_at_fixed_alphas() {
        let p = Palette::brand();
        let ramp = [
            p.accent_wash,
            p.accent_tint,
            p.accent_hover,
            p.accent_selected,
            p.accent_pressed,
            p.accent_line,
        ];
        let alphas: Vec<u8> = ramp.iter().map(|c| c.a()).collect();
        assert_eq!(alphas, [13, 28, 0x35, 0x40, 0x50, 0x80]);
        for c in ramp {
            assert_eq!(
                [c.r(), c.g(), c.b()],
                [BRAND_GOLD.r(), BRAND_GOLD.g(), BRAND_GOLD.b()]
            );
        }
    }

    #[test]
    fn status_and_viz_stay_distinct() {
        let p = Palette::brand();
        assert_ne!(p.danger, p.warning);
        assert_ne!(p.warning, p.success);
        assert_ne!(p.viz_pass, p.success);
        assert_ne!(p.viz_fail, p.warning);
        assert_ne!(p.viz_fail, p.danger);
    }

    #[test]
    fn body_text_meets_aa_on_the_surface() {
        let p = Palette::brand();
        for fg in [p.text, p.text_strong, p.text_muted] {
            assert!(
                fg.contrast_ratio(&p.surface) >= 4.5,
                "{fg:?} on surface is below AA"
            );
        }
    }
}
