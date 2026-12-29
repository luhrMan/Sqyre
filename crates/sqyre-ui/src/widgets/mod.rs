//! Leaf controls, private to this module: one widget per field kind,
//! each returning through the walk's vocabulary, never raw egui
//! values. Raw egui widget constructors appear only here (and in
//! `layout/`/`surface/`), under reasoned clippy expects the
//! architecture test permits in these directories.

pub(crate) mod action_types;
pub mod button;
pub mod card;
pub mod checkbox;
pub(crate) mod color;
pub mod combo;
pub mod coord;
pub mod described;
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
pub(crate) mod names;
pub mod num_entry;
pub mod palette;
pub mod pill;
pub(crate) mod place_tip;
pub(crate) mod problem_mark;
pub mod spinner;
pub(crate) mod temp;
pub mod text_edit;
pub mod texture;
pub mod tree;

pub use button::ButtonKind;
pub(crate) use button::{
    brand_button, icon_button, icon_button_enabled, icon_button_kind, icon_button_tipped,
    icon_response, popup_button, record_button, run_button, save_button, tab_button, RowIcon,
};
pub(crate) use checkbox::checkbox;
pub(crate) use color::color_slot;
pub(crate) use combo::{
    at_completion_menu, filter_tag_start, grid_picker, name_completion_menu, picker,
    picker_frameless, picker_slot, searched_rows, var_completion_menu, AddOption, Searched,
};
pub(crate) use num_entry::{number, number_width, optional};
pub(crate) use text_edit::{
    list_entry, multiline, multiline_view, multiline_with_at_completion,
    singleline_bounded_frameless, singleline_bounded_frameless_entry,
    singleline_bounded_frameless_with_var_completion, singleline_frameless_hinted_response,
    singleline_response, Offers, Variables,
};

/// The width a bare icon-only button takes (its box and the gap
/// before it), for bounding the text editor
/// beside it.
pub(crate) fn bare_icon_width(ui: &egui::Ui) -> f32 {
    button::icon_button_size(ui).x + ui.spacing().item_spacing.x
}

/// What `row` shows, with room after it on the same line for the `buttons`
/// icon buttons that `end` shows.
pub(crate) fn before_buttons<R>(
    ui: &mut egui::Ui,
    buttons: usize,
    row: impl FnOnce(&mut egui::Ui) -> R,
    end: impl FnOnce(&mut egui::Ui),
) -> R {
    crate::layout::centred_row(ui, |ui| {
        let taken = bare_icon_width(ui) * buttons as f32;
        let size = egui::vec2(ui.available_width() - taken, ui.spacing().interact_size.y);
        let row = ui.allocate_ui(size, row);
        end(ui);
        row.inner
    })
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

/// The width a pair may take, up to `cap`: in a wrapping row what is left
/// of the line while a pair `least` wide fits there. Asked for all of
/// `cap`, egui would start a new line for a narrow pair too.
fn pair_room(ui: &egui::Ui, least: f32, cap: f32) -> f32 {
    let left = ui.available_size_before_wrap().x;
    let room = if left < least {
        ui.available_width()
    } else {
        left
    };
    room.min(cap)
}

/// A bordered pair (`layout.md`): an editor and its trailing icon
/// buttons inside one hairline frame, so the pair reads as one
/// control. The editor inside paints frameless
/// ([`text_edit::singleline_bounded_frameless`]); the frame owns
/// the fill, stroke and padding.
///
/// The pair is as wide as its contents, within an allocation of
/// its own: the container's available width capped at the theme's
/// widest editor plus its icon slots. An editor inside is bounded
/// by that stable allocation, never by the container alone, so an
/// auto-sized window, popup or modal feeds nothing back frame
/// after frame.
pub(crate) fn pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_frame_buttons(ui, theme, 1, contents)
}

/// A form field's pair: the field icon, the editor, and up to
/// two trailing icon buttons (`layout.md`). Its problem mark stands
/// after the frame, in the same row. The nesting is the same with
/// and without a mark: a field that gains one while it is typed in
/// keeps the keyboard.
pub(crate) fn form_pair_frame<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    mark: Option<&crate::ProblemMark>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mark_width = problem_mark::problem_mark_width(ui, mark);
    let cap = pair_cap(ui, FORM_PAIR_BUTTONS);
    // The form has put the field where its own pair fits
    // ([`crate::layout::FieldColumns::place`]): no pair is narrower than a
    // checkbox's.
    let least = pair_width(ui, toggle_width(ui), 0);
    let width = pair_room(ui, least, cap + mark_width);
    let height = pair_height(ui);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(width, height), row, |ui| {
        let pair = egui::vec2((width - mark_width).max(0.0), height);
        let shown = ui
            .allocate_ui_with_layout(pair, egui::Layout::top_down(egui::Align::Min), |ui| {
                pair_frame_buttons(ui, theme, FORM_PAIR_BUTTONS, contents)
            })
            .inner
            .inner;
        if let Some(mark) = mark {
            problem_mark::problem_mark(ui, theme, mark);
        }
        shown
    })
    .inner
}

/// The most icon buttons a form field's pair holds.
pub(crate) const FORM_PAIR_BUTTONS: usize = 2;

/// The widest a pair with `buttons` icon buttons gets.
pub(crate) fn pair_cap(ui: &egui::Ui, buttons: usize) -> f32 {
    pair_width(ui, ui.spacing().text_edit_width, buttons)
}

fn pair_frame_buttons<R>(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    buttons: usize,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    // A text box alone in its frame.
    let least = pair_width(ui, sqyre_theme::Size::EditorMin.points(), 0) - pair_lead_width(ui);
    let width = pair_room(ui, least, pair_cap(ui, buttons));
    allocate_pair(ui, width, |ui| pair_frame_inner(ui, theme, contents))
}

/// One key of a keys field (`fields.md`): its name as plain text
/// and its remove button in one bordered pair, only as wide as
/// they are, so several share a row. `label` names the key's place
/// in the field. Returns whether its remove was clicked.
pub(crate) fn key_pair(
    ui: &mut egui::Ui,
    theme: &sqyre_theme::Theme,
    label: &str,
    key: &str,
) -> bool {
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
            ui.set_min_width(crate::layout::fill_width(ui));
            contents(ui)
        })
}

/// The line between two parts of a row (`layout.md`): a pair's
/// leading icon and its editor, or two groups of buttons. Drawn like
/// a pair's own frame at the control height, with the row's gap on
/// each side.
pub(crate) fn row_separator(ui: &mut egui::Ui, theme: &sqyre_theme::Theme) {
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
