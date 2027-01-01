//! The one icon grid (`lists.md`): items as cells showing their
//! icon variants in turn, selectable in a list and plain in a
//! tooltip.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use sqyre_domain::{EntityKind, ItemRef};
use sqyre_theme::{Color, Line, Radius, Size, Theme};

use super::drawn::{Pen, Points};
use super::image_view::ImageKind;
use super::texture::TextureStore;
use crate::shell::to_egui_color;
use crate::view::Rest;
use crate::{Intent, Path, RefOption, TargetTint};

/// The saved images of one entity as image bytes: an item's icon
/// variants in name order, or another's one image.
pub type ItemVariants = Arc<[Arc<[u8]>]>;

/// `images`, or `icon` when there are none.
pub fn images_or_icon(images: ItemVariants, icon: Option<&Arc<[u8]>>) -> ItemVariants {
    if images.is_empty() {
        icon.into_iter().cloned().collect()
    } else {
        images
    }
}

/// One item as a cell of an icon grid.
#[derive(Clone, Debug)]
pub struct TargetCell {
    pub name: String,
    pub tint: TargetTint,
    pub variants: ItemVariants,
}

/// One titled grid of an Image Search's items (`action-tree.md`):
/// a tag filter's items, or the whole set it will search.
#[derive(Clone, Debug)]
pub struct TargetGroup {
    pub title: String,
    pub tint: TargetTint,
    pub cells: Vec<(ItemRef, TargetCell)>,
    /// The references that no item answers, a `{variable}` among them:
    /// they have no icon.
    pub others: Vec<ItemRef>,
}

impl TargetTint {
    /// How `filter` tints the items with its tag.
    pub fn of(filter: &sqyre_domain::TagFilter) -> Self {
        if filter.is_include() {
            Self::Include
        } else {
            Self::Exclude
        }
    }

    /// The sign before a tag tinted so.
    pub(crate) fn sign(self) -> &'static str {
        match self {
            Self::Include => "+",
            Self::Exclude => "\u{2212}",
            Self::None => "",
        }
    }

    /// The colours of what is tinted so (`action-tree.md`).
    pub(crate) fn colors(self, theme: &Theme) -> Option<TintColors> {
        let palette = theme.palette();
        let (line, wash) = match self {
            Self::Include => (palette.run_start, palette.run_start_tint),
            Self::Exclude => (palette.run_stop, palette.run_stop_tint),
            Self::None => return None,
        };
        Some(TintColors { line, wash })
    }
}

/// A tint's own colour, and its wash behind a group.
pub(crate) struct TintColors {
    pub line: Color,
    pub wash: Color,
}

/// The grid rows one tooltip group shows before it says how many
/// more there are: a tooltip cannot scroll.
const TIP_ROWS: usize = 3;

/// How many `cell`-wide columns fit in `width`, at least one.
pub(crate) fn columns(width: f32, cell: f32, gap: f32) -> usize {
    // The slack keeps a cell sized to fill the row from rounding out of it.
    (((width + gap) / (cell + gap) + 0.01).floor() as usize).max(1)
}

/// How many item cells stand on a row of a grid as wide as `ui`.
pub(crate) fn cell_columns(ui: &egui::Ui) -> usize {
    let side = sqyre_theme::Size::GridCell.points();
    columns(ui.available_width(), side, ui.spacing().item_spacing.x)
}

/// Cells that stand together in a grid, starting a row of their own.
#[derive(Clone, Copy)]
pub(crate) struct Section {
    /// How many cells it holds.
    pub(crate) len: usize,
    /// How many of them stand on a row.
    pub(crate) columns: usize,
}

