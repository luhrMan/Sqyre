//! Macro-page shell: nav left, macro tree middle, one right payload.

use eframe::egui;
use std::sync::atomic::Ordering;

use super::{MacroCenter, MacroRight};
use crate::SqyreApp;
use sqyre_persist::CatalogView;
use sqyre_ui::layout::{PageExit, PanelSlots, ShellPage};
use sqyre_ui::macro_page::list::{MacroListCtx, MacroListIntent, MacroListPanel, MacroListStatus};
use sqyre_ui::widgets::status_banner::StatusBanner;

/// The macro page: builder buttons left, macro tree (or a builder) center, one
/// right payload (macro list, add action, variables).
pub struct MacroPageShell;

impl ShellPage<SqyreApp> for MacroPageShell {
    fn prepare(&self, app: &mut SqyreApp) {
        prepare_right(app);
    }
    fn toolbar(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::app_shell::toolbar::app_top_row1_macro(app, ui);
    }
    fn status<'s>(&self, app: &'s SqyreApp) -> Option<&'s StatusBanner> {
        match app.shell.macro_center {
            MacroCenter::MacroTree => None,
            MacroCenter::AiBuilder => Some(&app.macro_prompt_builder.status),
            MacroCenter::YamlBuilder => Some(&app.macro_yaml_builder.status),
        }
    }
    fn left(&self) -> PanelSlots<'static, SqyreApp> {
        PanelSlots {
            add_top: None,
            add_middle: Box::new(|_ui, _app| {}),
            add_bottom: Some(Box::new(|ui, app| paint_view_tabs(app, ui))),
        }
    }
    fn right(&self, app: &SqyreApp) -> PanelSlots<'static, SqyreApp> {
        right_panel(app.shell.macro_right)
    }
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) -> PageExit {
        central(app, ui);
        PageExit::Stay
    }
    fn floating(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::app_shell::toolbar::footer_floats(app, ui);
    }
    fn finish(&self, app: &mut SqyreApp, right_open: bool) {
        if matches!(app.shell.macro_right, MacroRight::MacroList) {
            app.macro_list.open = right_open;
        }
    }
}

/// Left bottom bar: the macro page's views (tree, AI builder, YAML builder).
/// Builders open through their commands (the YAML builder refuses while a
/// macro runs).
fn paint_view_tabs(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let Some(view) =
        sqyre_ui::layout::shell::icon_tabs(ui, MacroCenter::VIEW_TABS, app.shell.macro_center)
    else {
        return;
    };
    match view {
        MacroCenter::MacroTree => set_center(app, MacroCenter::MacroTree),
        MacroCenter::AiBuilder => app.run_command(
            ui.ctx(),
            sqyre_ui::command_palette::CommandKind::OpenAiMacroBuilder,
        ),
        MacroCenter::YamlBuilder => app.run_command(
            ui.ctx(),
            sqyre_ui::command_palette::CommandKind::OpenYamlMacroBuilder,
        ),
    }
}

