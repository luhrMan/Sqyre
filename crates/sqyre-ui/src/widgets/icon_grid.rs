//! The one icon grid (`lists.md`): items as cells showing their
//! icon variants in turn, selectable in a list and plain in a
//! tooltip.

use std::sync::Arc;
use std::time::Duration;

use sqyre_theme::{Line, Radius, Size, Theme};

use super::drawn::{Pen, Points};
use super::image_view::ImageKind;
use super::texture::TextureStore;
use crate::shell::to_egui_color;
use crate::{RefOption, TargetTint};

/// The saved images of one entity as image bytes: an item's icon
/// variants in name order, or another's one image.
pub type ItemVariants = Arc<[Arc<[u8]>]>;

/// One cell of an Image Search tooltip grid.
#[derive(Clone, Debug)]
pub struct TargetCell {
    pub name: String,
    pub tint: TargetTint,
    pub variants: ItemVariants,
}

/// One titled grid of an Image Search tooltip (`action-tree.md`):
/// a tag filter's items, or the whole set it will search.
#[derive(Clone, Debug)]
pub struct TargetGroup {
    pub title: String,
    pub tint: TargetTint,
    pub cells: Vec<TargetCell>,
}

/// The grid rows one tooltip group shows before it says how many
/// more there are: a tooltip cannot scroll.
const TIP_ROWS: usize = 3;

/// How many `cell`-wide columns fit in `width`, at least one.
pub(crate) fn columns(width: f32, cell: f32, gap: f32) -> usize {
    // The slack keeps a cell sized to fill the row from rounding out of it.
    (((width + gap) / (cell + gap) + 0.01).floor() as usize).max(1)
}

/// The cell ↑ / ↓ (`rows` of ∓1) reaches from `current`: the same
/// column, wrapping within it.
pub(crate) fn row_step(current: usize, len: usize, cols: usize, rows: i32) -> usize {
    let column = current % cols;
    let column_len = (len - column).div_ceil(cols);
    let row = (current / cols) as i32 + rows;
    column + row.rem_euclid(column_len as i32) as usize * cols
}

/// Which of `count` variants of `name` shows at `seconds`: each in
/// turn, one a second. Items start at different variants, so a grid
/// does not show every Original at once.
fn variant_at(seconds: f64, name: &str, count: usize) -> usize {
    let start: usize = name.bytes().map(usize::from).sum();
    (start + seconds.max(0.0) as usize) % count
}

/// Paint one item cell over `response`'s rect: the variant whose
/// turn it is, or the brand shield when no variant decodes.
pub(crate) fn paint_cell(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    response: &egui::Response,
    cell: &TargetCell,
    selected: bool,
) {
    let TargetCell {
        name,
        tint,
        variants,
    } = cell;
    super::selected(response, egui::Role::Button, true, selected, name);
    let rect = response.rect;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let visuals = ui.style().interact_selectable(response, selected);
    let pen = Pen::new(ui.painter());
    let stroke = match tint_color(theme, *tint) {
        Some(color) => pen.stroke(Points::from(Line::Mark), color),
        None => visuals.bg_stroke,
    };
    pen.rect(
        rect,
        Points::from(Radius::Md),
        visuals.weak_bg_fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(ui.spacing().button_padding.x);
    if variants.len() > 1 {
        crate::Repaint::At(Duration::from_secs(1)).apply(ui.ctx());
    }
    let start = match variants.len() {
        0 => 0,
        count => variant_at(ui.input(|i| i.time), name, count),
    };
    let shown = variants[start..]
        .iter()
        .chain(&variants[..start])
        .find_map(|bytes| textures.bytes(ui.ctx(), "item-icon", bytes));
    // An item with no icon shows the brand shield, never its name.
    let tex = shown
        .clone()
        .unwrap_or_else(|| super::button::brand_texture(ui, textures, false));
    let [w, h] = tex.resolution().map(|side| side as f32);
    let scale = super::image_view::fit_scale(w, h, inner.width(), inner.height());
    let image = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h) * scale);
    if shown.is_some() {
        super::image_view::paint_checkered_image(&pen, textures, theme, image, tex.id());
        super::image_view::paint_border(&pen, theme, rect, image);
    } else {
        pen.image(
            tex.id(),
            image,
            super::image_view::full_uv(),
            egui::Color32::WHITE,
        );
    }
}

/// The tooltip of what has saved `images`: its `name`, when `anchor`
/// does not show it, then each image that decodes with its size in
/// pixels. No image is larger than its `kind` allows, and together
/// they are no higher than one screen picture.
pub(crate) fn image_tip(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    anchor: &egui::Response,
    name: Option<&str>,
    images: &[Arc<[u8]>],
    kind: ImageKind,
) {
    if !anchor.hovered() {
        return;
    }
    let images = images.iter();
    let shown: Vec<egui::TextureHandle> = images
        .filter_map(|bytes| textures.bytes(ui.ctx(), "item-icon", bytes))
        .collect();
    if name.is_none() && shown.is_empty() {
        return;
    }
    crate::surface::Surface::tooltip(anchor).show(ui, |ui| {
        if let Some(name) = name {
            ui.label(name);
        }
        let share = ImageKind::Screen.hover_box().y / shown.len() as f32;
        let mut max = kind.hover_box();
        max.y = max.y.min(share);
        for tex in &shown {
            let [w, h] = tex.resolution();
            crate::layout::centred_row(ui, |ui| {
                super::image_view::paint_hover_texture(ui, textures, theme, tex, max);
                ui.label(format!("{w}×{h} px"));
            });
        }
    });
}