/// The cell an arrow key pressed now goes to from `current` in a grid of
/// `len` in `sections` (`lists.md`): ↑ / ↓, taken as `rows`, as
/// [`row_step`]; ← / → the one before or after, wrapping at the ends. From
/// none, the first.
pub(crate) fn arrow_step(
    ui: &egui::Ui,
    current: Option<usize>,
    rows: Option<i32>,
    sections: impl IntoIterator<Item = Section>,
    len: usize,
) -> Option<usize> {
    let pressed = |key| ui.input_mut(|i| crate::view::take_key(&mut i.events, key));
    let step = i32::from(pressed(egui::Key::ArrowRight)) - i32::from(pressed(egui::Key::ArrowLeft));
    match (current, rows, step) {
        (_, None, 0) => None,
        (None, _, _) => Some(0),
        (Some(_), None, step) => super::list::stepped(current, step, len),
        (Some(current), Some(rows), _) => Some(row_step(current, sections, rows)),
    }
}

/// The cell ↑ / ↓ (`rows` of ∓1) reaches from `current`: the same
/// column, wrapping within it. Each of `sections` starts a row of its own;
/// a grid with none is one section. A cell alone on its rows is in every
/// column, and leads on into the first.
fn row_step(current: usize, sections: impl IntoIterator<Item = Section>, rows: i32) -> usize {
    let sections = sections.into_iter();
    let places = sections.flat_map(|of| (0..of.len).map(move |at| (at % of.columns, of.columns)));
    let columns: Vec<Option<usize>> = places
        .map(|(column, of)| (of > 1).then_some(column))
        .collect();
    let of = columns.get(current).copied().flatten().unwrap_or(0);
    let same = |index: &usize| columns[*index].is_none_or(|column| column == of);
    let column: Vec<usize> = (0..columns.len()).filter(same).collect();
    let row = column.iter().position(|index| *index == current);
    let next = row.and_then(|row| super::list::stepped(Some(row), rows, column.len()));
    next.map_or(current, |row| column[row])
}

/// Which of `count` variants of `name` shows at `seconds`: each in
/// turn, one a second. Items start at different variants, so a grid
/// does not show every Original at once.
fn variant_at(seconds: f64, name: &str, count: usize) -> usize {
    let start: usize = name.bytes().map(usize::from).sum();
    (start + seconds.max(0.0) as usize) % count
}

/// Paint the box of a cell of a grid as `visuals` has it, framed by
/// `stroke`.
pub(crate) fn paint_cell_box(
    pen: &Pen<'_>,
    rect: egui::Rect,
    visuals: &egui::style::WidgetVisuals,
    stroke: egui::Stroke,
) {
    pen.rect(
        rect,
        Points::from(Radius::Md),
        visuals.weak_bg_fill,
        stroke,
        egui::StrokeKind::Inside,
    );
}

/// Every one of `images` that decodes as an item icon.
pub(crate) fn decoded_item_icons<'a>(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    images: impl IntoIterator<Item = &'a Arc<[u8]>>,
) -> Vec<egui::TextureHandle> {
    images
        .into_iter()
        .filter_map(|bytes| textures.bytes(ui.ctx(), "item-icon", bytes))
        .collect()
}

/// The first of `images` that decodes as an item icon.
pub(crate) fn decoded_item_icon<'a>(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    images: impl IntoIterator<Item = &'a Arc<[u8]>>,
) -> Option<egui::TextureHandle> {
    decoded_item_icons(ui, textures, images).into_iter().next()
}

/// What stands for a program, item or icon variant with no saved image.
#[derive(Clone, Copy)]
pub(crate) enum ShownIcon {
    Texture(egui::TextureId),
    ProgramsGlyph,
}

/// The decoded image, or the Programs glyph for a program and the shield
/// for anything else (`lists.md`).
pub(crate) fn shown_icon<'a>(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    images: impl IntoIterator<Item = &'a Arc<[u8]>>,
    saved_icon: Option<&[u8]>,
    program: bool,
) -> ShownIcon {
    let decoded = decoded_item_icon(ui, textures, images).map(|tex| tex.id());
    let decoded =
        decoded.or_else(|| saved_icon.and_then(|bytes| textures.saved_icon(ui.ctx(), bytes)));
    fallback_icon(ui, textures, theme, decoded, program)
}

