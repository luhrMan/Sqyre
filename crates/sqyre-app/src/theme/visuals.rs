//! Dark visuals apply + framed section chrome.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

use super::tokens::{
    accent, accent_dim, chip_fill, density, error_fg, frame_fill, inner_stroke, panel_split_stroke,
    rgba, warn_fg, LIST_ROW_HEIGHT, SPACE_2, SPACE_4, WINDOW_RESIZE_CORNER_SIZE,
};

/// Selected-text stroke — light cream readable on dim gold fill.
const SELECTION_FG: Color32 = Color32::from_rgb(0xf5, 0xe6, 0xc0);

/// Dark visuals with Sqyre yellow for primary accents (selection, hover, links).
pub fn dark_visuals() -> Visuals {
    let mut v = Visuals::dark();
    let dim = accent_dim();
    let acc = accent();
    let acc_rgba = |a: u8| rgba([acc.r(), acc.g(), acc.b(), a]);

    v.hyperlink_color = acc;
    v.error_fg_color = error_fg();
    v.warn_fg_color = warn_fg();
    v.selection.bg_fill = dim;
    v.selection.stroke = Stroke::new(1.0, SELECTION_FG);

    // Separators + panel split lines — half-opacity structural stroke (not dim inner cards).
    v.widgets.noninteractive.bg_stroke = panel_split_stroke();

    v.widgets.hovered.bg_stroke = Stroke::new(1.0, acc);
    v.widgets.hovered.weak_bg_fill = chip_fill();
    v.widgets.hovered.bg_fill = acc_rgba(0x35);

    v.widgets.active.bg_stroke = Stroke::new(1.0, acc);
    v.widgets.active.weak_bg_fill = acc_rgba(0x50);

    v.widgets.open.bg_stroke = Stroke::new(1.0, acc_rgba(0x80));

    v.window_stroke = Stroke::new(1.0, acc);
    v.text_cursor.stroke = Stroke::new(2.0, acc);

    // Small corner grip: egui's 12pt `///` glyph covers too much of whatever
    // sits at a dialog's bottom-right. The hit zone is tightened in
    // `SettingsUi::apply_appearance` (`resize_grab_radius_corner`).
    v.resize_corner_size = WINDOW_RESIZE_CORNER_SIZE;

    v
}

/// Lock dark mode and install Sqyre visuals.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, dark_visuals());
    ctx.all_styles_mut(|style| {
        style.spacing.interact_size.y = LIST_ROW_HEIGHT;
        style.spacing.scroll = scroll_style();
        apply_scroll_host_spacing(style);
    });
}

/// Floating scrollbars that stay readable when content overflows.
///
/// `floating_allocated_width` stays 0: bars are a pure overlay at the viewport
/// edge, so content keeps its full width/height and no lane is reserved. The
/// thin dormant bar and the expanded hover bar (plus its `bar_width` hit rect)
/// sit on top of the content edge — [`crate::widgets::visible_content_width`]
/// subtracts that overlay where chrome must stay clear of it.
/// Dormant handle opacity is raised so H/V bars are visible without requiring
/// hover — otherwise narrow panels look clipped.
pub fn scroll_style() -> egui::style::ScrollStyle {
    let mut s = egui::style::ScrollStyle::floating();
    s.dormant_handle_opacity = 0.55;
    s.active_handle_opacity = 1.0;
    s.interact_handle_opacity = 1.0;
    s.dormant_background_opacity = 0.25;
    s.active_background_opacity = 0.5;
    s.interact_background_opacity = 0.8;
    s
}

/// Minimum pad on scroll-host top / right / bottom ([`SPACE_2`]).
///
/// Keeps floating scrollbars near the fill edge, leaves tip/hit room at the
/// panel edge, and keeps top/bottom even (spacing-roles example map).
pub const SCROLL_HOST_TRAILING: i8 = SPACE_2 as i8;

/// Even pad around framed list selection rects (same 2px as [`SCROLL_HOST_TRAILING`]).
///
/// Outer inset from the content lane; list rows also use it as symmetric inner
/// `button_padding` so icon/text sit left-justified with equal top/bottom room
/// in a vertically centered fill (spacing-roles example map).
pub const RECT_PAD: f32 = SPACE_2;

/// Leading (left) pad for popup / tip / HUD chrome — density-aware SSOT.
///
/// Left tracks density element (clamped to ≥ [`SPACE_4`]). Top / right / bottom
/// use [`SCROLL_HOST_TRAILING`] so framed hosts stay even and bars stay near-flush
/// without reclaim into padding.
pub fn chrome_inner_margin(ui: &egui::Ui) -> egui::Margin {
    chrome_inner_margin_ctx(ui.ctx())
}