/// A picker's `options` as a grid of cells, those `selected` lit: the
/// option clicked.
pub(crate) fn option_grid<'o>(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    options: &'o [RefOption],
    selected: impl Fn(&RefOption) -> bool,
) -> Option<&'o RefOption> {
    let mut picked = None;
    crate::layout::centred_wrapped_row(ui, |ui| {
        for option in options {
            let side = egui::Vec2::splat(Size::GridCell.points());
            let (_, response) = ui.allocate_exact_size(side, egui::Sense::click());
            let cell = TargetCell {
                name: option.label.clone(),
                tint: TargetTint::None,
                variants: option.images.clone(),
            };
            paint_cell(ui, textures, theme, &response, &cell, selected(option));
            image_tip(
                ui,
                textures,
                theme,
                &response,
                Some(&cell.name),
                &cell.variants,
                option.image_kind,
            );
            if response.clicked() {
                picked = Some(option);
            }
        }
    });
    picked
}

/// The cell side at which `count` cells fill one tooltip row, kept
/// between the smallest tooltip cell and a list's grid cell. The width is the
/// tooltip's own, never what is left of its container: an auto-sized
/// tooltip would feed that back each frame.
pub(crate) fn tip_cell_side(ui: &egui::Ui, count: usize) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    ((ui.spacing().tooltip_width + gap) / count.max(1) as f32 - gap)
        .clamp(Size::TipCell.points(), Size::GridCell.points())
}

/// One tooltip group: its tinted title and count, then its cells
/// `side` wide.
pub(crate) fn target_group(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    group: &TargetGroup,
    side: f32,
) {
    let sign = match group.tint {
        TargetTint::Include => "+",
        TargetTint::Exclude => "−",
        TargetTint::None => "",
    };
    let total = group.cells.len();
    let title = egui::RichText::new(format!("{sign}{} ({total})", group.title));
    ui.label(match tint_color(theme, group.tint) {
        Some(color) => title.color(color),
        None => title,
    });
    let cols = columns(
        ui.spacing().tooltip_width,
        side,
        ui.spacing().item_spacing.x,
    );
    let shown = total.min(cols * TIP_ROWS);
    for row in group.cells[..shown].chunks(cols) {
        crate::layout::centred_row(ui, |ui| {
            for cell in row {
                let (_, response) =
                    ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
                paint_cell(ui, textures, theme, &response, cell, false);
            }
        });
    }
    if shown < total {
        ui.label(format!("+{} more", total - shown));
    }
}

/// The outline and title colour of `tint` (`action-tree.md`).
fn tint_color(theme: &Theme, tint: TargetTint) -> Option<egui::Color32> {
    match tint {
        TargetTint::Include => Some(to_egui_color(theme.palette().run_start)),
        TargetTint::Exclude => Some(to_egui_color(theme.palette().run_stop)),
        TargetTint::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::list::stepped;

    #[test]
    fn variants_take_turns_each_second() {
        let shown: Vec<usize> = [0.0, 0.9, 1.0, 2.0, 3.0]
            .into_iter()
            .map(|seconds| variant_at(seconds, "Bag", 3))
            .collect();
        let first = shown[0];
        assert_eq!(
            shown,
            [first, first, (first + 1) % 3, (first + 2) % 3, first]
        );
        assert_eq!(variant_at(5.0, "Bag", 1), 0);
    }

    #[test]
    fn grid_keys_stay_in_the_column_and_wrap() {
        // 0 1 2 / 3 4 5 / 6
        assert_eq!(row_step(1, 7, 3, 1), 4);
        assert_eq!(row_step(4, 7, 3, 1), 1, "the short column wraps early");
        assert_eq!(row_step(0, 7, 3, -1), 6);
        assert_eq!(row_step(6, 7, 3, 1), 0);
        assert_eq!(row_step(1, 2, 3, 1), 1, "one row has nowhere to go");
        assert_eq!(stepped(Some(6), 1, 7), Some(0));
        assert_eq!(stepped(Some(0), -1, 7), Some(6));
    }

    #[test]
    fn a_cell_without_an_icon_draws_the_shield_and_no_text() {
        let ctx = egui::Context::default();
        let mut textures = TextureStore::new();
        let cell = TargetCell {
            name: "Rope".to_string(),
            tint: TargetTint::None,
            variants: ItemVariants::default(),
        };
        let mut shield = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let size = egui::Vec2::splat(Size::GridCell.points());
            let (_, response) = ui.allocate_exact_size(size, egui::Sense::hover());
            paint_cell(ui, &mut textures, &Theme::brand(), &response, &cell, false);
            shield = Some(super::super::button::brand_texture(ui, &mut textures, false).id());
        });
        output.textures_delta.clear();
        let shapes = || output.shapes.iter().map(|clipped| &clipped.shape);
        assert!(!shapes().any(|shape| matches!(shape, egui::Shape::Text(_))));
        assert!(shapes().any(|shape| Some(shape.texture_id()) == shield));
    }

    #[test]
    fn columns_count_whole_cells_and_never_reach_zero() {
        assert_eq!(columns(208.0, 64.0, 8.0), 3);
        assert_eq!(columns(207.0, 64.0, 8.0), 2);
        assert_eq!(columns(10.0, 64.0, 8.0), 1);
        for count in 1..=40 {
            let cell = (500.0 + 6.0) / count as f32 - 6.0;
            assert_eq!(columns(500.0, cell, 6.0), count, "{count} fill one row");
        }
    }
}
