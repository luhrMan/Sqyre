//! The command palette's rows (shell.md, lists.md): its entries,
//! A–Z as the app derived them, the keyboard-selected one framed,
//! at most a windowful painted. The search field and the keys are
//! [`super::super::view::ShowCx::palette`]'s; this paints the list.

use super::drawn::Points;
use super::icon::{action_icon, texture_icon, ActionIconSpec, ButtonIcon};
use super::texture::TextureStore;
use crate::view::PaletteRowView;

/// Rows painted at once (the rest scroll with the selection).
const VISIBLE_ROWS: usize = 8;

/// Paint the row window around `selected`; returns the clicked
/// row's index into `rows`, if any.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn palette_rows(
    ui: &mut egui::Ui,
    rows: &[PaletteRowView],
    selected: usize,
    textures: &mut TextureStore,
) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let selected = selected.min(rows.len() - 1);
    let start = selected
        .saturating_sub(VISIBLE_ROWS / 2)
        .min(rows.len().saturating_sub(VISIBLE_ROWS));
    let end = (start + VISIBLE_ROWS).min(rows.len());
    let mut picked = None;
    for (index, row) in rows[start..end].iter().enumerate() {
        let index = start + index;
        let label = if row.hint.is_empty() {
            row.label.clone()
        } else {
            format!("{} — {}", row.label, row.hint)
        };
        crate::layout::centred_row(ui, |ui| {
            // A jump to a program (or into one) leads with that
            // program's saved icon when it has one, in place of
            // the entry's glyph (shell.md).
            let tex = row
                .program_icon
                .as_deref()
                .and_then(|bytes| textures.bytes(ui.ctx(), "program-icon", bytes));
            match tex {
                Some(tex) => {
                    texture_icon(ui, tex.id());
                }
                None => {
                    let spec = match &row.icon {
                        ButtonIcon::Glyph(glyph) => ActionIconSpec::Glyph(glyph),
                        ButtonIcon::Painted(spec) => spec.clone(),
                    };
                    action_icon(
                        ui,
                        &spec,
                        Points::from(sqyre_theme::Size::Icon),
                        ui.visuals().weak_text_color(),
                    );
                }
            }
            if ui.selectable_label(index == selected, &label).clicked() {
                picked = Some(index);
            }
        });
    }
    picked
}
