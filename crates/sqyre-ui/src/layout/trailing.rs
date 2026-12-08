//! Rows whose right end holds trailing controls (buttons, status, counts).
//!
//! Use these instead of a bare `Layout::right_to_left`:
//!
//! - [`fill_row`] — a fresh row: `fill` takes what `trailing` leaves, and the
//!   row is bounded to the visible pane.
//! - [`trailing_fill`] — the same split inside a row that is already laid out
//!   (leading content placed, right edge already clamped).
//!
//! In every trailing closure the first widget added is rightmost.

use egui;

/// One row whose `fill` content (e.g. a `desired_width(f32::INFINITY)` field)
/// takes only the width left after `trailing`.
///
/// A fill-width widget followed by siblings in a plain `horizontal` pushes them
/// past the pane edge; egui then widens the parent region, so right-aligned
/// footers and later full-width content stay off-screen at any window size.
pub(crate) fn fill_row<R>(
    ui: &mut egui::Ui,
    trailing: impl FnOnce(&mut egui::Ui),
    fill: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        // A reserved floating-scrollbar lane shrinks the scroll clip but not
        // max_rect — bound the row to the clip so `trailing` cannot land in it.
        super::clamp_row_right_to_clip(ui);
        trailing_fill(ui, trailing, fill)
    })
    .inner
}

/// Lay `trailing` out from the right end of `ui`, then `fill` left-to-right
/// in what remains. For a row that is already open; bound its right edge
/// first (see [`super::clamp_row_right_to_clip`]) when it may outgrow the pane.
pub(crate) fn trailing_fill<R>(
    ui: &mut egui::Ui,
    trailing: impl FnOnce(&mut egui::Ui),
    fill: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        trailing(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), fill)
            .inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_row_keeps_trailing_inside_pane_and_parent_unwidened() {
        const PANE_W: f32 = 300.0;
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(PANE_W, 200.0));
            let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
            let mut text = String::new();
            let mut button = egui::Rect::NOTHING;
            let field = fill_row(
                &mut pane_ui,
                |ui| button = ui.add(crate::widgets::Button::text("Refresh")).rect,
                |ui| {
                    ui.add(
                        crate::widgets::TextEdit::singleline(&mut text)
                            .width(crate::widgets::TextWidth::Fixed(f32::INFINITY)),
                    )
                    .rect
                },
            );
            assert!(
                button.right() <= pane.right() + 0.5,
                "{button:?} past {pane:?}"
            );
            assert!(
                field.right() <= button.left(),
                "{field:?} overlaps {button:?}"
            );
            assert!(
                pane_ui.min_rect().width() <= PANE_W + 0.5,
                "row widened parent to {}",
                pane_ui.min_rect().width()
            );
        })
        .drop_without_applying_deltas();
    }
}