/// [`chrome_inner_margin`] when only a [`egui::Context`] is available (Modal /
/// Window builders before the body `Ui` exists).
pub fn chrome_inner_margin_ctx(ctx: &egui::Context) -> egui::Margin {
    scroll_host_margin(density(ctx).element)
}

/// Scroll-host frame pad: left = content pad; top/right/bottom = [`SCROLL_HOST_TRAILING`].
///
/// `element` is the density element gap (same input as [`chrome_inner_margin`]).
/// Vertical sides match so framed rectangles are not heavier on top than bottom.
pub fn scroll_host_margin(element: f32) -> egui::Margin {
    let h = element.max(SPACE_4) as i8;
    egui::Margin {
        left: h,
        right: SCROLL_HOST_TRAILING,
        top: SCROLL_HOST_TRAILING,
        bottom: SCROLL_HOST_TRAILING,
    }
}

/// Set trailing `menu_margin` / `window_margin` to [`SCROLL_HOST_TRAILING`] so
/// egui `Frame::popup` and windows keep bars near the fill edge with even
/// top/bottom pad.
pub fn apply_scroll_host_spacing(style: &mut egui::Style) {
    let menu = scroll_host_margin(SPACE_4);
    style.spacing.menu_margin = menu;
    let w = style.spacing.window_margin;
    style.spacing.window_margin = egui::Margin {
        left: w.left,
        right: SCROLL_HOST_TRAILING,
        top: SCROLL_HOST_TRAILING,
        bottom: SCROLL_HOST_TRAILING,
    };
}

/// `Frame::popup` + [`chrome_inner_margin`] — the one popup chrome frame.
pub fn popup_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::popup(ui.style()).inner_margin(chrome_inner_margin(ui))
}

/// [`popup_frame`] from a context (permissions Modal, edit-tip Window frame).
pub fn popup_frame_ctx(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(ctx.global_style().as_ref()).inner_margin(chrome_inner_margin_ctx(ctx))
}

/// Slim window title bar for [`crate::widgets::fit_dialog_popup`].
///
/// egui's default title frame inherits `window_margin` on every side, which
/// inflates the bar past the Heading row. Horizontal margins stay matched to
/// the window; vertical uses [`SPACE_2`].
pub fn compact_title_frame(style: &egui::Style) -> egui::Frame {
    let m = style.spacing.window_margin;
    egui::Frame::window(style).inner_margin(egui::Margin::symmetric(m.left, SPACE_2 as i8))
}

/// Rounded group frame with a faint Sqyre fill + dim gold stroke.
///
/// Inner margin tracks density element gap, clamped to [`SPACE_2`]…[`SPACE_4`]
/// so Compact cards tighten and Spaced cards do not inflate past Normal.
pub fn section_frame(ui: &egui::Ui) -> egui::Frame {
    let m = density(ui.ctx()).element.clamp(SPACE_2, SPACE_4) as i8;
    egui::Frame::group(ui.style())
        .fill(frame_fill())
        .stroke(inner_stroke())
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::same(m))
}

