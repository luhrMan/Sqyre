//! Docs / screenshot helpers for in-memory demo app state.

use crate::app_backends::RunState;
#[cfg(feature = "native-runtime")]
use crate::recording_overlay::RecordingOverlay;
use crate::run_session::RunSession;
use sqyre_ui::action_logs_ui::LogsWindowState;
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::data_editor::{DataEditor, EditorTab};
use sqyre_ui::icons::cache::IconCache;
use sqyre_ui::macro_page::meta::MacroMetaUi;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use sqyre_ui::record::hotkey::HotkeyRecordUi;
use sqyre_ui::record::key::KeyRecordUi;
use sqyre_ui::record::macro_record::MacroRecordUi;
use sqyre_ui::settings::SettingsUi;

use crate::tray;
use crate::workspace::Workspace;
use crate::SqyreApp;
use eframe::egui;
use parking_lot::Mutex;
use sqyre_domain::{blank_action, Action, ActionKind, Macro};
use sqyre_hotkeys::{HotkeyService, MacroRecordBridge, NullHotkeys, ScreenClickBridge};
#[cfg(feature = "native-runtime")]
use sqyre_overlay::MacroOverlay;
use sqyre_persist::CatalogView;
use sqyre_persist::UserSettings;
use sqyre_ports::{SharedActionLog, SharedHighlighter, SharedRuntimeVars};
use sqyre_ui::tree::state::TreeState;
use std::sync::Arc;

const DOCS_EDITOR_TABS: &[(&str, EditorTab)] = &[
    ("programs", EditorTab::Programs),
    ("items", EditorTab::Items),
    ("masks", EditorTab::Masks),
    ("screencap", EditorTab::ScreenCap),
    ("matchcheck", EditorTab::MatchCheck),
    ("points", EditorTab::Points),
    ("searchareas", EditorTab::SearchAreas),
    ("atlases", EditorTab::Atlases),
    ("overlay", EditorTab::Overlay),
];

fn find_action(macro_: &Macro, type_key: &str) -> Option<Action> {
    let mut found = None;
    for child in macro_.root.children() {
        child.walk(&mut |action| {
            if found.is_none() && action.type_key() == type_key {
                found = Some(action.clone());
            }
        });
        if found.is_some() {
            break;
        }
    }
    found
}

fn walk_actions_mut(action: &mut Action, visit: &mut impl FnMut(&mut Action)) {
    visit(action);
    if let Some(children) = action.children_mut() {
        for child in children {
            walk_actions_mut(child, visit);
        }
    }
    if let Some(children) = action.else_children_mut() {
        for child in children {
            walk_actions_mut(child, visit);
        }
    }
}

/// Keep tests and docs harnesses off the live desktop: capture-status ports
/// answer idle (no monitors, no cursor, no portal) instead of querying X11 /
/// the portal. Constructing a `MacroOverlay` wires the real hooks once; doing
/// that first here makes every later wiring call a no-op, so the stubs stay.
pub(crate) fn headless_capture_status() {
    #[cfg(feature = "native-runtime")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            sqyre_capture::wire_ports_capture_status();
            sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks::default());
        });
    }
}

