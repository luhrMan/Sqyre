//! Leaf controls, private to this module: one widget per field kind,
//! each returning through the walk's vocabulary, never raw egui
//! values. Raw egui widget constructors appear only here (and in
//! `layout/`/`surface/`), under reasoned clippy expects the
//! architecture test permits in these directories.

pub(crate) mod action_types;
pub mod button;
pub(crate) mod card;
pub mod checkbox;
pub(crate) mod color;
pub mod combo;
pub mod coord;
pub(crate) mod count;
pub mod described;
pub mod drawn;
pub mod elide;
pub(crate) mod emoji_picker;
pub mod field_glyph;
pub mod heading;
pub mod icon;
pub mod icon_grid;
pub mod image_view;
pub mod list;
pub mod mask;
pub mod match_check;
pub(crate) mod multiline;
pub(crate) mod names;
pub mod num_entry;
pub mod palette;
pub(crate) mod path_picture;
pub mod pill;
pub(crate) mod place_tip;
pub(crate) mod problem_mark;
pub mod spinner;
pub(crate) mod stripe;
pub(crate) mod temp;
pub mod text_edit;
pub mod texture;
pub mod title;
pub mod tree;
pub(crate) mod yaml;

pub use button::ButtonKind;
pub(crate) use button::{
    brand_button, icon_button, icon_button_enabled, icon_button_kind, icon_button_tipped,
    icon_response, on_color, record_button, run_button, save_button, switch_response, tab_button,
    toggle_response, RowIcon,
};
pub(crate) use checkbox::{checkbox, checkbox_response};
pub(crate) use color::color_slot;
pub(crate) use combo::{
    filter_tag_start, grid_picker, keep_width, picker, picker_button, picker_frameless,
    picker_slot, searched_rows, tag_completion_menu, variable_options, AddBy, AddOption, Asked,
    Offered, Searched, Several, Value,
};
pub(crate) use emoji_picker::emoji_button;
pub(crate) use multiline::{multiline, multiline_view, multiline_with_at_completion};
pub(crate) use multiline::{LineMark, LineMarks};
pub(crate) use num_entry::{number, number_reserving, number_width, optional};
pub(crate) use text_edit::{
    list_entry, name_entry, singleline_bounded_frameless_response,
    singleline_bounded_frameless_with_var_completion, singleline_frameless_hinted_response,
    singleline_response, Offers, Variables,
};
pub(crate) use yaml::yaml_edit;

/// Space that pushes the next `buttons` icon buttons to the row's right
/// end; none in a row with no room to spare.
pub(crate) fn space_before_last(ui: &mut egui::Ui, buttons: usize) {
    let taken = bare_icon_width(ui) * buttons as f32 - ui.spacing().item_spacing.x;
    let spare = ui.available_width() - taken;
    ui.add_space(spare.max(0.0));
}

/// The width a bare icon-only button takes (its box and the gap
/// before it), for bounding the text editor
/// beside it.
pub(crate) fn bare_icon_width(ui: &egui::Ui) -> f32 {
    button::icon_button_size(ui).x + ui.spacing().item_spacing.x
}

/// Painted text with no widget node of its own, where what stands
/// beside it already carries the accessible name, so a screen
/// reader hears it once. Allocated at its measured size, painted at body size.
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
/// ([`text_edit::singleline_bounded_frameless_response`]); the frame owns
/// the fill, stroke and padding.
///
/// The pair fills an allocation of its own: the container's available
/// width capped at the theme's widest editor plus its icon slot. What stands
/// inside is bounded by that stable allocation, never
/// by the container alone, so an auto-sized window, popup or modal feeds
/// nothing back frame after frame.
pub(crate) fn pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_frame_with(ui, theme, 1, contents)
}

/// A [`pair_frame`] with room for `buttons` icon buttons.
pub(crate) fn pair_frame_with<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    buttons: usize,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let width = ui.available_width().min(pair_cap(ui, buttons));
    allocate_pair(ui, width, |ui| pair_frame_inner(ui, theme, contents))
}

/// A form field's pair, `width` wide with its mark (`layout.md`): the
/// editor and its trailing icon buttons. Its problem mark stands
/// after the frame, in the same row. The nesting is the same with
/// and without a mark: a field that gains one while it is typed in
/// keeps the keyboard.
pub(crate) fn form_pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    width: f32,
    mark: Option<&crate::ProblemMark>,
    intents: &mut Vec<crate::Intent>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mark_width = problem_mark::problem_mark_width(ui, mark);
    let width = width.max(0.0);
    let height = pair_height(ui);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(width, height), row, |ui| {
        let pair = egui::vec2((width - mark_width).max(0.0), height);
        let shown = ui
            .allocate_ui_with_layout(pair, egui::Layout::top_down(egui::Align::Min), |ui| {
                allocate_pair(ui, pair.x, |ui| pair_frame_inner(ui, theme, contents))
            })
            .inner
            .inner;
        if let Some(mark) = mark {
            problem_mark::problem_mark(ui, theme, mark, intents);
        }
        shown
    })
    .inner
}