/// Full-width framed card, then a [`super::section_gap`] gap after it.
pub fn framed_section(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    // Cap width *inside* the frame. Measuring outside and then applying
    // `set_max_width` ignores inner_margin/stroke, so the right border clips.
    // Clip-anchored: the reserved scrollbar lane insets the clip, not max_rect.
    section_frame(ui).show(ui, |ui| {
        crate::widgets::clamp_row_right_to_clip(ui);
        add_contents(ui);
    });
    super::add_section_gap(ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::{accent_dim, inner_stroke, panel_split_stroke, PRIMARY};

    #[test]
    fn dark_visuals_use_sqyre_accents() {
        let v = dark_visuals();
        assert!(v.dark_mode);
        assert_eq!(v.hyperlink_color, PRIMARY);
        assert_eq!(v.error_fg_color, error_fg());
        assert_eq!(v.warn_fg_color, warn_fg());
        assert_eq!(v.selection.bg_fill, accent_dim());
        assert_eq!(v.widgets.hovered.bg_stroke.color, PRIMARY);
        assert_eq!(v.window_stroke.color, PRIMARY);
        assert_eq!(v.widgets.noninteractive.bg_stroke, panel_split_stroke());
        assert_eq!(v.resize_corner_size, WINDOW_RESIZE_CORNER_SIZE);
    }

    #[test]
    fn scrollbars_overlay_the_edge_without_reserving_a_lane() {
        let s = scroll_style();
        assert!(s.floating);
        // Zero allocated width: egui leaves the content rect and clip
        // untouched and paints the bar over the viewport edge, so scrollable
        // content keeps the full extent and bars consume no space.
        assert_eq!(s.floating_allocated_width, 0.0);
        assert_eq!(s.allocated_width(), 0.0);
    }

    #[test]
    fn window_chrome_is_strong_outer_weak_inner() {
        let style = egui::Style {
            visuals: dark_visuals(),
            ..Default::default()
        };
        assert_eq!(style.visuals.window_stroke.color, PRIMARY);
        assert_eq!(inner_stroke().color, accent_dim());
        assert_eq!(panel_split_stroke().color.a(), 0x80);
    }

    #[test]
    fn compact_title_frame_is_slim() {
        let style = egui::Style {
            visuals: dark_visuals(),
            ..Default::default()
        };
        let title = compact_title_frame(&style);
        assert_eq!(title.inner_margin.top, SPACE_2 as i8);
        assert_eq!(title.inner_margin.bottom, SPACE_2 as i8);
        assert_eq!(title.inner_margin.left, style.spacing.window_margin.left);
    }

    #[test]
    fn chrome_inner_margin_tracks_density_with_trailing_pad() {
        let ctx = egui::Context::default();
        // Default density = Normal (element 4) → left 4; top/right/bottom trailing.
        let m = chrome_inner_margin_ctx(&ctx);
        assert_eq!(m.left, SPACE_4 as i8);
        assert_eq!(m.top, SCROLL_HOST_TRAILING);
        assert_eq!(m.right, SCROLL_HOST_TRAILING);
        assert_eq!(m.bottom, SCROLL_HOST_TRAILING);

        crate::theme::set_density(&ctx, crate::theme::DensityGaps::new(4.0, 2.0));
        let compact = chrome_inner_margin_ctx(&ctx);
        assert_eq!(compact.left, SPACE_4 as i8);
        assert_eq!(compact.top, SCROLL_HOST_TRAILING);
        assert_eq!(compact.right, SCROLL_HOST_TRAILING);
        assert_eq!(compact.bottom, SCROLL_HOST_TRAILING);

        crate::theme::set_density(&ctx, crate::theme::DensityGaps::new(12.0, 8.0));
        let spaced = chrome_inner_margin_ctx(&ctx);
        assert_eq!(spaced.left, crate::theme::SPACE_8 as i8);
        assert_eq!(spaced.top, SCROLL_HOST_TRAILING);
        assert_eq!(spaced.bottom, SCROLL_HOST_TRAILING);
        assert_eq!(spaced.right, SCROLL_HOST_TRAILING);
    }

    #[test]
    fn apply_scroll_host_spacing_sets_trailing_menu_and_window() {
        let mut style = egui::Style::default();
        style.spacing.window_margin = egui::Margin::same(crate::theme::SPACE_8 as i8);
        style.spacing.menu_margin = egui::Margin::same(crate::theme::DENSE_GAP as i8);
        apply_scroll_host_spacing(&mut style);
        assert_eq!(
            style.spacing.window_margin.left,
            crate::theme::SPACE_8 as i8
        );
        assert_eq!(style.spacing.window_margin.right, SCROLL_HOST_TRAILING);
        assert_eq!(style.spacing.window_margin.top, SCROLL_HOST_TRAILING);
        assert_eq!(style.spacing.window_margin.bottom, SCROLL_HOST_TRAILING);
        assert_eq!(style.spacing.menu_margin.right, SCROLL_HOST_TRAILING);
        assert_eq!(style.spacing.menu_margin.top, SCROLL_HOST_TRAILING);
        assert_eq!(style.spacing.menu_margin.bottom, SCROLL_HOST_TRAILING);
        assert!(style.spacing.menu_margin.left > 0);
    }

    #[test]
    fn popup_and_section_frames_use_shared_margins() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let popup = popup_frame(ui);
            assert_eq!(popup.inner_margin, chrome_inner_margin(ui));
            assert_eq!(section_frame(ui).stroke.color, accent_dim());
            let m = section_frame(ui).inner_margin;
            assert!(m.left >= SPACE_2 as i8 && m.left <= SPACE_4 as i8);
        })
        .drop_without_applying_deltas();
    }
}
