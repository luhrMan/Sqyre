//! Main-mode shell: nav left, macro tree middle, one right payload.

use eframe::egui;
use std::sync::atomic::Ordering;

use super::MainRight;
use crate::SqyreApp;

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Page navigation lives in the persistent tab strip (bottom of left panel).
    // AI / YAML Macro builder triggers (moved from floating buttons).
    crate::ui_toolbar::paint_builder_buttons(app, ui);
}

/// Main right payload (exactly one owns the right panel). Render read-only;
/// `prepare_right` applies open/focus state, outputs applied after painting.
pub fn add_right(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let main_right = app.shell.main_right;
    match main_right {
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
                app.persist_macro_at(idx);
            }
        }
        MainRight::AddAction => {
            if let Some(action) = app.paint_add_action_right(ui) {
                let anchor = ui
                    .ctx()
                    .pointer_interact_pos()
                    .unwrap_or_else(|| ui.ctx().content_rect().center());
                app.insert_blank_action(action, anchor);
            }
        }
    }
}

/// Apply Main right-panel open/focus state (sqyre-lite collect-then-apply).
pub fn prepare_right(app: &mut SqyreApp) {
    match app.shell.main_right {
        MainRight::MacroList => {
            app.variables_panel.open = false;
            app.add_action_picker.open = false;
            app.macro_list.open = app.shell.right_open;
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
        if !crate::ui_toolbar::show_meta_and_hotkey(app) {
            stop = true;
            return;
        }
        let macro_list_open =
            app.shell.right_open && matches!(app.shell.main_right, MainRight::MacroList);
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
                app.shell.right_open = false;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_tree_central_does_not_paint_floating_footer() {
        let mut app = crate::SqyreApp::for_tests();
        assert!(!app.workspace.macros.is_empty());
        app.macro_prompt_builder.open = false;
        app.macro_yaml_builder.open = false;

        let ctx = egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        let window_fill = ctx.global_style().visuals.window_fill;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| central(&mut app, ui),
        );
        let floating_chips = out
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => {
                    rect.stroke.width == 0.0
                        && rect.fill == window_fill
                        && rect.rect.height() < 100.0
                }
                _ => false,
            })
            .count();
        out.drop_without_applying_deltas();

        assert_eq!(
            floating_chips, 0,
            "main::central must not paint footer_floats; sqyre_main_page::add_floating_buttons owns it"
        );
    }
}
