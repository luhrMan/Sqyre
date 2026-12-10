//! Docs / screenshot helpers for in-memory demo app state.

use crate::app::run::backends::RunState;
use crate::app::run::session::RunSession;
#[cfg(feature = "native-runtime")]
use sqyre_overlay::RecordingOverlay;
use sqyre_ui::action_logs_ui::LogsWindowState;
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::data_editor::DataEditor;
use sqyre_ui::icons::cache::IconCache;
use sqyre_ui::macro_page::meta::MacroMetaUi;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use sqyre_ui::record::chord::ChordRecordUi;
use sqyre_ui::record::macro_record::MacroRecordUi;
use sqyre_ui::settings::SettingsUi;

use crate::app::workspace::Workspace;
use crate::app::SqyreApp;
use crate::services::tray;
use eframe::egui;
use parking_lot::Mutex;
use sqyre_hotkeys::{HotkeyService, MacroRecordBridge, NullHotkeys, ScreenClickBridge};
#[cfg(feature = "native-runtime")]
use sqyre_overlay::MacroOverlay;
use sqyre_persist::UserSettings;
use sqyre_ports::{SharedActionLog, SharedHighlighter, SharedRuntimeVars};
use sqyre_ui::tree::state::TreeState;
use std::sync::Arc;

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

        let broken = db.broken.clone();
        let mut app = Self {
            workspace: Workspace {
                db,
                library: sqyre_persist::Library::new(macros, broken, catalog),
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
            hotkey: crate::app::HotkeyHost {
                hotkeys,
                screen_click,
                macro_record_bridge: MacroRecordBridge::new(),
                pending_hotkey_macros,
                hotkey_repaint,
                #[cfg(feature = "native-runtime")]
                hotkey_focus_tags: crate::hotkeys::focus_tags::HotkeyFocusTagPoller::new(),
                hotkey_chooser: None,
                panic_key_slot: Arc::new(parking_lot::RwLock::new(None)),
                start_when_idle: None,
            },
            chord_record: ChordRecordUi::default(),
            macro_record: MacroRecordUi::default(),
            assets: crate::app::AssetCaches {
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
            overlay: crate::app::OverlayShell {
                hidden_for_recording: false,
                #[cfg(feature = "native-runtime")]
                recording_overlay: RecordingOverlay::new(),
                #[cfg(feature = "native-runtime")]
                click_fx_overlay: crate::overlay::click_fx::ClickFxOverlay::new(),
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                screen_pick: Default::default(),
                #[cfg(feature = "native-runtime")]
                macro_overlay: MacroOverlay::new(),
                #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
                overlay_visibility: sqyre_overlay::OverlayVisibilityPoller::new(
                    crate::overlay::gate_match::match_gate,
                ),
            },
            lifecycle: crate::app::NativeLifecycle {
                tasks: crate::app::BackgroundTasks::default(),
                // Screenshots never run the probe; mark it already finished.
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                portal_probe: crate::app::PortalProbe::finished(),
                #[cfg(feature = "native-runtime")]
                permissions_intro: None,

                instance_lock: None,
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                pending_projection_run: None,
                #[cfg(feature = "native-runtime")]
                hotkeys_deferred: None,
            },
            #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
            quick_access: crate::overlay::quick_access::QuickAccessFan::default(),
            // Match product default so main-window goldens include the Macros sidebar.
            macro_list: sqyre_ui::macro_page::list::MacroListPanel::default(),
            shell: crate::shell::AppShell::default(),

            tray: tray::SystemTray::default(),

            update: crate::services::update::UpdateManager::default(),
        };
        #[cfg(feature = "native-runtime")]
        app.permissions.suppress_for_tests();
        if let Some(m) = app.workspace.library.macros().first() {
            app.workspace.macro_meta.sync_selection(0, m);
        }
        app
    }

    pub fn open_yaml_builder_for_tests(&mut self) {
        let selected = self
            .workspace
            .library
            .macros()
            .get(self.workspace.selected_macro);
        self.macro_yaml_builder.start(selected);
        self.shell.macro_center = crate::shell::MacroCenter::YamlBuilder;
    }

    pub fn open_ai_builder_for_tests(&mut self) {
        self.macro_prompt_builder.start();
        self.shell.macro_center = crate::shell::MacroCenter::AiBuilder;
    }
}