/// `decoded`, or the Programs glyph / shield when there is none.
pub(crate) fn fallback_icon(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    decoded: Option<egui::TextureId>,
    program: bool,
) -> ShownIcon {
    match decoded {
        Some(tex) => ShownIcon::Texture(tex),
        None if program => ShownIcon::ProgramsGlyph,
        None => {
            ShownIcon::Texture(item_icon_or_shield(ui, textures, theme, std::iter::empty()).id())
        }
    }
}

/// Paint `shown` into `rect`.
pub(crate) fn paint_shown_icon(ui: &egui::Ui, shown: ShownIcon, rect: egui::Rect) {
    match shown {
        ShownIcon::Texture(tex) => super::icon::paint_texture_icon(ui, tex, rect),
        ShownIcon::ProgramsGlyph => super::icon::paint_programs_glyph(ui, rect),
    }
}

/// `shown` as a row lead. `tex` holds the texture when `shown` is one.
fn shown_lead<'a>(shown: ShownIcon, tex: &'a Option<egui::TextureId>) -> super::list::RowLead<'a> {
    match shown {
        ShownIcon::Texture(_) => super::list::RowLead::Textures(tex.as_slice()),
        ShownIcon::ProgramsGlyph => super::list::RowLead::Painted(Box::new(|ui, rect| {
            super::icon::paint_programs_glyph(ui, rect);
        })),
    }
}

/// The texture of `shown`, if it is one.
fn shown_texture(shown: ShownIcon) -> Option<egui::TextureId> {
    match shown {
        ShownIcon::Texture(tex) => Some(tex),
        ShownIcon::ProgramsGlyph => None,
    }
}

/// `shown` held so a row can lead with it.
pub(crate) struct ShownLead {
    shown: ShownIcon,
    tex: Option<egui::TextureId>,
}

impl ShownLead {
    /// Hold `shown` for [`Self::lead`].
    pub(crate) fn of(shown: ShownIcon) -> Self {
        Self {
            tex: shown_texture(shown),
            shown,
        }
    }

    /// `shown` as a row lead.
    pub(crate) fn lead(&self) -> super::list::RowLead<'_> {
        shown_lead(self.shown, &self.tex)
    }
}

/// That icon, or the brand shield when none of `images` decodes.
pub(crate) fn item_icon_or_shield<'a>(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    images: impl IntoIterator<Item = &'a Arc<[u8]>>,
) -> egui::TextureHandle {
    decoded_item_icon(ui, textures, images)
        .unwrap_or_else(|| super::button::brand_texture(ui, textures, theme, false))
}

/// Paint one cell over `response`'s rect: the variant whose turn it is,
/// the Programs glyph for a program with none, or the brand shield.
pub(crate) fn paint_cell(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    response: &egui::Response,
    cell: &TargetCell,
    selected: bool,
    program: bool,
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
    let stroke = match tint.colors(theme) {
        Some(tint) => pen.stroke(Points::from(Line::Mark), to_egui_color(tint.line)),
        None => visuals.bg_stroke,
    };
    paint_cell_box(&pen, rect, &visuals, stroke);
    let inner = rect.shrink(ui.spacing().button_padding.x);
    if variants.len() > 1 {
        crate::Repaint::At(Duration::from_secs(1)).apply(ui.ctx());
    }
    let start = match variants.len() {
        0 => 0,
        count => variant_at(ui.input(|i| i.time), name, count),
    };
    let shown = decoded_item_icon(
        ui,
        textures,
        variants[start..].iter().chain(&variants[..start]),
    );
    // A program with no icon shows the Programs glyph; an item or variant
    // shows the brand shield. Neither draws the name.
    if shown.is_none() && program {
        super::icon::paint_programs_glyph(ui, inner);
        return;
    }
    let tex = shown
        .clone()
        .unwrap_or_else(|| item_icon_or_shield(ui, textures, theme, std::iter::empty()));
    let [w, h] = tex.resolution().map(|side| side as f32);
    let scale = super::image_view::fit_scale(w, h, inner.width(), inner.height());
    let image = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h) * scale);
    let edge = ImageKind::Icon.edge();
    super::image_view::paint_backed_image(&pen, textures, theme, image, tex.id(), edge);
    if shown.is_some() {
        super::image_view::paint_border(&pen, textures, theme, edge, rect, image);
    }
}

