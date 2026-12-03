//! Main-mode shell: nav left, macro tree middle, one right payload.

use eframe::egui;
use std::sync::atomic::Ordering;

use super::{MainRight, ShellMode, SideSpec};
use crate::SqyreApp;

pub fn panels(app: &mut SqyreApp, ui: &mut egui::Ui, left_frac: f32, right_frac: f32) {
    super::show_left_synced(
        app,
        ui,
        super::left_panel_id(ShellMode::Main),
        left_frac,
        |app, ui| {
            if crate::ui_toolbar::toolbar_icon(ui, "📁", "Data Editor", true)
                .on_hover_text("Open the catalog editor")
                .clicked()
            {
                app.shell.open_mode(ShellMode::DataEditor);
                app.data_editor.request_open(ui.ctx());
            }
            if crate::ui_toolbar::toolbar_icon(ui, "⚙", "Settings", true)
                .on_hover_text("Open user settings")
                .clicked()
            {
                app.shell.open_mode(ShellMode::Settings);
                app.settings_ui.request_open(ui.ctx());
            }
            // AI / YAML Macro builder triggers (moved from floating buttons).
            crate::ui_toolbar::paint_builder_buttons(app, ui);
        },
    );

    // Exactly one payload owns the right panel and its open/focus state.
    match app.shell.main_right {
        MainRight::MacroList => {
            app.variables_panel.open = false;
            app.add_action_picker.open = false;
            app.macro_list.open = app.shell.main_right_open;
        }
        MainRight::Variables => {
            app.add_action_picker.open = false;
            app.macro_list.open = false;
            app.variables_panel.open = true;
        }
        MainRight::AddAction => {
            app.variables_panel.open = false;
            app.macro_list.open = false;
            if !app.add_action_picker.open {
                app.add_action_picker.open();
            }
        }
    }

    let mut right_open = app.shell.main_right_open;
    let main_right = app.shell.main_right;
    let mut persist_vars_idx = None;
    let mut picked_action = None;
    {
        let app = &mut *app;
        super::show_right(
            ui,
            SideSpec {
                id_salt: "shell_main_right",
                open: &mut right_open,
                frac: right_frac,
            },
            |ui| match main_right {
                MainRight::MacroList => crate::ui_macro_list::paint(app, ui),
                MainRight::Variables => {
                    if app.workspace.macros.is_empty() {
                        ui.label("No macros yet");
                        return;
                    }
                    let idx = app
                        .workspace
                        .selected_macro
                        .min(app.workspace.macros.len() - 1);
                    let running = app.run_session.state.running.load(Ordering::SeqCst);
                    if app.variables_panel.paint(
                        ui,
                        &mut app.workspace.macros[idx],
                        !running,
                        &app.run_session.runtime_vars,
                        running,
                    ) {
                        persist_vars_idx = Some(idx);
                    }
                }
                MainRight::AddAction => {
                    picked_action = app.paint_add_action_right(ui);
                }
            },
        );
    }
    app.shell.main_right_open = right_open;
    match main_right {
        MainRight::MacroList => app.macro_list.open = right_open,
        MainRight::Variables => {
            if !app.variables_panel.open {
                app.shell.main_right_open = false;
            } else {
                app.variables_panel.open = right_open;
                if !right_open {
                    app.shell.main_right_open = false;
                }
            }
        }
        MainRight::AddAction => {
            if !app.add_action_picker.open {
                app.shell.main_right_open = false;
            }
        }
    }
    super::persist_main_right_open(app, app.shell.main_right_open);
    if let Some(idx) = persist_vars_idx {
        app.persist_macro_at(idx);
    }
    if let Some(action) = picked_action {
        let anchor = ui
            .ctx()
            .pointer_interact_pos()
            .unwrap_or_else(|| ui.ctx().content_rect().center());
        app.insert_blank_action(action, anchor);
    }
    super::persist_setting_frac_on_drag_end(
        app,
        ui,
        "shell_main_right",
        sqyre_persist::MIN_SIDE_FRAC,
        sqyre_persist::MAX_SIDE_FRAC,
        app.settings_ui.settings().ui.main_right_split,
        |app, split| app.settings_ui.settings_mut().ui.main_right_split = split,
    );
}

