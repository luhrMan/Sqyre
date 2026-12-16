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
pub mod heading;
pub mod icon;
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

pub(crate) use button::{
    button, button_danger, button_enabled, button_response, icon_button, icon_button_enabled,
    icon_image_response, icon_only_response, tab_button,
};
pub(crate) use checkbox::checkbox;
pub use combo::Choice;
pub(crate) use combo::{at_completion_menu, combo, picker, picker_slot, var_completion_menu};
pub(crate) use num_entry::{
    bounded_f64, bounded_i64, bounded_optional_f64, bounded_optional_u32, unbounded_f64,
    unbounded_i64,
};
pub(crate) use text_edit::{
    multiline, multiline_view, multiline_with_at_completion, singleline, singleline_bounded,
    singleline_bounded_hinted_response, singleline_bounded_tinted,
    singleline_bounded_with_var_completion, singleline_hinted_response, singleline_response,
    singleline_with_var_completion,
};

/// The width a bare icon-only button takes (icon box plus button
/// padding and the gap before it), for bounding the text editor
/// beside it.
pub(crate) fn bare_icon_width(ui: &egui::Ui) -> f32 {
    let spacing = ui.spacing();
    sqyre_next_theme::Size::Icon.points() + spacing.button_padding.x * 2.0 + spacing.item_spacing.x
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
