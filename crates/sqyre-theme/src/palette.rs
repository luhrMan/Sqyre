//! Every Sqyre design colour, resolved against one accent.
//!
//! Values are the inventory of today's `sqyre-ui` token palette
//! (`theme/tokens.rs` at the copy commit). Rules: the accent ramp marks
//! focus, hover and selection only; status colours mark status only;
//! `canvas*`/`viz_*` belong to imagery, never chrome.

use crate::color::{Color, TEXT_ON_LIGHT, TEXT_STRONG};

/// Sqyre gold (`#dc9d2e`): the brand colour and the default accent.
pub const BRAND_GOLD: Color = Color::rgb(0xdc, 0x9d, 0x2e);

/// Brand cream (`#f5e6c0`): overlay button glyph default, tip text.
pub const BRAND_CREAM: Color = Color::rgb(0xf5, 0xe6, 0xc0);

/// The parts of the look that follow the accent, each in the colour it is
/// drawn in: the accent, or its own override from the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The line just inside the main window, and around popups.
    pub window_border: Color,
    /// The titles of sections.
    pub headers: Color,
    /// Separators, splitters and the outlines of controls.
    pub lines: Color,
    /// Selected, hovered and pressed controls and rows.
    pub selection: Color,
    /// The shield in the toolbar.
    pub toolbar_shield: Color,
    /// The window's icon, and on Linux the desktop's for the app.
    pub window_icon: Color,
    /// The system tray icon.
    pub tray_icon: Color,
    /// The Quick Access Hub button and the buttons that fan out of it.
    pub hub_button: Color,
    /// Overlay buttons with no colour of their own, their menus and tips.
    pub overlay_buttons: Color,
    /// The boxes drawn on the desktop around places, finds and presses.
    pub desktop_marks: Color,
}

impl Parts {
    /// Every part in `accent`.
    pub const fn all(accent: Color) -> Self {
        Self {
            window_border: accent,
            headers: accent,
            lines: accent,
            selection: accent,
            toolbar_shield: accent,
            window_icon: accent,
            tray_icon: accent,
            hub_button: accent,
            overlay_buttons: accent,
            desktop_marks: accent,
        }
    }
}

/// The whole palette for one accent and its parts. Built only by
/// [`Palette::with_parts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Text on [`Self::accent_selected`]; overlay button glyph default.
    pub brand_cream: Color,
    /// The accent: links, cursor, and what no part names.
    pub accent: Color,
    /// The parts that follow the accent or have their own colour.
    pub parts: Parts,
    /// A search area's fill where there is no screen to show, and the block
    /// behind an open group of a grouped list (α 13).
    pub accent_wash: Color,
    /// Tag chips, hovered weak fill, related-row owner highlight, a
    /// selected tree row (α 28).
    pub accent_tint: Color,
    /// Hovered widget fill (α 0x35).
    pub accent_hover: Color,
    /// Selection fill, selected rows and grid cells (α 0x40).
    pub accent_selected: Color,
    /// Pressed widget fill (α 0x50).
    pub accent_pressed: Color,
    /// Separators, panel splitters, open-widget stroke (α 0x80).
    pub accent_line: Color,

    /// Window and panel fill.
    pub surface: Color,
    /// Over every other row of a list or form.
    pub row_stripe: Color,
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
    /// Behind a Save that has something to save; yellow under any accent.
    pub save_ready: Color,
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

    /// Nested `{var}` chip fill.
    pub var_ref: Color,
    /// Action-category fills for tree pills and picker columns
    /// (the built-in dark pastels).
    pub action_pastels: ActionPastels,
}

/// The built-in action-category fills, one per action group. These
/// name no domain type: `sqyre-ui` matches its category to a
/// field, so the theme stays dependency-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionPastels {
    /// Mouse & Keyboard actions.
    pub mouse_keyboard: Color,
    /// Detection actions (image search, OCR, find pixel, match check).
    pub detection: Color,
    /// Variable actions.
    pub variables: Color,
    /// Control-flow actions (loops, conditions, run macro).
    pub control_flow: Color,
    /// Wait actions.
    pub wait: Color,
    /// Everything else.
    pub miscellaneous: Color,
    /// Fill for unset/unknown values; never a category, so it is
    /// never overridden.
    pub warning: Color,
}

impl ActionPastels {
    /// Today's built-in dark pastels, verbatim.
    pub const fn dark() -> Self {
        Self {
            mouse_keyboard: Color::rgb(0x5E, 0x6B, 0x4A),
            detection: Color::rgb(0x5A, 0x4A, 0x44),
            variables: Color::rgb(0x2A, 0x42, 0x54),
            control_flow: Color::rgb(0x3A, 0x5A, 0x58),
            wait: Color::rgb(0x7B, 0x4E, 0x3E),
            miscellaneous: Color::rgb(0x8A, 0x45, 0x68),
            warning: Color::rgb(0x8A, 0x5A, 0x2A),
        }
    }
}