#[doc(hidden)]
impl SqyreApp {
    pub fn for_tests() -> Self {
        headless_capture_status();
        // Keep docs/screenshot/kittest harnesses at 1.0 PPP: AccessKit pointer clicks
        // and golden PNGs assume unscaled coordinates.
        let settings = UserSettings {
            ui: sqyre_persist::UiLayout {
                ui_scale: 1.0,
                // Continuous repaint keeps `Harness::run` from settling; goldens stay deterministic.
                run_button_glow: false,
                ..Default::default()
            },
            // Headless kittest/docs must not touch Pulse, GitHub, or portal ScreenCast.
            sound: sqyre_persist::SoundSettings {
                play_add_sound: false,
                play_delete_sound: false,
                play_finish_sound: false,
                ..Default::default()
            },
            data: sqyre_persist::DataLifecycle {
                auto_update_check: false,
                ..Default::default()
            },
            ..UserSettings::default()
        };
        SettingsUi::apply_action_colors(&settings);

        let hotkeys: Box<dyn HotkeyService> = Box::new(NullHotkeys::default());
        #[cfg(any(feature = "native-runtime", target_os = "windows"))]
        let continue_wait =
            sqyre_hotkeys::ContinueWaitBridge::new(sqyre_hotkeys::ContinueSource::Unavailable);
        let screen_click = ScreenClickBridge::new();
        let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        let run = RunState::default();
        let pending_hotkey_macros = Arc::new(Mutex::new(Vec::new()));
        let hotkey_repaint = Arc::new(Mutex::new(None::<egui::Context>));

        let highlighter = SharedHighlighter::new();
        highlighter.set_enabled(settings.runtime.highlight_active_action);
        let settings_ui = SettingsUi::from_settings(settings);
        let action_log = SharedActionLog::new();
        action_log.set_log_images(settings_ui.settings().runtime.save_meta_images);
        action_log.set_log_verbose(settings_ui.settings().runtime.save_meta_images);
        action_log
            .set_max_entries(settings_ui.settings().runtime.action_log_max_entries.max(1) as usize);
        let mut add_action_picker = AddActionPicker::default();
        add_action_picker.load_from_settings(settings_ui.settings());

        let catalog = sqyre_ui::demo_data::demo_catalog();
        let macros = sqyre_ui::demo_data::demo_macros();
        let db = sqyre_ui::demo_data::demo_database(&macros, &catalog);

        let mut tree = TreeState::default();
        tree.exec_fully_expanded = true;

        let mut app = Self {
            workspace: Workspace {
                db,
                macros,
                catalog,
                load_error: None,
                platform_warning: None,
                save_error: None,
                selected_macro: 0,
                macro_meta: MacroMetaUi::default(),
                hotkey_tag_filters: settings_ui.settings().runtime.hotkey_tag_filters.clone(),
            },
            run_session: RunSession {
                state: run,
                #[cfg(any(feature = "native-runtime", target_os = "windows"))]
                continue_wait,
                macro_hotkeys,
                action_log,
                runtime_vars: SharedRuntimeVars::new(),
                highlighter,
                click_fx: sqyre_ports::SharedClickFx::new(),
                logs_window: None,
                logs_state: LogsWindowState::default(),
                run_prompt: sqyre_ui::run::prompt::RunPromptHost::default(),
            },
            tree,
            hotkey: crate::HotkeyHost {
                hotkeys,
                screen_click,
                macro_record_bridge: MacroRecordBridge::new(),
                pending_hotkey_macros,
                hotkey_repaint,
                #[cfg(feature = "native-runtime")]
                hotkey_focus_tags: crate::hotkey_focus_tags::HotkeyFocusTagPoller::new(),
                hotkey_chooser: None,
                panic_key_slot: Arc::new(parking_lot::RwLock::new(String::new())),
                start_when_idle: None,
            },
            hotkey_record: HotkeyRecordUi::default(),
            key_record: KeyRecordUi::default(),
            macro_record: MacroRecordUi::default(),
            assets: crate::AssetCaches {
                icon_cache: IconCache::new(),
                preview_tooltips: PreviewTooltipCache::without_capture(),
            },
            add_action_picker,
            command_palette: sqyre_ui::command_palette::CommandPaletteUi::default(),
            data_editor: DataEditor::default(),
            settings_ui,
            #[cfg(feature = "native-runtime")]
            permissions: Default::default(),
            variables_panel: sqyre_ui::variables_panel::VariablesPanelUi::default(),
            macro_prompt_builder:
                sqyre_ui::macro_page::prompt_builder::MacroPromptBuilderUi::default(),
            macro_yaml_builder: sqyre_ui::macro_page::yaml_builder::MacroYamlBuilderUi::default(),
            overlay: crate::OverlayShell {
                hidden_for_recording: false,
                #[cfg(feature = "native-runtime")]
                recording_overlay: RecordingOverlay::new(),
                #[cfg(feature = "native-runtime")]
                click_fx_overlay: crate::click_fx::ClickFxOverlay::new(),
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                screen_pick: Default::default(),
                #[cfg(feature = "native-runtime")]
                macro_overlay: MacroOverlay::new(),
                #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
                overlay_visibility: crate::overlay_visibility::OverlayVisibilityPoller::new(),
            },
            lifecycle: crate::NativeLifecycle {
                tasks: crate::BackgroundTasks::default(),
                // Screenshots never run the probe; mark it already finished.
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                portal_probe: crate::PortalProbe::finished(),
                #[cfg(feature = "native-runtime")]
                permissions_intro: None,

                instance_lock: None,
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                pending_projection_run: None,
                #[cfg(feature = "native-runtime")]
                hotkeys_deferred: None,
            },
            quick_access: crate::quick_access::QuickAccessFan::default(),
            // Match product default so main-window goldens include the Macros sidebar.
            macro_list: sqyre_ui::macro_page::list::MacroListPanel::default(),
            shell: crate::app_shell::AppShell::default(),

            tray: tray::SystemTray::default(),
            viewport_scale: sqyre_ui::layout::ViewportScaleState::default(),

            update: crate::update::UpdateManager::default(),
        };
        #[cfg(feature = "native-runtime")]
        app.permissions.suppress_for_tests();
        if let Some(m) = app.workspace.macros.first() {
            app.workspace.macro_meta.sync_selection(0, m);
        }
        app
    }