/// The image tooltip of a display: `name` when the thing is `icon_only`
/// and the place tip does not already show it, then the images.
pub(crate) fn named_image_tip(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    anchor: &egui::Response,
    (icon_only, name): (bool, &str),
    images: &[Arc<[u8]>],
    kind: ImageKind,
) {
    let name = icon_only.then_some(name);
    image_tip(ui, textures, theme, anchor, name, images, kind);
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
    let shown = decoded_item_icons(ui, textures, images.iter());
    if name.is_none() && shown.is_empty() {
        return;
    }
    crate::surface::Surface::tooltip(anchor).show(ui, |ui| {
        if let Some(name) = name {
            ui.label(name);
        }
        let max = kind.hover_share(ui, shown.len());
        for tex in &shown {
            super::image_view::saved_image_row(ui, textures, theme, tex, max, kind.edge());
        }
    });
}

/// What the cells of a grid with row menus did.
#[derive(Default)]
pub(crate) struct GridDid {
    /// The cell clicked.
    pub(crate) picked: Option<usize>,
    /// One of them holds the keyboard.
    pub(crate) focused: bool,
}

impl GridDid {
    /// The cell to select now, of `len` in `sections`: the one clicked,
    /// else the one an arrow key goes to, `rows` of them up or down.
    pub(crate) fn next(
        self,
        ui: &egui::Ui,
        selected: Option<usize>,
        rows: Option<i32>,
        sections: impl IntoIterator<Item = Section>,
        len: usize,
    ) -> Option<usize> {
        if self.picked.is_some() || !self.focused {
            return self.picked;
        }
        arrow_step(ui, selected, rows, sections, len)
    }

    /// [`Self::next`] in a grid that lays out all its cells, which takes
    /// ↑ / ↓ itself while one of them holds the keyboard.
    pub(crate) fn next_by_keys(
        self,
        ui: &egui::Ui,
        selected: Option<usize>,
        sections: impl IntoIterator<Item = Section>,
        len: usize,
    ) -> Option<usize> {
        let rows = self.focused.then(|| super::list::take_arrow(ui)).flatten();
        self.next(ui, selected, rows, sections, len)
    }
}

/// The cells `shown`, on one row, of a grid of entities of `kind`: each
/// with its path and what it shows, its name and images in its tooltip,
/// and its row menu. A menu pick emits `Run(path, command)`.
pub(crate) fn menu_cells<'p>(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    kind: EntityKind,
    shown: Range<usize>,
    selected: Option<usize>,
    cell: impl Fn(usize) -> (&'p Path, TargetCell),
) -> GridDid {
    let items = super::list::row_menu_items(kind);
    let image_kind = ImageKind::of(kind);
    let mut did = GridDid::default();
    crate::layout::centred_row(ui, |ui| {
        for index in shown {
            let (path, cell) = cell(index);
            let (_, rect) = ui.allocate_space(egui::Vec2::splat(Size::GridCell.points()));
            let id = ui.make_persistent_id((path, "cell"));
            let response = ui.interact(rect, id, egui::Sense::click());
            let (textures, theme) = (&mut *rest.textures, rest.theme);
            let is_selected = selected == Some(index);
            paint_cell(ui, textures, theme, &response, &cell, is_selected, false);
            let (name, images) = (Some(cell.name.as_str()), &cell.variants);
            image_tip(ui, textures, theme, &response, name, images, image_kind);
            let outcome = super::list::with_row_menu(ui, theme, path, &response, &items);
            if outcome.clicked {
                did.picked = Some(index);
            }
            if let Some(command) = outcome.command {
                rest.intents.push(Intent::Run(path.clone(), command));
            }
            did.focused |= outcome.focused;
        }
    });
    did
}

