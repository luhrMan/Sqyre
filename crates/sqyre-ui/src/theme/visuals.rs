//! Dark visuals apply + framed section chrome.
//!
//! Spacing is left to egui defaults; no custom margins, scroll spacing, or
//! density. Re-introduce spacing per role explicitly where needed.

use egui::{self, Stroke, Visuals};

use super::{tokens, STROKE_FOCUS, STROKE_HAIRLINE};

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
    v.widgets.noninteractive.fg_stroke.color = t.text_muted;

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
/// margins, scroll style, and panel spacing. The one exception is the control
/// row height, kept equal to the button height
/// ([`crate::widgets::install_control_row_height`]).
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, dark_visuals());
    crate::widgets::install_control_row_height(ctx);
}

/// `Frame::popup` with egui default inner margin — the one popup chrome frame.
pub(crate) fn popup_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::popup(ui.style())
}

/// [`popup_frame`] from a context (permissions Modal, edit-tip Window frame).
pub(crate) fn popup_frame_ctx(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(ctx.global_style().as_ref())
}

/// Slim window title bar for [`crate::layout::show_floater`].
pub(crate) fn compact_title_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style)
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
        assert_eq!(v.text_color(), t.text_muted);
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
    fn popup_frame_matches_egui_popup_margin() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(
                popup_frame(ui).inner_margin,
                egui::Frame::popup(ui.style()).inner_margin
            );
        })
        .drop_without_applying_deltas();
    }
}
