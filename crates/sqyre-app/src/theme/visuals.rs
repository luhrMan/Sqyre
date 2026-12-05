//! Dark visuals apply + framed section chrome.
//!
//! Spacing is left to egui defaults; no custom margins, scroll spacing, or
//! density. Re-introduce spacing per role explicitly where needed.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

use super::tokens::{
    accent, accent_dim, chip_fill, error_fg, frame_fill, inner_stroke, panel_split_stroke, rgba,
    warn_fg,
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
pub fn popup_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::popup(ui.style())
}

/// [`popup_frame`] from a context (permissions Modal, edit-tip Window frame).
pub fn popup_frame_ctx(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::popup(ctx.global_style().as_ref())
}

/// Slim window title bar for [`crate::widgets::fit_dialog_popup`].
///
/// Spacing customs removed; egui owns title-frame margins.
pub fn compact_title_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style)
}

/// Rounded group frame with a faint Sqyre fill + dim gold stroke.
///
/// Inner margin removed; egui owns frame spacing.
pub fn section_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(frame_fill())
        .stroke(inner_stroke())
        .corner_radius(CornerRadius::same(4))
}

/// Full-width framed card.
pub fn framed_section(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    // Cap width *inside* the frame. Measuring outside and then applying
    // `set_max_width` ignores inner_margin/stroke, so the right border clips.
    // Clip-anchored: the reserved scrollbar lane insets the clip, not max_rect.
    section_frame(ui).show(ui, |ui| {
        crate::widgets::clamp_row_right_to_clip(ui);
        add_contents(ui);
    });
    // Section-gap spacing removed; egui owns spacing between widgets.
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

    // `compact_title_frame` no longer customizes inner margin; keep test
    // asserting it matches egui's window title frame.
    #[test]
    fn compact_title_frame_is_slim() {
        let style = egui::Style {
            visuals: dark_visuals(),
            ..Default::default()
        };
        let title = compact_title_frame(&style);
        assert_eq!(title, egui::Frame::window(&style));
    }

    #[test]
    fn popup_and_section_frames_use_shared_margins() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let popup = popup_frame(ui);
            assert_eq!(
                popup.inner_margin,
                egui::Frame::popup(ui.style()).inner_margin
            );
            assert_eq!(section_frame(ui).stroke.color, accent_dim());
        })
        .drop_without_applying_deltas();
    }
}
