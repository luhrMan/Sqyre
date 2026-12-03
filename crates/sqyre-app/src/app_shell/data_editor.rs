//! Data Editor mode shell: model tabs left, form middle, entities right.

use eframe::egui;

use super::{ShellMode, SideSpec};
use crate::SqyreApp;

/// Build a [`crate::data_editor::DataEditorCtx`] from an app's disjoint parts.
/// A macro (not a `&mut self` method) so `icons` and `preview_tooltips`, both
/// under `app.assets`, can be borrowed at once.
#[macro_export]
macro_rules! data_editor_ctx {
    ($app:expr, $ctx:expr, $pending_scale:expr) => {
        &mut $crate::data_editor::DataEditorCtx {
            ctx: $ctx,
            db: &mut $app.workspace.db,
            macros: &mut $app.workspace.macros,
            catalog: &mut $app.workspace.catalog,
            icons: &mut $app.assets.icon_cache,
            screen_click: &$app.hotkey.screen_click,
            settings: $app.settings_ui.settings_mut(),
            hotkey_tag_filters: &mut $app.workspace.hotkey_tag_filters,
            pending_scale: $pending_scale,
        }
    };
}

pub fn panels(app: &mut SqyreApp, ui: &mut egui::Ui, left_frac: f32) {
    app.data_editor.nav.open = true;
    let de_right_frac = app
        .settings_ui
        .settings()
        .ui
        .data_editor_right_split
        .clamp(sqyre_persist::MIN_SIDE_FRAC, sqyre_persist::MAX_SIDE_FRAC);

    super::show_left_synced(
        app,
        ui,
        super::left_panel_id(ShellMode::DataEditor),
        left_frac,
        |app, ui| {
            app.data_editor
                .paint_tabs(ui, &app.workspace.catalog, app.settings_ui.settings());
        },
    );

    let mut right_open = app.shell.right_open;
    let pending = app.viewport_scale.pending;
    let de_ctx = ui.ctx().clone();
    {
        let app = &mut *app;
        super::show_right(
            ui,
            SideSpec {
                id_salt: "shell_de_right",
                open: &mut right_open,
                frac: de_right_frac,
            },
            |ui| {
                app.data_editor.paint_entities(
                    ui,
                    crate::data_editor_ctx!(app, &de_ctx, pending.as_ref()),
                    &mut app.assets.preview_tooltips,
                );
            },
        );
    }
    app.shell.right_open = right_open;
    super::persist_right_open(app, right_open);

    super::persist_setting_frac_on_drag_end(
        app,
        ui,
        "shell_de_right",
        sqyre_persist::MIN_SIDE_FRAC,
        sqyre_persist::MAX_SIDE_FRAC,
        app.settings_ui.settings().ui.data_editor_right_split,
        |app, split| app.settings_ui.settings_mut().ui.data_editor_right_split = split,
    );

    if !app.data_editor.nav.open {
        app.shell.open_mode(ShellMode::Main);
    }
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let pending = app.viewport_scale.pending;
    let selected = app.workspace.selected_macro;
    let de_ctx = ui.ctx().clone();
    app.data_editor.paint_form(
        ui,
        crate::data_editor_ctx!(app, &de_ctx, pending.as_ref()),
        selected,
        &mut app.assets.preview_tooltips,
    );
    if !app.data_editor.nav.open {
        app.shell.open_mode(ShellMode::Main);
    }
}