/// Macro-page right panel: modular [`sqyre_ui::layout::PanelSlots`].
/// Exactly one payload owns the right panel; `prepare_right` applies
/// open/focus state, outputs applied after painting.
pub fn right_panel(macro_right: MacroRight) -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    use sqyre_ui::layout::PanelSlots;
    match macro_right {
        // Macro list: search + add in topbar, list in middle, data/status in bottom bar.
        MacroRight::MacroList => PanelSlots {
            add_top: Some(Box::new(|ui, app| {
                let has_macros = !app.workspace.macros.is_empty();
                if let Some(intent) = app.macro_list.paint_top(ui, has_macros) {
                    apply_macro_list(app, intent);
                }
            })),
            add_middle: Box::new(|ui, app| {
                let intents = app.macro_list.paint_list(
                    ui,
                    MacroListCtx {
                        macros: &app.workspace.macros,
                        selected: app.workspace.selected_macro,
                        hotkey_tag_filters: &app.workspace.hotkey_tag_filters,
                        catalog: CatalogView::from(&app.workspace.catalog),
                        icons: &mut app.assets.icon_cache,
                        compact_program_headers: app
                            .settings_ui
                            .settings()
                            .ui
                            .compact_program_headers,
                    },
                );
                for intent in intents {
                    apply_macro_list(app, intent);
                }
            }),
            add_bottom: Some(Box::new(|ui, app| {
                let ws = &app.workspace;
                let intent = MacroListPanel::paint_bottom(
                    ui,
                    MacroListStatus {
                        load_error: ws.load_error.as_deref(),
                        platform_warning: ws.platform_warning.as_deref(),
                        save_error: ws.save_error.as_deref(),
                    },
                    &ws.hotkey_tag_filters,
                    CatalogView::from(&ws.catalog),
                    &mut app.assets.icon_cache,
                );
                if let Some(intent) = intent {
                    apply_macro_list(app, intent);
                }
            })),
        },
        MacroRight::Variables => PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
            let idx = app.workspace.selected_macro_index();
            let running = app.run_session.state.running.load(Ordering::SeqCst);
            if app.variables_panel.paint(
                ui,
                idx.map(|i| &mut app.workspace.macros[i]),
                !running,
                &app.run_session.runtime_vars,
                running,
            ) {
                if let Some(i) = idx {
                    app.persist_macro_at(i);
                }
            }
        }),
        MacroRight::AddAction => PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
            if let Some(action) = paint_add_action_right(app, ui) {
                let anchor = ui
                    .ctx()
                    .pointer_interact_pos()
                    .unwrap_or_else(|| ui.ctx().content_rect().center());
                app.insert_blank_action(action, anchor);
            }
        }),
    }
}

/// Add Action tiles in the right panel; persists edited type defaults.
fn paint_add_action_right(app: &mut SqyreApp, ui: &mut egui::Ui) -> Option<sqyre_domain::Action> {
    use sqyre_ui::paint_ctx::{CatalogPaint, RecordBridges, TipUiCtx};
    use sqyre_ui::vars::VarTheme;

    let catalog = CatalogView::from(&app.workspace.catalog);
    let macros: Vec<(String, Vec<String>)> = app
        .workspace
        .macros
        .iter()
        .map(|m| (m.name.clone(), m.tags.clone()))
        .collect();
    let known_vars = if app.workspace.macros.is_empty() {
        sqyre_domain::KnownVariableNames::default()
    } else {
        let idx = app
            .workspace
            .selected_macro
            .min(app.workspace.macros.len() - 1);
        app.tree
            .known_vars_cached(&app.workspace.macros[idx])
            .clone()
    };
    let mut defaults_to_persist = false;
    let is_dark = ui.ctx().global_style().visuals.dark_mode;
    let mut tip = TipUiCtx {
        paint: CatalogPaint {
            catalog,
            icons: &mut app.assets.icon_cache,
            previews: &mut app.assets.preview_tooltips,
        },
        theme: VarTheme {
            known_vars: &known_vars,
            is_dark,
        },
        bridges: RecordBridges {
            key_record: &mut app.key_record,
            hotkey_record: &mut app.hotkey_record,
            macro_hotkeys: &app.run_session.macro_hotkeys,
            screen_click: &app.hotkey.screen_click,
        },
    };
    let picked = app.add_action_picker.paint(ui, &mut tip, &macros, |_| {
        defaults_to_persist = true;
    });
    if defaults_to_persist {
        app.add_action_picker
            .store_into_settings(app.settings_ui.settings_mut());
        if let Err(e) = app.settings_ui.save_settings() {
            sqyre_ui::log::warn(format!("save action defaults: {e}"));
        }
    }
    picked
}