/// `options` as a grid of cells, those `selected` lit: the index of the
/// one clicked. `shown` is told of each cell.
pub(crate) fn option_grid<'o>(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    options: impl Iterator<Item = &'o RefOption>,
    selected: impl Fn(&RefOption) -> bool,
    mut shown: impl FnMut(&egui::Ui, usize, &egui::Response),
) -> Option<usize> {
    let mut picked = None;
    crate::layout::centred_wrapped_row(ui, |ui| {
        for (index, option) in options.enumerate() {
            let side = egui::Vec2::splat(Size::GridCell.points());
            let (_, response) = ui.allocate_exact_size(side, egui::Sense::click());
            let cell = TargetCell {
                name: option.label.clone(),
                tint: TargetTint::None,
                variants: option.shown_images(),
            };
            paint_cell(
                ui,
                textures,
                theme,
                &response,
                &cell,
                selected(option),
                option.program,
            );
            image_tip(
                ui,
                textures,
                theme,
                &response,
                Some(&cell.name),
                &cell.variants,
                option.image_kind,
            );
            shown(ui, index, &response);
            if response.clicked() {
                picked = Some(index);
            }
        }
    });
    picked
}

/// One group: its tinted title and count, its cells, then a chip for
/// each of its others; a tag's in a card of its tint. In a form, `picked`
/// are the field's own items: the one whose menu removes it is returned. A
/// tooltip has none, and smaller cells.
pub(crate) fn target_group(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    group: &TargetGroup,
    known: &sqyre_domain::KnownVariableNames,
    picked: Option<&[ItemRef]>,
) -> Option<ItemRef> {
    let mut removed = None;
    let mut contents = |ui: &mut egui::Ui| {
        removed = group_contents(ui, textures, theme, group, known, picked);
    };
    match group.tint.colors(theme) {
        Some(tint) => super::card::tinted_card(ui, tint.wash, tint.line, contents),
        None => contents(ui),
    }
    removed
}

/// The menu of `held`, the `target` a field holds as `group` shows it:
/// whether its Remove was picked (`fields.md`).
fn remove_menu(
    ui: &mut egui::Ui,
    theme: &Theme,
    group: &TargetGroup,
    target: &ItemRef,
    held: &egui::Response,
) -> bool {
    // An item can stand in several groups at once.
    let place = (group.tint.sign(), &group.title, target.to_wire());
    let id = ui.make_persistent_id(("held-item", place));
    let items = [super::list::MenuItem::remove(())];
    super::list::row_menu(ui, theme, id, held, held.has_focus(), &items).is_some()
}

