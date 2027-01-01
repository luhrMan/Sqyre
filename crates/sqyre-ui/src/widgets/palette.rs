//! The command palette's rows (shell.md, lists.md): its entries,
//! A–Z as the app derived them, the keyboard-selected one framed,
//! at most a windowful painted. The search field and the keys are
//! [`super::super::view::ShowCx::palette`]'s; this paints the list.

use super::drawn::Points;
use super::icon::{action_icon, texture_icon};
use super::names::{aligned_text, most_width, widest};
use super::stripe;
use crate::view::{PaletteRowView, Rest};

/// Rows shown at once, in the palette and in a completion menu (the rest
/// scroll with the selection).
pub(super) const VISIBLE_ROWS: usize = 8;

/// Paint the row window around `selected`; returns the clicked
/// row's index into `rows`, if any.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn palette_rows(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    rows: &[PaletteRowView],
    selected: usize,
) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let selected = selected.min(rows.len() - 1);
    let start = selected
        .saturating_sub(VISIBLE_ROWS / 2)
        .min(rows.len().saturating_sub(VISIBLE_ROWS));
    let end = (start + VISIBLE_ROWS).min(rows.len());
    // Every row's name counts, painted or not, so the hints stay where
    // they are while the list scrolls.
    let button = egui::TextStyle::Button;
    let hinted = rows.iter().filter(|row| !row.hint.is_empty());
    let column = widest(ui, button, hinted.map(|row| row.label.as_str()))
        .min(most_width(ui.available_width()));
    let mut picked = None;
    for (index, row) in rows[start..end].iter().enumerate() {
        let index = start + index;
        let label = if row.hint.is_empty() {
            egui::WidgetText::from(row.label.as_str())
        } else {
            aligned_text(ui, &row.label, &format!(" — {}", row.hint), column).into()
        };
        let show = |ui: &mut egui::Ui| {
            // A jump leads with its item's or program's saved icon
            // when it has one, in place of the entry's glyph
            // (shell.md). A program or item jump is that icon alone.
            let tex = row
                .saved_icon
                .as_deref()
                .and_then(|bytes| rest.textures.saved_icon(ui.ctx(), bytes));
            match tex {
                Some(tex) => {
                    texture_icon(ui, tex);
                }
                None => {
                    action_icon(
                        ui,
                        &row.icon,
                        Points::from(sqyre_theme::Size::Icon),
                        ui.visuals().weak_text_color(),
                    );
                }
            }
            let shown = if row.icon_only {
                let shown = ui.selectable_label(index == selected, "");
                crate::widgets::labeled(&shown, egui::Role::Button, true, &row.label);
                crate::surface::tip(ui, &shown, &row.label);
                shown
            } else {
                ui.selectable_label(index == selected, label)
            };
            super::place_tip::place_tip(ui, rest, &shown, row.place.as_ref());
            if shown.clicked() {
                picked = Some(index);
            }
        };
        stripe::striped(ui, index, |ui| crate::layout::centred_row(ui, show));
    }
    picked
}
