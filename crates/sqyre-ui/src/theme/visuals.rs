//! Dark visuals apply + framed section chrome.
//!
//! Spacing is left to egui defaults; no custom margins, scroll spacing, or
//! density. Re-introduce spacing per role explicitly where needed.

use egui::{self, CornerRadius, Stroke, Visuals};

use super::{tokens, RADIUS_SM, STROKE_FOCUS, STROKE_HAIRLINE};

/// egui dark visuals mapped onto the Sqyre [`Tokens`](super::Tokens).
pub(crate) fn dark_visuals() -> Visuals {
    let t = tokens();
    let mut v = Visuals::dark();

    v.hyperlink_color = t.accent;
    v.error_fg_color = t.danger;
    v.warn_fg_color = t.warning;
    v.selection.bg_fill = t.accent_selected;
    v.selection.stroke = Stroke::new(STROKE_HAIRLINE, t.brand_cream);

    v.widgets.noninteractive.bg_stroke = t.split_stroke();

    v.widgets.hovered.bg_stroke = Stroke::new(STROKE_HAIRLINE, t.accent);
    v.widgets.hovered.weak_bg_fill = t.accent_tint;
    v.widgets.hovered.bg_fill = t.accent_hover;

    v.widgets.active.bg_stroke = Stroke::new(STROKE_HAIRLINE, t.accent);
    v.widgets.active.weak_bg_fill = t.accent_pressed;

    v.widgets.open.bg_stroke = Stroke::new(STROKE_HAIRLINE, t.accent_line);

    v.window_stroke = Stroke::new(STROKE_HAIRLINE, t.accent);
    v.text_cursor.stroke = Stroke::new(STROKE_FOCUS, t.accent);

    v
}

/// Lock dark mode and install Sqyre visuals.
///
/// Spacing customs removed: egui defaults own `item_spacing`, `button_padding`,
/// margins, scroll style, and panel spacing.
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, dark_visuals());
}

// Scroll-spacing customs (`scroll_style`, `apply_scroll_host_spacing`,
// `2.0`, `chrome_inner_margin*`, `scroll_host_margin`,
// `popup_frame*` scroll margins) removed; egui owns scroll spacing.

/// `Frame::popup` with egui default inner margin — the one popup chrome frame.
pub(crate) fn popup_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::popup(ui.style())
}

/// [`popup_frame`] from a context (permissions Modal, edit-tip Window frame).
pub(crate) fn popup_frame_ctx(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(ctx.global_style().as_ref())
}

/// Slim window title bar for [`crate::layout::fit_dialog_popup`].
///
/// Spacing customs removed; egui owns title-frame margins.
pub(crate) fn compact_title_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style)
}

/// Rounded group frame: `accent-wash` fill, `accent-selected` hairline, `radius-sm`.
///
/// Inner margin removed; egui owns frame spacing.
pub(crate) fn section_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(tokens().accent_wash)
        .stroke(tokens().frame_stroke())
        .corner_radius(CornerRadius::same(RADIUS_SM))
}

/// Full-width framed card.
pub(crate) fn framed_section(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    // Cap width *inside* the frame. Measuring outside and then applying
    // `set_max_width` ignores inner_margin/stroke, so the right border clips.
    // Clip-anchored: the reserved scrollbar lane insets the clip, not max_rect.
    section_frame(ui).show(ui, |ui| {
        crate::layout::clamp_row_right_to_clip(ui);
        add_contents(ui);
    });
    // Section-gap spacing removed; egui owns spacing between widgets.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_visuals_map_tokens() {
        let t = tokens();
        let v = dark_visuals();
        assert!(v.dark_mode);
        assert_eq!(v.hyperlink_color, t.accent);
        assert_eq!(v.error_fg_color, t.danger);
        assert_eq!(v.warn_fg_color, t.warning);
        assert_eq!(v.selection.bg_fill, t.accent_selected);
        assert_eq!(v.selection.stroke.color, t.brand_cream);
        assert_eq!(v.widgets.hovered.bg_fill, t.accent_hover);
        assert_eq!(v.widgets.hovered.weak_bg_fill, t.accent_tint);
        assert_eq!(v.widgets.active.weak_bg_fill, t.accent_pressed);
        assert_eq!(v.widgets.open.bg_stroke.color, t.accent_line);
        assert_eq!(v.window_stroke.color, t.accent);
        assert_eq!(v.widgets.noninteractive.bg_stroke, t.split_stroke());
    }

    #[test]
    fn compact_title_frame_is_slim() {
        let style = egui::Style {
            visuals: dark_visuals(),
            ..Default::default()
        };
        assert_eq!(compact_title_frame(&style), egui::Frame::window(&style));
    }

    #[test]
    fn section_frame_uses_wash_fill_and_frame_stroke() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let f = section_frame(ui);
            assert_eq!(f.fill, tokens().accent_wash);
            assert_eq!(f.stroke, tokens().frame_stroke());
            assert_eq!(f.corner_radius, CornerRadius::same(RADIUS_SM));
            assert_eq!(
                popup_frame(ui).inner_margin,
                egui::Frame::popup(ui.style()).inner_margin
            );
        })
        .drop_without_applying_deltas();
    }
}