fn group_contents(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    group: &TargetGroup,
    known: &sqyre_domain::KnownVariableNames,
    picked: Option<&[ItemRef]>,
) -> Option<ItemRef> {
    let mut removed = None;
    let total = group.cells.len();
    let count = total + group.others.len();
    let title = format!("{}{}", group.tint.sign(), group.title);
    crate::layout::centred_row(ui, |ui| {
        let shown = egui::RichText::new(&title);
        let response = ui.label(match group.tint.colors(theme) {
            Some(tint) => shown.color(to_egui_color(tint.line)),
            None => shown,
        });
        let bubble = super::count::CountBubble::new(ui, theme, count);
        super::labeled(&response, egui::Role::Label, true, &bubble.name(&title));
        bubble.on_name(ui, &response);
    });
    // A tooltip has its own width and cannot scroll; a form has both.
    let (width, rows, side) = match picked {
        None => (ui.spacing().tooltip_width, TIP_ROWS, Size::TipCell),
        Some(_) => (ui.available_width(), usize::MAX, Size::GridCell),
    };
    let side = side.points();
    let cols = columns(width, side, ui.spacing().item_spacing.x);
    let shown = total.min(cols.saturating_mul(rows));
    for row in group.cells[..shown].chunks(cols) {
        crate::layout::centred_row(ui, |ui| {
            for (target, cell) in row {
                let own = picked.is_some_and(|picked| picked.contains(target));
                let sense = if own {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                };
                let (_, response) = ui.allocate_exact_size(egui::Vec2::splat(side), sense);
                paint_cell(ui, textures, theme, &response, cell, false, false);
                if picked.is_some() {
                    let (name, icon) = (Some(cell.name.as_str()), ImageKind::Icon);
                    image_tip(ui, textures, theme, &response, name, &cell.variants, icon);
                }
                if own && remove_menu(ui, theme, group, target, &response) {
                    removed = Some(target.clone());
                }
            }
        });
    }
    if shown < total {
        ui.label(format!("+{} more", total - shown));
    }
    if !group.others.is_empty() {
        crate::layout::centred_wrapped_row(ui, |ui| {
            for target in &group.others {
                let wire = target.to_wire();
                let (text, known) = match target {
                    ItemRef::Var(name) => (
                        name.as_str(),
                        sqyre_domain::is_known_variable(known, name.key()),
                    ),
                    ItemRef::Item(_) | ItemRef::Malformed(_) => (wire.as_str(), false),
                };
                let fill = super::pill::chip_fill(theme, known);
                if picked.is_none() {
                    super::pill::Pill::new(text, fill).show(ui, theme);
                    continue;
                }
                let chip = super::pill::pressable_pill(ui, theme, text, fill, &wire);
                if remove_menu(ui, theme, group, target, &chip) {
                    removed = Some(target.clone());
                }
            }
        });
    }
    removed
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
        let one = |current, len, rows| row_step(current, [Section { len, columns: 3 }], rows);
        // 0 1 2 / 3 4 5 / 6
        assert_eq!(one(1, 7, 1), 4);
        assert_eq!(one(4, 7, 1), 1, "the short column wraps early");
        assert_eq!(one(0, 7, -1), 6);
        assert_eq!(one(6, 7, 1), 0);
        assert_eq!(one(1, 2, 1), 1, "one row has nowhere to go");
        assert_eq!(stepped(Some(6), 1, 7), Some(0));
        assert_eq!(stepped(Some(0), -1, 7), Some(6));
    }

    #[test]
    fn grid_keys_stay_in_the_column_across_sections() {
        // 0 1 2 / 3 | 4 | 5 6 7
        let sections = [4, 1, 3].map(|len| Section { len, columns: 3 });
        let step = |current, rows| row_step(current, sections, rows);
        assert_eq!([step(0, 1), step(3, 1), step(4, 1)], [3, 4, 5]);
        assert_eq!(step(1, 1), 6, "past the rows too short for the column");
        assert_eq!(step(6, -1), 1, "and back");
        assert_eq!([step(5, 1), step(0, -1)], [0, 5], "around the ends");
    }

    #[test]
    fn a_cell_across_the_grid_is_in_every_column() {
        // 0 1 2 / 3 | 4 | 5
        let sections = [(4, 3), (2, 1)].map(|(len, columns)| Section { len, columns });
        let step = |current, rows| row_step(current, sections, rows);
        assert_eq!([step(2, 1), step(3, 1), step(4, 1)], [4, 4, 5]);
        assert_eq!([step(5, 1), step(4, -1), step(1, -1)], [0, 3, 5]);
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
            paint_cell(
                ui,
                &mut textures,
                &Theme::brand(),
                &response,
                &cell,
                false,
                false,
            );
            shield = Some(
                super::super::button::brand_texture(ui, &mut textures, &Theme::brand(), false).id(),
            );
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
