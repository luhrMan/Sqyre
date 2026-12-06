//! Settings-mode shell: section nav left, body middle, no right panel.

use eframe::egui;

use crate::SqyreApp;

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
    app.settings_ui.open = true;
    app.settings_ui.paint_nav(ui);
}

pub fn right_panel() -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    sqyre_ui::layout::PanelSlots::middle(|_ui: &mut egui::Ui, _app: &mut SqyreApp| {})
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    app.settings_ui.paint_body(
        ui,
        &ctx,
        &mut crate::settings::SettingsData {
            db: &mut app.workspace.db,
            macros: &mut app.workspace.macros,
            catalog: &mut app.workspace.catalog,
        },
        &mut app.update,
        &app.run_session.macro_hotkeys,
    );
    if !app.settings_ui.open {
        app.shell.navigate_to(super::Page::MacroPage);
    }
}
