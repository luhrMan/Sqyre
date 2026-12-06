//! Settings-mode shell: section nav left, body middle, no right panel.

use eframe::egui;

use crate::SqyreApp;

pub fn panels(app: &mut SqyreApp, ui: &mut egui::Ui) {
    app.settings_ui.open = true;
    super::show_left_synced(
        app,
        ui,
        super::left_panel_id(super::Page::Settings),
        |app, ui| app.settings_ui.paint_nav(ui),
    );
    let mut right_open = app.shell.right_open;
    super::show_right(
        ui,
        super::SideSpec {
            id_salt: "shell_settings_right",
            open: &mut right_open,
        },
        |_ui| {},
    );
    if right_open != app.shell.right_open {
        app.shell.right_open = right_open;
        super::persist_right_open(app, right_open);
    }
    if !app.settings_ui.open {
        app.shell.navigate_to(super::Page::MainPage);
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
        app.shell.navigate_to(super::Page::MainPage);
    }
}