/// Apply what the macro list asked for.
fn apply_macro_list(app: &mut SqyreApp, intent: MacroListIntent) {
    match intent {
        MacroListIntent::Create => app.create_macro(),
        MacroListIntent::Select(i) => {
            app.workspace.selected_macro = i;
            app.tree.selected_actions.clear();
            app.tree.tooltip.cancel();
        }
        MacroListIntent::Duplicate(_) => app.duplicate_selected_macro(),
        MacroListIntent::Delete(name) => app.delete_macro_named(&name),
        MacroListIntent::ToggleTag(tag) => app.toggle_hotkey_tag_filter(tag),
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

/// Show `center` in the macro page's middle; leaving the YAML builder saves
/// its draft.
pub fn set_center(app: &mut SqyreApp, center: MacroCenter) {
    if app.shell.macro_center == MacroCenter::YamlBuilder && center != MacroCenter::YamlBuilder {
        app.macro_yaml_builder.save_draft();
    }
    app.shell.macro_center = center;
}

fn render_ai_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    match app
        .macro_prompt_builder
        .show_in_pane(ui, &app.workspace.macros, catalog)
    {
        sqyre_ui::macro_page::prompt_builder::PromptBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_prompt_builder(*macro_);
        }
        sqyre_ui::macro_page::prompt_builder::PromptBuilderOutcome::Close => {
            set_center(app, MacroCenter::MacroTree);
        }
        sqyre_ui::macro_page::prompt_builder::PromptBuilderOutcome::None => {}
    }
}

fn render_yaml_builder(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let catalog = sqyre_persist::CatalogView::from(&app.workspace.catalog);
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    match app
        .macro_yaml_builder
        .show_in_pane(ui, &app.workspace.macros, catalog, running)
    {
        sqyre_ui::macro_page::yaml_builder::YamlBuilderOutcome::ApplyMacro(macro_) => {
            app.apply_macro_from_yaml_builder(*macro_);
        }
        sqyre_ui::macro_page::yaml_builder::YamlBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_yaml_builder(*macro_);
        }
        // The builder saved its draft before closing.
        sqyre_ui::macro_page::yaml_builder::YamlBuilderOutcome::Close => {
            app.shell.macro_center = MacroCenter::MacroTree;
        }
        sqyre_ui::macro_page::yaml_builder::YamlBuilderOutcome::None => {}
    }
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Macro tree, AI Macro Builder, and YAML Macro Builder share one pane and
    // are interchangeable; only one surface is active.
    match app.shell.macro_center {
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
        let clicked = sqyre_ui::macro_page::list::paint_empty_macros(ui);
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
    let any_collapsed = crate::app_shell::macro_tree::any_branch_collapsed(app, ui);
    let mut force_openness = None;
    let mut stop = false;
    sqyre_ui::layout::show_overflow(ui, "editor_chrome", 0.7, |ui| {
        if !crate::app_shell::toolbar::show_meta_and_hotkey(app) {
            stop = true;
            return;
        }
        // The "Macros" toggle was removed: the shell's right-panel collapse
        // toggle (top bar) already shows/hides the macro list.
        force_openness = crate::app_shell::toolbar::action_toolbar(app, ui, any_collapsed);
    });
    if stop {
        return;
    }
    crate::app_shell::macro_tree::show(app, ui, force_openness);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_page_central_has_no_macros_button() {
        // The "Macros" button was removed; right-panel collapse toggle does it.
        let mut app = crate::SqyreApp::for_tests();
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

    /// Esc in the AI or YAML builder shows the macro tree again.
    #[test]
    fn escape_in_a_builder_returns_to_the_macro_tree() {
        for open in [
            crate::SqyreApp::open_ai_builder_for_tests as fn(&mut crate::SqyreApp),
            crate::SqyreApp::open_yaml_builder_for_tests,
        ] {
            let mut app = crate::SqyreApp::for_tests();
            open(&mut app);
            assert_ne!(app.shell.macro_center, MacroCenter::MacroTree);
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0));
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| central(&mut app, ui),
            );
            out.textures_delta.clear();
            assert_eq!(app.shell.macro_center, MacroCenter::MacroTree);
        }
    }

    #[test]
    fn macro_tree_central_does_not_paint_floating_footer() {
        let mut app = crate::SqyreApp::for_tests();
        assert!(!app.workspace.macros.is_empty());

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