/// The widest a pair with `buttons` icon buttons gets.
pub(crate) fn pair_cap(ui: &egui::Ui, buttons: usize) -> f32 {
    pair_width(ui, ui.spacing().text_edit_width, buttons)
}

/// One key of a keys field (`fields.md`): its name as plain text
/// and its remove button in one bordered pair, only as wide as
/// they are, so several share a row. `label` names the key's place
/// in the field. Returns whether its remove was clicked.
pub(crate) fn key_pair(
    ui: &mut egui::Ui,
    rest: &crate::view::Rest<'_>,
    label: &str,
    key: &str,
) -> bool {
    let theme = rest.theme;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = drawn::Measured::text(ui, key, font, ui.visuals().text_color());
    let edge = theme.space(sqyre_theme::Space::Sm) + sqyre_theme::Line::Hairline.width();
    let width = text.width().get() + bare_icon_width(ui) + edge * 2.0;
    allocate_pair(ui, width, |ui| {
        pair_frame_inner(ui, theme, |ui| {
            crate::layout::centred_row(ui, |ui| {
                // As bright as any other field's value.
                let value = ui.visuals().widgets.inactive.text_color();
                ui.visuals_mut().override_text_color = Some(value);
                let name = painted_text(ui, key);
                labeled(&name, egui::Role::Label, true, &format!("{label}: {key}"));
                rest.field_tip(ui, &name);
                icon_button_kind(
                    ui,
                    &icon::ActionIconSpec::Glyph(icon::glyph::TRASH),
                    &format!("Remove {label}"),
                    ButtonKind::Danger,
                    theme,
                    true,
                    "",
                )
            })
        })
    })
    .inner
}

/// How wide a form field's pair is around an editor `editor` wide and
/// `buttons` icon buttons beside it.
pub(crate) fn pair_width(ui: &egui::Ui, editor: f32, buttons: usize) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    let line = sqyre_theme::Line::Hairline.width();
    let icon = sqyre_theme::Size::Icon.points() + gap + line + gap;
    icon + editor + bare_icon_width(ui) * buttons as f32 + (gap + line) * 2.0
}

/// How much of a pair its leading icon and the separator take.
pub(crate) fn pair_lead_width(ui: &egui::Ui) -> f32 {
    pair_width(ui, 0.0, 0)
        - (ui.spacing().item_spacing.x + sqyre_theme::Line::Hairline.width()) * 2.0
}

/// How wide a checkbox with no words is.
pub(crate) fn toggle_width(ui: &egui::Ui) -> f32 {
    ui.spacing().icon_width + ui.spacing().button_padding.x * 2.0
}

/// How wide a button showing the widest of `labels` is.
pub(crate) fn choice_width<'a>(ui: &egui::Ui, labels: impl Iterator<Item = &'a str>) -> f32 {
    names::widest(ui, egui::TextStyle::Button, labels) + ui.spacing().button_padding.x * 2.0
}

/// How tall a pair is: a control and the frame's two lines. The
/// control brings its own padding, so the frame adds none above or
/// below it (`layout.md`).
pub(crate) fn pair_height(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y + sqyre_theme::Line::Hairline.width() * 2.0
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
        .inner_margin(egui::Margin::symmetric(
            theme.space(sqyre_theme::Space::Sm) as i8,
            theme.space(sqyre_theme::Space::None) as i8,
        ))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui)
        })
}

/// The line between two parts of a row (`layout.md`): a pair's
/// leading icon and its editor, or two groups of buttons. Drawn like
/// a pair's own frame at the control height, with the row's gap on
/// each side. Buttons stacked in a column have it across the column.
pub(crate) fn row_separator(ui: &mut egui::Ui, theme: &sqyre_theme::Theme) {
    let width = sqyre_theme::Line::Hairline.width();
    let stacked = ui.layout().main_dir().is_vertical();
    let size = if stacked {
        egui::vec2(button::icon_button_size(ui).x, width)
    } else {
        egui::vec2(width, ui.spacing().interact_size.y)
    };
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let pen = drawn::Pen::new(ui.painter());
    let stroke = pen.stroke(
        sqyre_theme::Line::Hairline.into(),
        crate::shell::to_egui_color(theme.palette().accent_line),
    );
    let line = if stacked {
        [rect.left_center(), rect.right_center()]
    } else {
        [rect.center_top(), rect.center_bottom()]
    };
    pen.segment(line, stroke);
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