    pub fn open_add_action_picker(&mut self) {
        self.add_action_picker.open();
        self.shell
            .open_macro_right(crate::app_shell::MacroRight::AddAction);
    }

    pub fn open_command_palette_for_tests(&mut self) {
        self.command_palette.open_palette();
    }

    pub fn open_data_editor(&mut self) {
        self.shell.navigate_to(crate::app_shell::Page::DataEditor);
        // Coordinates → Points shows the post-ScreenCap tab strip with filled form data.
        self.data_editor.open_points_for_tests(
            "Demo Program",
            "center",
            CatalogView::from(&self.workspace.catalog),
        );
    }

    pub fn select_action(&mut self, id: sqyre_domain::ActionId) {
        self.select_one_action(id);
    }

    /// First top-level action under the demo macro root (skips the root loop).
    pub fn demo_first_action_id(&self) -> Option<sqyre_domain::ActionId> {
        self.workspace
            .macros
            .first()?
            .root
            .children()
            .first()
            .map(|a| a.id)
    }

    /// Force all branch nodes open (same as run-time expand).
    pub fn expand_all_branches_for_tests(&mut self) {
        self.tree.exec_fully_expanded = true;
    }

    /// Settings used for docs appearance (fonts / scale).
    pub fn test_settings(&self) -> &UserSettings {
        self.settings_ui.settings()
    }

    /// Mutable settings for docs / interaction harnesses.
    pub fn test_settings_mut(&mut self) -> &mut UserSettings {
        self.settings_ui.settings_mut()
    }

    /// Open the settings window (integration / screenshot harnesses).
    pub fn open_settings_for_tests(&mut self) {
        self.shell.navigate_to(crate::app_shell::Page::Settings);
        // Docs harness paints without a live ctx here; focus re-arms on next open cycle.
        self.settings_ui.open = true;
    }

    pub fn open_settings_section_for_tests(&mut self, label: &str) {
        self.shell.navigate_to(crate::app_shell::Page::Settings);
        assert!(
            self.settings_ui.open_section_for_tests(label),
            "unknown settings section: {label}"
        );
    }

    /// Seed Settings → move-data confirm (docs / kittest). Does not open a picker.
    pub fn seed_move_data_confirm_for_tests(
        &mut self,
        old_dir: std::path::PathBuf,
        new_dir: std::path::PathBuf,
    ) {
        self.settings_ui
            .seed_move_data_confirm_for_tests(old_dir, new_dir);
    }

    /// Seed Settings → restore-backup confirm (docs / kittest). Does not open a picker.
    pub fn seed_restore_backup_confirm_for_tests(&mut self, path: std::path::PathBuf) {
        self.settings_ui.seed_restore_backup_confirm_for_tests(path);
    }

    /// Whether a settings confirm dialog is pending (docs / kittest).
    pub fn test_settings_confirm_pending(&self) -> bool {
        self.settings_ui.test_settings_confirm_pending()
    }

    /// Settings status line, if any (docs / kittest).
    pub fn test_settings_status(&self) -> Option<&str> {
        self.settings_ui.test_settings_status()
    }

    pub fn open_data_editor_tab_for_tests(&mut self, name: &str) {
        let tab = DOCS_EDITOR_TABS
            .iter()
            .find(|(tab_name, _)| *tab_name == name)
            .map(|(_, tab)| *tab)
            .unwrap_or_else(|| panic!("unknown data editor tab: {name}"));
        self.shell.navigate_to(crate::app_shell::Page::DataEditor);
        self.data_editor.open_tab_for_tests(
            tab,
            &self.workspace.catalog,
            self.settings_ui.settings(),
        );
    }

    pub fn open_variables_panel_for_tests(&mut self, tab: &str) {
        let builtins = match tab {
            "runtime" => false,
            "builtins" => true,
            _ => panic!("unknown variables panel tab: {tab}"),
        };
        self.variables_panel.open_for_tests(builtins);
        self.shell
            .open_macro_right(crate::app_shell::MacroRight::Variables);
    }

