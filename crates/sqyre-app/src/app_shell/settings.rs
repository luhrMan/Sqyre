//! Settings-mode shell: section nav left, body middle, no right panel.

use eframe::egui;

use crate::SqyreApp;

pub fn panels(app: &mut SqyreApp, ui: &mut egui::Ui, left_frac: f32) {
    app.settings_ui.open = true;
    super::show_left_synced(
        app,
        ui,
        super::left_panel_id(super::ShellMode::Settings),
        left_frac,
        |app, ui| app.settings_ui.paint_nav(ui),
    );
    if !app.settings_ui.open {
        app.shell.open_mode(super::ShellMode::Main);
    }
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
        app.shell.open_mode(super::ShellMode::Main);
    }
}
