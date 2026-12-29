//! The rows of lists and forms in turn light and dark (`layout.md`), so
//! the eye follows one across a wide panel. Every row's stripe is painted
//! here.

use std::cell::Cell;
use std::rc::Rc;

use super::drawn::{Pen, Points};

/// Which row of its list or form is shown next.
#[derive(Clone)]
pub(crate) enum RowCount {
    /// As many are above it.
    Next(Rc<Cell<usize>>),
    /// None: what stands in a row is no row of its own.
    InRow,
}

impl RowCount {
    /// That of a list or form with no rows yet.
    pub(crate) fn start() -> Self {
        Self::Next(Rc::default())
    }

    /// Count one row: its index, if it is one.
    pub(crate) fn take(&self) -> Option<usize> {
        match self {
            Self::Next(next) => Some(next.replace(next.get() + 1)),
            Self::InRow => None,
        }
    }
}

/// Run `show`, which adds the row at `index` of its list or form to the
/// column `ui`, on that row's stripe.
pub(crate) fn striped<R>(
    ui: &mut egui::Ui,
    index: usize,
    show: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let held = Pen::new(ui.painter()).hold_place();
    let top = ui.cursor().top();
    let shown = show(ui);
    // Halfway into the gaps around the row, so stripes leave none.
    let gap = ui.spacing().item_spacing.y;
    let rows = egui::Rangef::new(top - gap / 2.0, ui.cursor().top() - gap / 2.0);
    if is_dark(index) && rows.span() > gap {
        let across = crate::layout::container_width(ui);
        let stripe = egui::Rect::from_x_y_ranges(across, rows);
        let fill = ui.visuals().faint_bg_color;
        Pen::new(ui.painter()).fill_behind(held, vec![(stripe, fill)], Points::measured(0.0));
    }
    shown
}

/// Paint what is behind `len` rows, `stride` apart from `top` down, before
/// the rows themselves: their stripes, and `tint` on those `selected`.
pub(crate) fn stripes(
    ui: &egui::Ui,
    top: f32,
    stride: f32,
    len: usize,
    selected: impl Fn(usize) -> bool,
    tint: egui::Color32,
) {
    let across = crate::layout::container_width(ui);
    let pen = Pen::new(ui.painter());
    for index in 0..len {
        let top = top + stride * index as f32;
        let row = egui::Rect::from_x_y_ranges(across, top..=top + stride);
        let fills = [
            is_dark(index).then_some(ui.visuals().faint_bg_color),
            selected(index).then_some(tint),
        ];
        for fill in fills.into_iter().flatten() {
            pen.rect_filled(row, Points::measured(0.0), fill);
        }
    }
}

/// Each list and form begins with a light row.
fn is_dark(index: usize) -> bool {
    index % 2 == 1
}

#[cfg(test)]
mod tests {
    use sqyre_theme::{Color, Density, Palette, Theme};

    use super::*;

    /// Four rows of unlike heights, striped or not: where they stand, and
    /// the stripes painted.
    fn rows(theme: &Theme, stripe: bool) -> (Vec<egui::Rect>, Vec<egui::Rect>) {
        let ctx = egui::Context::default();
        crate::shell::install(&ctx, theme);
        let mut shown = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            shown = (0..4)
                .map(|index| {
                    let row = |ui: &mut egui::Ui| {
                        let size = egui::vec2(80.0, 20.0 + 7.0 * index as f32);
                        ui.allocate_exact_size(size, egui::Sense::hover()).0
                    };
                    if stripe {
                        striped(ui, index, row)
                    } else {
                        row(ui)
                    }
                })
                .collect();
        });
        output.textures_delta.clear();
        let stripe = ctx.global_style().visuals.faint_bg_color;
        let fills = crate::test::fills(&output.shapes).into_iter();
        let stripes = fills.filter(|(_, fill)| *fill == stripe);
        (shown, stripes.map(|(rect, _)| rect).collect())
    }

    /// Every other row is on a stripe that meets its neighbours halfway, at
    /// each density and with any accent, and no row moves for it.
    #[test]
    fn every_other_row_is_striped_where_it_stood() {
        let accents = [sqyre_theme::BRAND_GOLD, Color::rgb(40, 90, 230)];
        for density in [Density::Compact, Density::Normal, Density::Spacious] {
            for accent in accents {
                let theme = Theme::new(Palette::new(accent), 14.0, 0.0, density);
                let gap = theme.space(sqyre_theme::Space::Sm);
                let (shown, stripes) = rows(&theme, true);
                assert_eq!(shown, rows(&theme, false).0, "{density:?}");
                let dark = [shown[1], shown[3]];
                let dark = dark.map(|row| row.y_range().expand(gap / 2.0));
                let painted: Vec<_> = stripes.iter().map(|stripe| stripe.y_range()).collect();
                assert_eq!(painted, dark, "{density:?}");
            }
        }
    }
}
