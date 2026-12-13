//! Choice and reference pickers: a button naming the current value
//! opening the Popup surface's menu of choices. Option lists come
//! from the enum's `ALL` table or the app's reference options, never
//! from call-site literals.

use crate::surface;
use crate::view::RefOption;

/// One choice in a combo/picker menu.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    /// The wire word written back when picked.
    pub wire: &'static str,
    /// The label shown in the menu and on the closed button.
    pub label: &'static str,
}

/// A choice button showing `current_label` opening its menu.
/// Returns the picked choice's wire word, if one was picked.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn combo(
    ui: &mut egui::Ui,
    label: &str,
    current_label: &str,
    choices: &[Choice],
) -> Option<&'static str> {
    let button_text = if current_label.is_empty() {
        "Not set".to_string()
    } else {
        current_label.to_string()
    };
    let response = ui.add(egui::Button::new(button_text));
    super::labeled(&response, egui::WidgetType::ComboBox, true, label);
    let id = ui.make_persistent_id(("sqyre-next-combo", label));
    let mut picked = None;
    surface::Surface::menu(id, &response).show(ui, |ui| {
        for choice in choices {
            let row = ui.add(egui::Button::new(choice.label));
            if row.clicked() {
                picked = Some(choice.wire);
                surface::close_popups(ui.ctx());
            }
        }
    });
    picked
}

/// A reference field's entry: a text editor for the wire text beside
/// the picker button that names the current reference. The editor is
/// bounded by the button's measured width, so the row can never be
/// wider than the panel it sits in (an overflowing row grows the
/// panel past its max, and egui then clips the row's left edge).
/// Returns whether the text changed (typed or picked).
pub(crate) fn ref_entry(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    options: &[RefOption],
) -> bool {
    let reserve = super::bare_icon_width(ui);
    let mut changed = super::singleline_bounded(ui, label, value, reserve);
    if let Some(wire) = picker_slot(ui, label, options) {
        *value = wire;
        changed = true;
    }
    changed
}

/// The picker as a bare trailing icon slot beside a text editor:
/// a magnifier button (named `label`, its hover tip) opening the
/// options menu — the value itself stays in the editor. Returns the
/// picked wire text.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn picker_slot(ui: &mut egui::Ui, label: &str, options: &[RefOption]) -> Option<String> {
    let anchor = super::icon_only_response(
        ui,
        &super::icon::ButtonIcon::Glyph(super::icon::glyph::MAGNIFYING_GLASS),
        label,
        true,
    );
    let id = ui.make_persistent_id(("sqyre-next-picker-slot", label));
    let mut picked = None;
    surface::Surface::menu(id, &anchor).show(ui, |ui| {
        for option in options {
            let row = ui.add(egui::Button::new(option.label.clone()));
            if row.clicked() {
                picked = Some(option.wire.clone());
                surface::close_popups(ui.ctx());
            }
        }
    });
    picked
}

/// The text the picker button shows for `current`.
pub(crate) fn picker_button_text(current: &str) -> String {
    if current.is_empty() {
        "Not set".to_string()
    } else {
        current.to_string()
    }
}

/// A reference picker entry: a button naming the current reference
/// (or "Not set") opening its options. Returns the picked wire text.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn picker(
    ui: &mut egui::Ui,
    label: &str,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    let response = ui.add(egui::Button::new(picker_button_text(current)));
    super::labeled(&response, egui::WidgetType::ComboBox, true, label);
    let id = ui.make_persistent_id(("sqyre-next-picker", label));
    let mut picked = None;
    surface::Surface::menu(id, &response).show(ui, |ui| {
        for option in options {
            let row = ui.add(egui::Button::new(option.label.clone()));
            if row.clicked() {
                picked = Some(option.wire.clone());
                surface::close_popups(ui.ctx());
            }
        }
    });
    picked
}
