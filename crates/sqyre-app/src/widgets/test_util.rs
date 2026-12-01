//! Shared egui_kittest helpers for widget unit tests.

use eframe::egui;

/// Primary/secondary click at `at` with a short settle so AccessKit nodes update.
pub(crate) fn pointer_click<T: 'static>(
    harness: &mut egui_kittest::Harness<'_, T>,
    at: egui::Pos2,
    button: egui::PointerButton,
) {
    harness.hover_at(at);
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    harness.run_steps(2);
}
