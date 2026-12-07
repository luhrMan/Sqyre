//! The Sqyre token palette, radius scale, and stroke scale.
//!
//! One [`Tokens`] value holds every design color; [`tokens`] builds it from the
//! active accent. Names and values match the Sqyre design system's
//! `tokens.json` (kebab-case there, snake_case here). Action category colors
//! are user-overridable and live in [`crate::model`] instead.

use egui::{Color32, Stroke};

use super::live_accent;

/// Gray 240: hovered text, headings, text on dark fills ([`super::contrast_fg`]).
pub(super) const TEXT_STRONG: Color32 = Color32::from_gray(240);
/// Text on fills brighter than Rec.601 luminance 140 ([`super::contrast_fg`]).
pub(super) const TEXT_ON_LIGHT: Color32 = Color32::from_gray(30);

/// egui controls: buttons, checkboxes, text fields, numeric steppers.
pub(crate) const RADIUS_XS: u8 = 2;
/// Section frames, icon-button hover chrome, keyboard focus ring, loupe frame.
pub(crate) const RADIUS_SM: u8 = 4;
/// Pills, tag chips, action badges, windows, menus, popups, overlay bars.
pub(crate) const RADIUS_MD: u8 = 6;
/// Main window border and floating overlay buttons.
pub const RADIUS_LG: u8 = 8;

/// Frames, separators, hover strokes, window border.
pub(crate) const STROKE_HAIRLINE: f32 = 1.0;
/// Validation outlines, include/exclude tag outline, monitor outline.
pub(crate) const STROKE_MARK: f32 = 1.5;
/// Keyboard focus ring, selection stroke, text cursor, loupe frame.
pub(crate) const STROKE_FOCUS: f32 = 2.0;

const _: () = assert!(RADIUS_XS < RADIUS_SM && RADIUS_SM < RADIUS_MD && RADIUS_MD < RADIUS_LG);
const _: () = assert!(STROKE_HAIRLINE < STROKE_MARK && STROKE_MARK < STROKE_FOCUS);

