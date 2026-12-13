//! The one button: text, and text-or-icon with a disabled reason.

/// A text button; `true` when clicked this frame.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(label)).clicked()
}

/// A text button with an enabled state; when disabled, `tip` explains
/// why on hover.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn button_enabled(ui: &mut egui::Ui, label: &str, enabled: bool, tip: &str) -> bool {
    let response = ui.add_enabled(enabled, egui::Button::new(label));
    if !enabled && !tip.is_empty() {
        response.clone().on_disabled_hover_text(tip);
    }
    response.clicked()
}
