//! Leaf controls, private to this module: one widget per field kind,
//! each returning through the walk's vocabulary, never raw egui
//! values. Raw egui widget constructors appear only here (and in
//! `layout/`/`surface/`), under reasoned clippy expects the
//! architecture test permits in these directories.

pub mod button;
pub mod card;
pub mod checkbox;
pub mod combo;
pub mod coord;
pub mod drawn;
pub mod elide;
pub mod field_glyph;
pub mod heading;
pub mod icon;
pub mod icon_grid;
pub mod image_view;
pub mod list;
pub mod mask;
pub mod match_check;
pub mod num_entry;
pub mod palette;
pub mod pill;
pub mod spinner;
pub mod text_edit;
pub mod texture;
pub mod tree;

pub use button::ButtonKind;
pub(crate) use button::{
    brand_button, icon_button, icon_button_enabled, icon_button_kind, icon_button_tinted,
    icon_image_response, icon_only_response, tab_button,
};
pub(crate) use checkbox::checkbox;
pub use combo::Choice;
pub(crate) use combo::{
    at_completion_menu, combo, picker, picker_frameless, picker_slot, var_completion_menu,
};
pub(crate) use num_entry::{number, optional};
pub(crate) use text_edit::{
    multiline, multiline_view, multiline_with_at_completion, singleline,
    singleline_bounded_frameless, singleline_bounded_frameless_tinted,
    singleline_bounded_frameless_with_var_completion, singleline_frameless_hinted_response,
    singleline_response,
};

/// The width a bare icon-only button takes (icon box plus button
/// padding and the gap before it), for bounding the text editor
/// beside it.
pub(crate) fn bare_icon_width(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing();
    sqyre_theme::Size::Icon.points() + spacing.button_padding.x * 2.0 + spacing.item_spacing.x
}

/// Painted text with no widget node of its own: the visible
/// half of a header whose button half (a caret) already carries
/// the accessible name, so a screen reader hears the header
/// once. Allocated at its measured size, painted at body size.
pub(crate) fn painted_text(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = drawn::Pen::new(ui.painter()).layout_no_wrap(
        text.to_owned(),
        font,
        ui.visuals().text_color(),
    );
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    drawn::Pen::new(ui.painter()).galley(rect.min, galley, ui.visuals().text_color());
    response
}

/// A bordered pair (`layout.md`): an editor and its trailing icon
/// buttons inside one hairline frame, so the pair reads as one
/// control. The editor inside paints frameless
/// ([`text_edit::singleline_bounded_frameless`]); the frame owns
/// the fill, stroke and padding.
///
/// The pair allocates its own width — the container's available
/// width capped at the theme's widest editor plus its icon
/// slots — so the editor's width derives from this stable
/// allocation, never from the container alone. Inside an
/// auto-sized window, popup or modal there is no frame-after-
/// frame feedback: the pair is the same size every frame,
/// whatever the container does.
pub(crate) fn pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_frame_slots(ui, theme, 2.0, contents)
}

/// A form field's pair: the field icon, the editor, and up to
/// two trailing icon buttons (`layout.md`).
pub(crate) fn form_pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_frame_slots(ui, theme, 3.0, contents)
}

fn pair_frame_slots<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    slots: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let cap = ui.spacing().text_edit_width + bare_icon_width(ui) * slots;
    let width = ui.available_width().min(cap);
    allocate_pair(ui, width, |ui| pair_frame_inner(ui, theme, contents))
}

/// A pair sized to one short value so several can share a row
/// (each key of a keys field). Width is the measured text plus
/// the pair's pad and one icon slot, floored at the theme's
/// smallest editor plus that slot.
pub(crate) fn pair_frame_for_key<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    value: &str,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_w = drawn::Measured::text(ui, value, font, ui.visuals().text_color())
        .width()
        .get();
    let pad = theme.space(sqyre_theme::Space::Sm) * 2.0;
    let slot = bare_icon_width(ui);
    let width = (text_w + pad + slot).max(sqyre_theme::Size::EditorMin.points() + slot);
    allocate_pair(ui, width, |ui| pair_frame_inner(ui, theme, contents))
}

/// Allocate a pair at last frame's height so a row of pairs
/// requests each pair's real height (`layout.md`).
#[expect(
    clippy::disallowed_methods,
    reason = "pair height is layout memory, not app state"
)]
fn allocate_pair<R>(
    ui: &mut egui::Ui,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> egui::InnerResponse<R>,
) -> egui::InnerResponse<R> {
    let id = ui.next_auto_id().with("pair_frame_h");
    let known = ui.ctx().data(|d| d.get_temp::<f32>(id));
    let height = known.unwrap_or(ui.spacing().interact_size.y);
    let inner = ui.allocate_ui(egui::vec2(width, height), contents);
    ui.ctx()
        .data_mut(|d| d.insert_temp(id, inner.response.rect.height()));
    inner.inner
}

/// A wrapping row whose children share one vertical centre, so a
/// keys field's pairs stay on one centre instead of stepping down
/// as the row grows (`fields.md`).
pub(crate) fn keys_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    crate::layout::centred_wrapped_row(ui, add)
}

fn pair_frame_inner<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = theme.palette();
    egui::Frame::group(ui.style())
        .fill(crate::shell::to_egui_color(palette.control))
        .stroke(egui::Stroke::new(
            sqyre_theme::Line::Hairline.width(),
            crate::shell::to_egui_color(palette.accent_line),
        ))
        .corner_radius(egui::CornerRadius::same(
            sqyre_theme::Radius::Xs.points() as u8
        ))
        .inner_margin(egui::Margin::same(theme.space(sqyre_theme::Space::Sm) as i8))
        .show(ui, contents)
}

/// The line between a pair's leading icon and its editor
/// (`layout.md`), drawn like the pair's own frame at the control
/// height, with the row's gap on each side.
pub(crate) fn pair_separator(ui: &mut egui::Ui, theme: &sqyre_theme::Theme) {
    let width = sqyre_theme::Line::Hairline.width();
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let pen = drawn::Pen::new(ui.painter());
    let stroke = pen.stroke(
        sqyre_theme::Line::Hairline.into(),
        crate::shell::to_egui_color(theme.palette().accent_line),
    );
    pen.segment([rect.center_top(), rect.center_bottom()], stroke);
}

/// Name a widget for assistive tech (its AccessKit label).
pub(crate) fn labeled(response: &egui::Response, ty: egui::Role, enabled: bool, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(ty, enabled, label));
}

/// Name a toggle widget for assistive tech.
pub(crate) fn selected(
    response: &egui::Response,
    ty: egui::Role,
    enabled: bool,
    is_selected: bool,
    label: &str,
) {
    response.widget_info(|| egui::WidgetInfo::selected(ty, enabled, is_selected, label));
}
pub(crate) use tree::tree_view;