    pub fn open_action_editor_for_tests(&mut self, type_key: &str) {
        let macro_idx = self.workspace.selected_macro;
        let mut action = find_action(&self.workspace.macros[macro_idx], type_key);
        if action.is_none() {
            let blank = blank_action(type_key)
                .unwrap_or_else(|| panic!("unknown action type key: {type_key}"));
            let macro_ = &mut self.workspace.macros[macro_idx];
            if matches!(type_key, "loopjump" | "navigateselect") {
                let loop_idx = macro_
                    .root
                    .children()
                    .iter()
                    .position(|child| child.type_key() == "loop");
                if let Some(loop_idx) = loop_idx {
                    macro_.root.children_mut().unwrap()[loop_idx]
                        .children_mut()
                        .expect("loop action has children")
                        .push(blank.clone());
                } else {
                    let mut parent = blank_action("loop").expect("loop action");
                    parent
                        .children_mut()
                        .expect("loop action has children")
                        .push(blank.clone());
                    macro_
                        .root
                        .children_mut()
                        .expect("macro root has children")
                        .push(parent);
                }
            } else {
                macro_
                    .root
                    .children_mut()
                    .expect("macro root has children")
                    .push(blank.clone());
            }
            action = Some(blank);
        }
        self.tree.tooltip.open_edit(
            action.as_ref().expect("action opened"),
            egui::pos2(40.0, 80.0),
        );
    }

    pub fn apply_stress_fixture_for_tests(&mut self) {
        let macro_idx = self.workspace.selected_macro;
        {
            let macro_ = &mut self.workspace.macros[macro_idx];
            macro_.name = "Daily inventory restock and screenshot backup routine".into();
            macro_.tags = [
                "inventory",
                "restock",
                "screenshots",
                "backup",
                "nightly",
                "maintenance",
                "operations",
                "long-running-maintenance",
            ]
            .map(str::to_owned)
            .to_vec();
            if let Some(variable) = macro_.variable_decls.first_mut() {
                variable.description = "Stores the last verified inventory quantity and the operator who reconciled it before the nightly screenshot archive is written, so the maintenance run can resume safely after an interruption.".into();
            }
            walk_actions_mut(&mut macro_.root, &mut |action| match &mut action.kind {
                ActionKind::ImageSearch(d) => {
                    d.name = "Find the confirm purchase button in the shop dialog".into();
                }
                ActionKind::Type { text, .. } => {
                    *text = "Please confirm the purchase after checking the selected inventory count. Save a screenshot of the updated shop dialog, verify the backup completed, and leave a clear note for the next maintenance run.".into();
                }
                _ => {}
            });
        }
        let extra_names = [
            "Monthly stock reconciliation",
            "Capture a screenshot of the returns dashboard",
            "Archive completed purchase records",
            "Recheck low inventory notifications",
            "Prepare the next shift handoff",
            "Nightly backup for the item catalog",
        ];
        let extra_tags = [
            "inventory",
            "screenshots",
            "archive",
            "operations",
            "maintenance",
            "backup",
        ];
        for index in 0..30 {
            let mut extra = Macro::new(
                format!(
                    "{} {:02}",
                    extra_names[index % extra_names.len()],
                    index + 1
                ),
                0,
                Vec::new(),
            );
            extra.tags = vec![extra_tags[index % extra_tags.len()].into()];
            self.workspace.macros.push(extra);
        }
        self.workspace
            .macro_meta
            .sync_selection(macro_idx, &self.workspace.macros[macro_idx]);
    }

    pub fn open_logs_window_for_tests(&mut self) {
        if let Some(action_id) = self.demo_first_action_id() {
            self.run_session.logs_window = Some(action_id);
            self.select_action(action_id);
        }
    }

    pub fn open_yaml_builder_for_tests(&mut self) {
        let selected = self.workspace.macros.get(self.workspace.selected_macro);
        self.macro_yaml_builder.open_builder(selected);
    }

    pub fn open_ai_builder_for_tests(&mut self) {
        self.macro_prompt_builder.open_builder();
    }

    pub fn open_delay_dialog_for_tests(&mut self) {
        self.workspace.macro_meta.open_delay_for_tests();
    }

    /// Show the macro list panel (docs / interaction harnesses).
    pub fn open_macro_list_for_tests(&mut self) {
        self.shell
            .open_macro_right(crate::app_shell::MacroRight::MacroList);
        self.macro_list.open = true;
    }

    pub fn set_macro_list_open_for_tests(&mut self, open: bool) {
        self.macro_list.open = open;
        self.shell.right_open = open;
        if open {
            self.shell.macro_right = crate::app_shell::MacroRight::MacroList;
        }
    }
}