/// Which middle surface is active in Main.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainCenter {
    MacroTree,
    AiBuilder,
    YamlBuilder,
}

pub fn main_center(app: &SqyreApp) -> MainCenter {
    if app.macro_prompt_builder.open {
        MainCenter::AiBuilder
    } else if app.macro_yaml_builder.open {
        MainCenter::YamlBuilder
    } else {
        MainCenter::MacroTree
    }
}

fn render_ai_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    match app
        .macro_prompt_builder
        .show_in_pane(ui, &app.workspace.macros, catalog)
    {
        crate::macro_prompt_builder::PromptBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_prompt_builder(*macro_);
        }
        crate::macro_prompt_builder::PromptBuilderOutcome::None => {}
    }
}

fn render_yaml_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    match app
        .macro_yaml_builder
        .show_in_pane(ui, &app.workspace.macros, catalog, running)
    {
        crate::macro_yaml_builder::YamlBuilderOutcome::ApplyMacro(macro_) => {
            app.apply_macro_from_yaml_builder(*macro_);
        }
        crate::macro_yaml_builder::YamlBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_yaml_builder(*macro_);
        }
        crate::macro_yaml_builder::YamlBuilderOutcome::None => {}
    }
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Macro tree, AI Macro Builder, and YAML Macro Builder share one pane and
    // are interchangeable; only one surface is active.
    match main_center(app) {
        MainCenter::MacroTree => {}
        MainCenter::AiBuilder => {
            render_ai_builder(app, ui);
            return;
        }
        MainCenter::YamlBuilder => {
            render_yaml_builder(app, ui);
            return;
        }
    }
    if app.workspace.macros.is_empty() {
        let clicked = crate::widgets::show_overflow(ui, "empty_macros", 1.0, |ui| {
            crate::widgets::empty_state(
                ui,
                "No macros yet",
                Some("Create a macro or import a backup to get started."),
                Some(crate::widgets::EmptyCta::Add("New macro")),
                Some(crate::widgets::EmptyCta::Import("Import backup")),
            )
        });
        match clicked {
            crate::widgets::EmptyStateAction::Primary => app.create_macro(),
            crate::widgets::EmptyStateAction::Secondary => {
                app.settings_ui.request_restore_backup();
            }
            crate::widgets::EmptyStateAction::None => {}
        }
        return;
    }
    // Collapse state shares the tree's parent id — keep this outside the chrome strip.
    let any_collapsed = crate::ui_macro_tree::any_branch_collapsed(app, ui);
    let mut force_openness = None;
    let mut stop = false;
    crate::widgets::show_overflow(ui, "editor_chrome", 0.7, |ui| {
        if !crate::ui_toolbar::show_meta_and_hotkey(app, ui) {
            stop = true;
            return;
        }
        let macro_list_open =
            app.shell.main_right_open && matches!(app.shell.main_right, MainRight::MacroList);
        let mut toggle_macro_list = false;
        force_openness = crate::widgets::fill_row(
            ui,
            |ui| {
                if ui
                    .selectable_label(macro_list_open, "Macros")
                    .on_hover_text("Show or hide the macro list")
                    .clicked()
                {
                    toggle_macro_list = true;
                }
            },
            |ui| crate::ui_toolbar::action_toolbar(app, ui, any_collapsed),
        );
        if toggle_macro_list {
            if macro_list_open {
                app.shell.main_right_open = false;
                app.macro_list.open = false;
            } else {
                app.shell.open_main_right(MainRight::MacroList);
                app.macro_list.open = true;
            }
        }
    });
    if stop {
        return;
    }
    crate::ui_macro_tree::show(app, ui, force_openness);
    crate::ui_toolbar::footer_floats(app, ui);
}
