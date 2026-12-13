//! Leaf controls, private to this module: one widget per field kind,
//! each returning through the walk's vocabulary, never raw egui
//! values. Raw egui widget constructors appear only here (and in
//! `layout/`/`surface/`), under reasoned clippy expects the
//! architecture test permits in these directories.

pub mod button;
pub mod checkbox;
pub mod combo;
pub mod icon;
pub mod list;
pub mod num_entry;
pub mod text_edit;
pub mod tree;

pub(crate) use button::{button, button_enabled, icon_button, icon_button_enabled, text_button};
pub(crate) use checkbox::checkbox;
pub use combo::Choice;
pub(crate) use combo::{combo, picker, picker_button_text, ref_entry};
pub(crate) use num_entry::{
    bounded_f64, bounded_i64, bounded_optional_f64, bounded_optional_u32, unbounded_f64,
    unbounded_i64,
};
pub(crate) use text_edit::{singleline, singleline_bounded};

/// The width a plain [`button`](button::button) showing `text` will
/// take, measured from the button's own font, padding and stroke.
/// Rows that put a button after a text editor bound the editor by
/// this, so the row cannot overflow its panel.
pub(crate) fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let spacing = ui.spacing();
    let text_width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                text.to_string(),
                egui::FontId::default(),
                egui::Color32::WHITE,
            )
            .rect
            .width()
    });
    let stroke = ui.style().visuals.widgets.noninteractive.bg_stroke.width;
    text_width + spacing.button_padding.x * 2.0 + stroke * 2.0 + spacing.item_spacing.x
}

/// Name a widget for assistive tech (its AccessKit label).
pub(crate) fn labeled(response: &egui::Response, ty: egui::WidgetType, enabled: bool, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(ty, enabled, label));
}

/// Name a toggle widget for assistive tech.
pub(crate) fn selected(
    response: &egui::Response,
    ty: egui::WidgetType,
    enabled: bool,
    is_selected: bool,
    label: &str,
) {
    response.widget_info(|| egui::WidgetInfo::selected(ty, enabled, is_selected, label));
}
pub(crate) use tree::tree_view;