/// Every Sqyre design color, resolved against the active accent.
///
/// Rules (see the design system README): the accent ramp marks focus, hover,
/// and selection only; status colors mark status only; `canvas*` and `viz_*`
/// belong to imagery, never to chrome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    /// Sqyre gold, independent of the user's accent (brand mark, defaults).
    pub(crate) brand_gold: Color32,
    /// Text on [`Self::accent_selected`]; overlay button glyph default.
    pub(crate) brand_cream: Color32,

    /// Active accent: window stroke, hover/active strokes, links, cursor, focus.
    pub(crate) accent: Color32,
    /// Section frame fill (α 13).
    pub(crate) accent_wash: Color32,
    /// Tag chips, hovered weak fill, related-row owner highlight (α 28).
    pub(crate) accent_tint: Color32,
    /// Hovered widget fill (α 0x35).
    pub(crate) accent_hover: Color32,
    /// Selection fill, selected rows and grid cells, frame stroke (α 0x40).
    pub(crate) accent_selected: Color32,
    /// Pressed widget fill (α 0x50).
    pub(crate) accent_pressed: Color32,
    /// Separators, panel splitters, open-widget stroke, window border (α 0x80).
    pub(crate) accent_line: Color32,

    /// Text field and other input wells.
    pub(crate) surface_sunken: Color32,
    /// Window and panel fill.
    pub surface: Color32,
    /// Open combo / menu button fill.
    pub(crate) surface_raised: Color32,
    /// Resting button fill; neutral hairline.
    pub control: Color32,
    /// Hovered control fill when the accent wash is not used.
    pub(crate) control_hover: Color32,
    /// Pressed control fill.
    pub(crate) control_pressed: Color32,
    /// Labels, captions, dim states.
    pub(crate) text_muted: Color32,
    /// Interactive text.
    pub text: Color32,
    /// Hovered text, headings, text on dark fills.
    pub(crate) text_strong: Color32,
    /// Text on light fills.
    pub(crate) text_on_light: Color32,

    /// Error text and invalid strokes.
    pub(crate) danger: Color32,
    /// Invalid tree row background.
    pub(crate) danger_tint: Color32,
    /// Warning advisories, unresolved refs.
    pub warning: Color32,
    /// OK status line text.
    pub success: Color32,
    /// Execution progress sweep behind a running row.
    pub(crate) success_tint: Color32,
    /// Start macro / add controls, include (`+`) outline.
    pub(crate) run_start: Color32,
    /// Image Search include section fill.
    pub(crate) run_start_tint: Color32,
    /// Stop macro / remove controls.
    pub run_stop: Color32,
    /// Image Search exclude section fill.
    pub(crate) run_stop_tint: Color32,
    /// Execution cursor and other non-accent "where it is" markers.
    pub info: Color32,
    /// Execution cursor row; selections drawn over imagery.
    pub(crate) info_tint: Color32,
    /// Strokes over screenshots: collection bounds, cell selection, OCR boxes.
    pub(crate) info_line: Color32,
    /// Numbers, booleans, `null` in the YAML Macro Builder.
    pub(crate) syntax_literal: Color32,

    /// Backing under a capture; monitor-map desktop.
    pub canvas: Color32,
    /// Monitor fill; preview status / unavailable placeholders.
    pub(crate) canvas_raised: Color32,
    /// Monitor outline.
    pub(crate) canvas_line: Color32,
    /// Captions on canvas, monitor labels.
    pub(crate) canvas_label: Color32,
    /// Transparency checkerboard light square.
    pub(crate) checker_light: Color32,
    /// Transparency checkerboard dark square.
    pub(crate) checker_dark: Color32,
    /// Behind preview chips and in-image editors.
    pub(crate) scrim: Color32,
    /// Behind labels painted on screenshots.
    pub(crate) scrim_label: Color32,
    /// Floating macro / recording overlay panel.
    pub(crate) overlay_panel: Color32,
    /// Underlay behind captures and capture outlines (reads over any image).
    pub(crate) capture_underlay: Color32,

    /// MatchCheck best match passing (visualization only).
    pub(crate) viz_pass: Color32,
    /// MatchCheck best match below tolerance (visualization only).
    pub(crate) viz_fail: Color32,
    /// MatchCheck secondary within tolerance (visualization only).
    pub(crate) viz_within: Color32,
}

/// `c`'s color at unmultiplied alpha `a`, whatever `c`'s own alpha was.
pub(crate) fn with_alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The palette for this frame. Cheap: build it where you paint.
pub fn tokens() -> Tokens {
    let accent = live_accent();
    let danger = Color32::from_rgb(220, 80, 80);
    let run_start = Color32::from_rgb(0x36, 0xa2, 0x58);
    let run_stop = Color32::from_rgb(0xe4, 0x41, 0x34);
    let info = Color32::from_rgb(90, 160, 240);
    Tokens {
        brand_gold: super::BRAND_GOLD,
        brand_cream: Color32::from_rgb(0xf5, 0xe6, 0xc0),

        accent,
        accent_wash: with_alpha(accent, 13),
        accent_tint: with_alpha(accent, 28),
        accent_hover: with_alpha(accent, 0x35),
        accent_selected: with_alpha(accent, 0x40),
        accent_pressed: with_alpha(accent, 0x50),
        accent_line: with_alpha(accent, 0x80),

        surface_sunken: Color32::from_gray(10),
        surface: Color32::from_gray(27),
        surface_raised: Color32::from_gray(45),
        control: Color32::from_gray(60),
        control_hover: Color32::from_gray(70),
        control_pressed: Color32::from_gray(55),
        text_muted: Color32::from_gray(140),
        text: Color32::from_gray(180),
        text_strong: TEXT_STRONG,
        text_on_light: TEXT_ON_LIGHT,

        danger,
        danger_tint: with_alpha(danger, 45),
        warning: Color32::from_rgb(220, 160, 60),
        success: Color32::from_rgb(80, 160, 80),
        success_tint: Color32::from_rgba_unmultiplied(90, 200, 130, 90),
        run_start,
        run_start_tint: with_alpha(run_start, 40),
        run_stop,
        run_stop_tint: with_alpha(run_stop, 40),
        info,
        info_tint: with_alpha(info, 70),
        info_line: Color32::from_rgb(120, 180, 255),
        syntax_literal: Color32::from_rgb(110, 160, 230),

        canvas: Color32::from_gray(20),
        canvas_raised: Color32::from_gray(36),
        canvas_line: Color32::from_gray(90),
        canvas_label: Color32::from_gray(200),
        checker_light: Color32::from_gray(200),
        checker_dark: Color32::from_gray(120),
        scrim: Color32::from_rgba_unmultiplied(16, 16, 16, 170),
        scrim_label: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        overlay_panel: Color32::from_rgba_unmultiplied(20, 18, 14, 230),
        capture_underlay: Color32::BLACK,

        viz_pass: Color32::from_rgb(80, 255, 120),
        viz_fail: Color32::from_rgb(255, 200, 60),
        viz_within: Color32::from_rgb(120, 230, 180),
    }
}