impl Palette {
    /// The line just inside the main window, as faint as the other lines.
    pub fn border_line(&self) -> Color {
        self.parts.window_border.with_alpha(self.accent_line.a())
    }

    /// The titles of sections, in their own colour where it reads on the
    /// surface.
    pub fn section_title(&self) -> Color {
        // Enough for text as large as they are.
        self.text_in(self.parts.headers, 3.0)
    }

    /// The titles of a tooltip's sections, whose small text needs more
    /// contrast than [`Self::section_title`].
    pub fn small_section_title(&self) -> Color {
        self.text_in(self.parts.headers, 4.5)
    }

    /// The accent for small text: the keys in the YAML Macro Builder.
    pub fn small_accent_text(&self) -> Color {
        self.text_in(self.accent, 4.5)
    }

    /// `color`, or white where it has less than `contrast` on the surface.
    fn text_in(&self, color: Color, contrast: f32) -> Color {
        if color.contrast_ratio(&self.surface) >= contrast {
            color
        } else {
            self.text_strong
        }
    }

    /// The palette for `accent`, with every part in it.
    pub fn new(accent: Color) -> Self {
        Self::with_parts(accent, Parts::all(accent))
    }

    /// The palette for `accent` with `parts` in their own colours, and every
    /// tint derived from them.
    pub fn with_parts(accent: Color, parts: Parts) -> Self {
        let danger = Color::rgb(220, 80, 80);
        let run_start = Color::rgb(0x36, 0xa2, 0x58);
        let run_stop = Color::rgb(0xe4, 0x41, 0x34);
        let info = Color::rgb(90, 160, 240);
        Self {
            brand_cream: BRAND_CREAM,
            accent,
            parts,
            accent_wash: parts.selection.with_alpha(13),
            accent_tint: parts.selection.with_alpha(28),
            accent_hover: parts.selection.with_alpha(0x35),
            accent_selected: parts.selection.with_alpha(0x40),
            accent_pressed: parts.selection.with_alpha(0x50),
            accent_line: parts.lines.with_alpha(0x80),
            surface: Color::gray(27),
            row_stripe: Color::rgba(0, 0, 0, 90),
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
            save_ready: Color::rgb(255, 214, 40),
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
            var_ref: Color::rgb(0x46, 0x62, 0x78),
            action_pastels: ActionPastels::dark(),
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

/// One menu chip row's colours in one state (fill, border, text).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChipColors {
    /// Chip fill.
    pub bg: Color,
    /// Chip border.
    pub border: Color,
    /// Row text.
    pub fg: Color,
}

/// Colours the native overlay hosts paint their popups with: the hover
/// tip panel and the chooser/context menu chips. Values are the
/// inventory of the old rasterizer's literals (`raster.rs` at the
/// copy commit); the borders follow [`Parts::overlay_buttons`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayChrome {
    /// Tip panel fill.
    pub tip_bg: Color,
    /// Tip text.
    pub tip_fg: Color,
    /// Tip panel border (the accent at α160).
    pub tip_border: Color,
    /// Menu title text.
    pub menu_title: Color,
    /// Menu row chip, idle.
    pub row_idle: ChipColors,
    /// Menu row chip, hovered.
    pub row_hover: ChipColors,
    /// Menu row chip, pressed.
    pub row_pressed: ChipColors,
    /// Muted (Cancel) chip, idle.
    pub muted_idle: ChipColors,
    /// Muted chip, hovered.
    pub muted_hover: ChipColors,
    /// Muted chip, pressed.
    pub muted_pressed: ChipColors,
}

impl OverlayChrome {
    /// The tip panel's fill, the same with any accent.
    pub const TIP_BG: Color = Color::rgb(0x1c, 0x19, 0x14);

