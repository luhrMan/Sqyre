//! Macro-page shell: nav left, macro tree middle, one right payload.

use eframe::egui;
use std::sync::atomic::Ordering;

use super::MacroRight;
use crate::SqyreApp;
use sqyre_ui::layout::{PanelSlots, ShellPage};

/// The macro page: builder buttons left, macro tree (or a builder) center, one
/// right payload (macro list, add action, variables).
pub struct MacroPageShell;

impl ShellPage<SqyreApp> for MacroPageShell {
    fn prepare(&self, app: &mut SqyreApp) {
        prepare_right(app);
    }
    fn toolbar(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::ui_toolbar::app_top_row1_macro(app, ui);
    }
    fn left(&self) -> PanelSlots<'static, SqyreApp> {
        PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| add_left(app, ui))
    }
    fn right(&self, app: &SqyreApp) -> PanelSlots<'static, SqyreApp> {
        right_panel(app.shell.macro_right)
    }
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        central(app, ui);
    }
    fn floating(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::ui_toolbar::footer_floats(app, ui);
    }
    fn finish(&self, app: &mut SqyreApp, right_open: bool) {
        if matches!(app.shell.macro_right, MacroRight::MacroList) {
            app.macro_list.open = right_open;
        }
    }
}

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Page navigation lives in the persistent tab strip (bottom of left panel).
    // AI / YAML Macro builder triggers (moved from floating buttons).
    crate::ui_toolbar::paint_builder_buttons(app, ui);
}

/// Macro-page right panel: modular [`sqyre_ui::layout::PanelSlots`].
/// Exactly one payload owns the right panel; `prepare_right` applies
/// open/focus state, outputs applied after painting.
pub fn right_panel(macro_right: MacroRight) -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    use sqyre_ui::layout::PanelSlots;
    match macro_right {
        // Macro list: search + add in topbar, list in middle, data/status in bottom bar.
        MacroRight::MacroList => PanelSlots {
            add_top: Some(Box::new(|ui, app| crate::ui_macro_list::paint_top(app, ui))),
            add_middle: Box::new(|ui, app| crate::ui_macro_list::paint_list(app, ui)),
            add_bottom: Some(Box::new(|ui, app| {
                crate::ui_macro_list::paint_bottom(app, ui)
            })),
        },
        MacroRight::Variables => PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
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
        }),
        MacroRight::AddAction => PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
            if let Some(action) = app.paint_add_action_right(ui) {
                let anchor = ui
                    .ctx()
                    .pointer_interact_pos()
                    .unwrap_or_else(|| ui.ctx().content_rect().center());
                app.insert_blank_action(action, anchor);
            }
        }),
    }
}

/// Apply macro-page right-panel open/focus state (sqyre-lite collect-then-apply).
pub fn prepare_right(app: &mut SqyreApp) {
    match app.shell.macro_right {
        MacroRight::MacroList => {
            app.variables_panel.open = false;
            app.add_action_picker.open = false;
            app.macro_list.open = app.shell.right_open;
        }
        MacroRight::Variables => {
            app.add_action_picker.open = false;
            app.macro_list.open = false;
            app.variables_panel.open = true;
        }
        MacroRight::AddAction => {
            app.variables_panel.open = false;
            app.macro_list.open = false;
            if !app.add_action_picker.open {
                app.add_action_picker.open();
            }
        }
    }
}

/// Which middle surface is active on the macro page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroCenter {
    MacroTree,
    AiBuilder,
    YamlBuilder,
}

pub fn macro_center(app: &SqyreApp) -> MacroCenter {
    if app.macro_prompt_builder.open {
        MacroCenter::AiBuilder
    } else if app.macro_yaml_builder.open {
        MacroCenter::YamlBuilder
    } else {
        MacroCenter::MacroTree
    }
}

fn render_ai_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    match app
        .macro_prompt_builder
        .show_in_pane(ui, &app.workspace.macros, catalog)
    {
        sqyre_ui::macro_prompt_builder::PromptBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_prompt_builder(*macro_);
        }
        sqyre_ui::macro_prompt_builder::PromptBuilderOutcome::None => {}
    }
}

fn render_yaml_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    match app
        .macro_yaml_builder
        .show_in_pane(ui, &app.workspace.macros, catalog, running)
    {
        sqyre_ui::macro_yaml_builder::YamlBuilderOutcome::ApplyMacro(macro_) => {
            app.apply_macro_from_yaml_builder(*macro_);
        }
        sqyre_ui::macro_yaml_builder::YamlBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_yaml_builder(*macro_);
        }
        sqyre_ui::macro_yaml_builder::YamlBuilderOutcome::None => {}
    }
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Macro tree, AI Macro Builder, and YAML Macro Builder share one pane and
    // are interchangeable; only one surface is active.
    match macro_center(app) {
        MacroCenter::MacroTree => {}
        MacroCenter::AiBuilder => {
            render_ai_builder(app, ui);
            return;
        }
        MacroCenter::YamlBuilder => {
            render_yaml_builder(app, ui);
            return;
        }
    }
    if app.workspace.macros.is_empty() {
        let clicked = sqyre_ui::layout::show_overflow(ui, "empty_macros", 1.0, |ui| {
            sqyre_ui::widgets::empty_state(
                ui,
                "No macros yet",
                Some("Create a macro or import a backup to get started."),
                Some(sqyre_ui::widgets::EmptyCta::Add("New macro")),
                Some(sqyre_ui::widgets::EmptyCta::Import("Import backup")),
            )
        });
        match clicked {
            sqyre_ui::widgets::EmptyStateAction::Primary => app.create_macro(),
            sqyre_ui::widgets::EmptyStateAction::Secondary => {
                app.settings_ui.request_restore_backup();
            }
            sqyre_ui::widgets::EmptyStateAction::None => {}
        }
        return;
    }
    // Collapse state shares the tree's parent id — keep this outside the chrome strip.
    let any_collapsed = crate::ui_macro_tree::any_branch_collapsed(app, ui);
    let mut force_openness = None;
    let mut stop = false;
    sqyre_ui::layout::show_overflow(ui, "editor_chrome", 0.7, |ui| {
        if !crate::ui_toolbar::show_meta_and_hotkey(app) {
            stop = true;
            return;
        }
        // The "Macros" toggle was removed: the shell's right-panel collapse
        // toggle (top bar) already shows/hides the macro list.
        force_openness = crate::ui_toolbar::action_toolbar(app, ui, any_collapsed);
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
    fn macro_page_central_has_no_macros_button() {
        // The "Macros" button was removed; right-panel collapse toggle does it.
        let mut app = crate::SqyreApp::for_tests();
        app.macro_prompt_builder.open = false;
        app.macro_yaml_builder.open = false;
        let ctx = egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| central(&mut app, ui),
        );
        let has_macros_button = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(t) => t.galley.text() == "Macros",
            _ => false,
        });
        out.drop_without_applying_deltas();
        assert!(
            !has_macros_button,
            "no 'Macros' button in macro-page central toolbar"
        );
    }

    #[test]
    fn macro_tree_central_does_not_paint_floating_footer() {
        let mut app = crate::SqyreApp::for_tests();
        assert!(!app.workspace.macros.is_empty());
        app.macro_prompt_builder.open = false;
        app.macro_yaml_builder.open = false;

        let ctx = egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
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
            "macro_page::central must not paint footer_floats; sqyre_main_page::add_floating_buttons owns it"
        );
    }
}