impl Tokens {
    /// Inner card / preview frame: hairline in [`Self::accent_selected`].
    pub(crate) fn frame_stroke(&self) -> Stroke {
        Stroke::new(STROKE_HAIRLINE, self.accent_selected)
    }

    /// Separators, panel splitters, main window border: hairline in [`Self::accent_line`].
    pub fn split_stroke(&self) -> Stroke {
        Stroke::new(STROKE_HAIRLINE, self.accent_line)
    }

    /// Keyboard focus ring and selected card / row outline.
    pub(crate) fn focus_stroke(&self) -> Stroke {
        Stroke::new(STROKE_FOCUS, self.accent)
    }

    /// Marks drawn over screenshots (OCR boxes, collection bounds).
    pub(crate) fn image_mark_stroke(&self) -> Stroke {
        Stroke::new(STROKE_HAIRLINE, self.info_line)
    }

    /// Monitor outline on the monitor map.
    pub(crate) fn monitor_stroke(&self) -> Stroke {
        Stroke::new(STROKE_MARK, self.canvas_line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_ramp_is_one_hue_at_fixed_alphas() {
        let t = tokens();
        let ramp = [
            t.accent_wash,
            t.accent_tint,
            t.accent_hover,
            t.accent_selected,
            t.accent_pressed,
            t.accent_line,
        ];
        let alphas: Vec<u8> = ramp.iter().map(|c| c.a()).collect();
        assert_eq!(alphas, [13, 28, 0x35, 0x40, 0x50, 0x80]);
        for c in ramp {
            let [r, g, b, a] = c.to_srgba_unmultiplied();
            assert_eq!(
                Color32::from_rgba_unmultiplied(r, g, b, a),
                with_alpha(t.accent, a)
            );
        }
    }

    #[test]
    fn selection_family_is_accent_and_imagery_family_is_info() {
        let t = tokens();
        assert_eq!(t.focus_stroke().color, t.accent);
        assert_eq!(t.image_mark_stroke().color, t.info_line);
        assert_ne!(t.info, t.accent);
    }

    #[test]
    fn status_and_viz_stay_distinct() {
        let t = tokens();
        assert_ne!(t.danger, t.warning);
        assert_ne!(t.warning, t.success);
        assert_ne!(t.viz_pass, t.success);
        assert_ne!(t.viz_fail, t.warning);
        assert_ne!(t.viz_fail, t.danger);
    }

    #[test]
    fn danger_tint_and_run_tints_derive_from_their_base() {
        let t = tokens();
        assert_eq!(t.danger_tint, with_alpha(t.danger, 45));
        assert_eq!(t.run_start_tint, with_alpha(t.run_start, 40));
        assert_eq!(t.run_stop_tint, with_alpha(t.run_stop, 40));
    }

    /// Re-alpha-ing a translucent color keeps its hue instead of darkening
    /// the premultiplied channels.
    #[test]
    fn with_alpha_keeps_color_of_translucent_input() {
        let c = Color32::from_rgba_unmultiplied(200, 100, 50, 128);
        let out = with_alpha(with_alpha(c, 64), 255);
        // 8-bit premultiplied storage rounds by a couple of steps at most.
        for (got, want) in [(out.r(), 200), (out.g(), 100), (out.b(), 50)] {
            assert!(got.abs_diff(want) <= 2, "{out:?} drifted from #C86432");
        }
    }
}