    /// Chrome for `accent`: the borders of the tip and of the rows are the
    /// accent, dimmer at rest and brighter under the pointer. The rest is
    /// the inventoried dark panel ramp.
    pub fn new(accent: Color) -> Self {
        Self {
            tip_bg: Self::TIP_BG,
            tip_fg: BRAND_CREAM,
            tip_border: accent.with_alpha(0xa0),
            menu_title: Color::rgb(0xb8, 0xa8, 0x88),
            row_idle: ChipColors {
                bg: Color::rgb(0x32, 0x2c, 0x24),
                border: accent.at_peak(0x9a),
                fg: BRAND_CREAM,
            },
            row_hover: ChipColors {
                bg: Color::rgb(0x4a, 0x3e, 0x2a),
                border: accent.at_peak(0xef),
                fg: Color::rgb(0xff, 0xf6, 0xd8),
            },
            row_pressed: ChipColors {
                bg: Color::rgb(0x24, 0x1e, 0x16),
                border: accent,
                fg: Color::rgb(0xff, 0xf0, 0xc8),
            },
            muted_idle: ChipColors {
                bg: Color::rgb(0x2a, 0x26, 0x20),
                border: Color::rgb(0x6a, 0x5c, 0x44),
                fg: Color::rgb(0xc8, 0xb8, 0x98),
            },
            muted_hover: ChipColors {
                bg: Color::rgb(0x3a, 0x34, 0x2c),
                border: Color::rgb(0x9a, 0x88, 0x68),
                fg: Color::rgb(0xd8, 0xc8, 0xa8),
            },
            muted_pressed: ChipColors {
                bg: Color::rgb(0x1e, 0x1a, 0x16),
                border: Color::rgb(0x8a, 0x78, 0x58),
                fg: Color::rgb(0xe8, 0xd8, 0xb8),
            },
        }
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

    /// The fill of every action category.
    fn category_fills(pastels: &ActionPastels) -> [Color; 6] {
        [
            pastels.mouse_keyboard,
            pastels.detection,
            pastels.variables,
            pastels.control_flow,
            pastels.wait,
            pastels.miscellaneous,
        ]
    }

    /// Every tree guide reads on the panel, and the selected row's
    /// stands out from the rest (lists.md).
    #[test]
    fn tree_guides_read_on_the_panel() {
        let p = Palette::brand();
        for fill in category_fills(&p.action_pastels)
            .into_iter()
            .chain([p.accent])
        {
            let (rest, selected) = (fill.guide(), fill.guide_selected());
            assert!(rest.contrast_ratio(&p.surface) >= 3.0, "{fill:?}");
            assert!(selected.luminance() > rest.luminance(), "{fill:?}");
        }
    }

    /// The text of a pill, and of the variable chips inside it,
    /// reads on its fill (layout.md).
    #[test]
    fn pills_and_their_chips_read() {
        let p = Palette::brand();
        let actions = category_fills(&p.action_pastels);
        for fill in actions {
            let outline = over(fill.outline_on(), fill);
            assert!(
                outline.contrast_ratio(&fill) >= 3.0,
                "{outline:?} on {fill:?}"
            );
        }
        let others = [
            p.accent,
            p.var_ref,
            p.action_pastels.warning,
            p.run_start.text_fill(),
            p.run_stop.text_fill(),
        ];
        for fill in actions.into_iter().chain(others) {
            let text = fill.readable_on();
            assert!(fill.contrast_ratio(&text) >= 4.5, "{fill:?} under {text:?}");
        }
        assert!(p.accent.contrast_ratio(&p.surface) >= 4.5);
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
        // Button-face text, captions on canvas, and text on a light
        // fill are the other pairs body text actually sits on.
        for fg in [p.text, p.text_strong] {
            assert!(
                fg.contrast_ratio(&p.control) >= 4.5,
                "{fg:?} on control is below AA"
            );
        }
        for bg in [p.canvas, p.canvas_raised] {
            assert!(
                p.canvas_label.contrast_ratio(&bg) >= 4.5,
                "canvas_label on {bg:?} is below AA"
            );
        }
        assert!(
            p.text_on_light.contrast_ratio(&p.brand_cream) >= 4.5,
            "text_on_light on brand_cream is below AA"
        );
    }

    /// `top` painted over `under`.
    fn over(top: Color, under: Color) -> Color {
        let part = f32::from(top.a()) / 255.0;
        let mix = |top: u8, under: u8| {
            (f32::from(top) * part + f32::from(under) * (1.0 - part)).round() as u8
        };
        let red = mix(top.r(), under.r());
        Color::rgb(red, mix(top.g(), under.g()), mix(top.b(), under.b()))
    }

    /// The dark rows of a list or form stand off the light ones, and
    /// what stands on them reads as well (layout.md).
    #[test]
    fn group_blocks_stand_apart_and_read() {
        for accent in [BRAND_GOLD, Color::rgb(40, 90, 230), Color::gray(255)] {
            let p = Palette::new(accent);
            let mut under = p.surface;
            for level in 1..=3 {
                let block = over(p.accent_wash, under);
                assert!(block.contrast_ratio(&under) >= 1.03, "{accent:?} {level}");
                for text in [p.text, p.text_strong, p.warning] {
                    assert!(text.contrast_ratio(&block) >= 4.5, "{text:?} on {block:?}");
                }
                under = block;
            }
        }
    }

    #[test]
    fn striped_rows_stand_apart_and_read() {
        for accent in [BRAND_GOLD, Color::rgb(40, 90, 230), Color::gray(255)] {
            let p = Palette::new(accent);
            let dark = over(p.row_stripe, p.surface);
            assert!(p.surface.contrast_ratio(&dark) >= 1.05, "{dark:?}");
            for text in [p.text, p.text_strong, p.text_muted, p.warning] {
                assert!(text.contrast_ratio(&dark) >= 4.5, "{text:?} on {dark:?}");
            }
            assert!(p.danger.contrast_ratio(&dark) >= 4.0);
            let selected = over(p.accent_tint, dark);
            assert!(selected.contrast_ratio(&dark) >= 1.05, "{accent:?}");
        }
    }

    /// The tints and titles come from their part's colour, not the accent.
    #[test]
    fn a_parts_own_colour_reaches_what_it_draws() {
        let [border, headers, lines, selection] = [
            Color::rgb(250, 120, 120),
            Color::rgb(120, 250, 120),
            Color::rgb(120, 120, 250),
            Color::rgb(250, 250, 120),
        ];
        let parts = Parts {
            window_border: border,
            headers,
            lines,
            selection,
            ..Parts::all(BRAND_GOLD)
        };
        let p = Palette::with_parts(BRAND_GOLD, parts);
        assert_eq!(p.border_line(), border.with_alpha(0x80));
        assert_eq!(p.section_title(), headers);
        assert_eq!(p.small_section_title(), headers);
        assert_eq!(p.accent_line, lines.with_alpha(0x80));
        assert_eq!(p.accent_selected, selection.with_alpha(0x40));
        assert_eq!(p.small_accent_text(), BRAND_GOLD);
    }

    /// A section's title reads whatever the accent (layout.md).
    #[test]
    fn section_titles_read_with_any_accent() {
        assert_eq!(Palette::brand().section_title(), BRAND_GOLD);
        for accent in [
            BRAND_GOLD,
            Color::rgb(40, 20, 90),
            Color::gray(27),
            Color::gray(120),
        ] {
            let p = Palette::new(accent);
            let title = p.section_title();
            assert!(title.contrast_ratio(&p.surface) >= 3.0, "{accent:?}");
            let small = p.small_accent_text();
            assert!(small.contrast_ratio(&p.surface) >= 4.5, "{accent:?}");
        }
    }

    #[test]
    fn status_marks_meet_their_contrast_class_on_the_surface() {
        let p = Palette::brand();
        for fg in [
            p.warning,
            p.success,
            p.info,
            p.syntax_literal,
            p.accent,
            p.run_start,
        ] {
            assert!(
                fg.contrast_ratio(&p.surface) >= 4.5,
                "{fg:?} on surface is below AA"
            );
        }
        // Today's status reds sit just under AA (4.35 / 4.19): they
        // are marks, inventoried as-is; lifting them to 4.5 would be
        // a look change, not inventory. They still clear the 3:1
        // graphic floor with margin.
        for fg in [p.danger, p.run_stop] {
            assert!(
                fg.contrast_ratio(&p.surface) >= 4.0,
                "{fg:?} on surface dropped under 4.0"
            );
        }
    }

    #[test]
    fn overlay_popup_text_meets_aa_on_its_panels() {
        let p = Palette::brand();
        let o = OverlayChrome::new(p.parts.overlay_buttons);
        assert!(
            o.tip_fg.contrast_ratio(&o.tip_bg) >= 4.5,
            "tip text on tip panel is below AA"
        );
        assert!(
            o.menu_title.contrast_ratio(&o.tip_bg) >= 4.5,
            "menu title on panel is below AA"
        );
        for (label, chip) in [
            ("row idle", &o.row_idle),
            ("row hover", &o.row_hover),
            ("row pressed", &o.row_pressed),
            ("muted idle", &o.muted_idle),
            ("muted hover", &o.muted_hover),
            ("muted pressed", &o.muted_pressed),
        ] {
            assert!(
                chip.fg.contrast_ratio(&chip.bg) >= 4.5,
                "{label} text on its chip is below AA"
            );
        }
        // The tip border and pressed chip border are the accent: the
        // same mark the ramp tests cover on the surface.
        assert_eq!(o.tip_border.with_alpha(255), p.accent);
        assert_eq!(o.row_pressed.border, p.accent);
    }

    #[test]
    fn action_pastels_are_distinct_and_warning_is_none_of_them() {
        let pastels = ActionPastels::dark();
        let fills = category_fills(&pastels);
        for (index, fill) in fills.iter().enumerate() {
            assert!(
                !fills[..index].contains(fill),
                "pastel {fill:?} repeats an earlier category fill"
            );
            assert_ne!(*fill, pastels.warning, "warning fill is a category fill");
        }
        assert_ne!(
            Palette::brand().var_ref,
            pastels.variables,
            "var chip fill is not the variables pastel"
        );
    }
}
