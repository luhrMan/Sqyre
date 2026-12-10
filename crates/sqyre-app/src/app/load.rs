//! Building [`SqyreApp`] at startup: settings, hotkeys, database, platform
//! warnings, and the deferred hotkey / update-check work that follows.

use super::run::backends::RunState;
use super::run::session::RunSession;
use super::workspace::Workspace;
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
use super::PortalProbe;
use super::{AssetCaches, BackgroundTasks, HotkeyHost, NativeLifecycle, OverlayShell, SqyreApp};
#[cfg(feature = "native-runtime")]
use crate::permissions;
use crate::{services, shell};
use eframe::egui;
use parking_lot::Mutex;
use sqyre_hotkeys::{default_hotkeys, HotkeyCallbacks};
use sqyre_persist::{Database, ProgramCatalog, UserSettings};
use sqyre_ports::{SharedActionLog, SharedHighlighter, SharedRuntimeVars};
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::command_palette::CommandPaletteUi;
use sqyre_ui::data_editor::DataEditor;
use sqyre_ui::host::catalog_seed::{prepare_catalog, seed_fresh_catalog};
use sqyre_ui::icons::cache::IconCache;
use sqyre_ui::macro_page::meta::MacroMetaUi;
use sqyre_ui::macro_page::prompt_builder::MacroPromptBuilderUi;
use sqyre_ui::macro_page::yaml_builder::MacroYamlBuilderUi;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use sqyre_ui::record::chord::ChordRecordUi;
use sqyre_ui::record::macro_record::MacroRecordUi;
use sqyre_ui::settings::SettingsUi;
use sqyre_ui::tree::state::TreeState;
use std::sync::Arc;

/// Install the global Rayon pool from user settings (once per process).
#[cfg(feature = "native-runtime")]
fn apply_worker_thread_pool(worker_threads: i32) {
    let n = sqyre_persist::bounds::worker_threads().clamp(worker_threads) as usize;
    match rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .build_global()
    {
        Ok(()) => {}
        Err(e) => sqyre_ui::host::log::warn(format!("worker thread pool already set: {e}")),
    }
}

/// Hold hotkeys back while the first-start permissions popup is up, and on Wayland until
/// the deferred ScreenCast picker has closed.
#[cfg(feature = "native-runtime")]
fn defer_hotkeys_at_startup(intro_pending: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        intro_pending || sqyre_ports::shared_capturer_open_may_block()
    }
    #[cfg(not(target_os = "linux"))]
    {
        intro_pending
    }
}

impl SqyreApp {
    pub(crate) fn load() -> Self {
        #[cfg(feature = "native-runtime")]
        sqyre_capture::wire_ports_capture_status();
        super::host::install();
        let settings = UserSettings::load_default().unwrap_or_else(|e| {
            sqyre_ui::host::log::warn(format!("failed to load settings: {e}"));
            let mut s = UserSettings::default();
            // Same as load_from_path: clamp seeds the Quick Access hub on first run.
            s.clamp();
            s
        });
        settings.apply_sqyre_dir_override();
        settings.apply_backup_dir_override();
        #[cfg(feature = "native-runtime")]
        apply_worker_thread_pool(settings.runtime.worker_threads);

        let (mut hotkeys, continue_wait, screen_click, macro_record_bridge, macro_hotkeys) =
            default_hotkeys();
        #[cfg(all(feature = "native-runtime", target_os = "linux"))]
        {
            screen_click.set_absolute_pos(sqyre_ports::portal_cursor_position);
        }
        let run = RunState::default();
        let stop = run.stop.clone();
        #[cfg(target_os = "android")]
        {
            sqyre_android::set_stop_handler({
                let stop = stop.clone();
                Arc::new(move || stop.request_stop())
            });
            sqyre_android::set_continue_handler({
                let continue_wait = continue_wait.clone();
                Arc::new(move || continue_wait.signal_continue())
            });
            #[cfg(feature = "native-runtime")]
            crate::app::run::install_android_overlay_run();
        }
        #[cfg(not(any(
            feature = "native-runtime",
            target_os = "windows",
            target_os = "android"
        )))]
        let _ = continue_wait;
        let pending_hotkey_macros = Arc::new(Mutex::new(Vec::new()));
        let pending_for_cb = Arc::clone(&pending_hotkey_macros);
        let hotkey_repaint = Arc::new(Mutex::new(None::<egui::Context>));
        let repaint_for_cb = Arc::clone(&hotkey_repaint);
        let panic_key_slot = Arc::new(parking_lot::RwLock::new(settings.runtime.panic_key.clone()));

        let hotkey_callbacks = HotkeyCallbacks {
            on_escape_stop: Arc::new(move || stop.request_stop()),
            on_failsafe: Arc::new(|| {
                sqyre_ui::host::log::warn(format!(
                    "failsafe {} — exiting",
                    sqyre_hotkeys::FAILSAFE_LABEL
                ));
                sqyre_input::release_held_inputs();
                std::process::exit(0);
            }),
            on_macro_hotkey: Arc::new(move |name| {
                crate::hotkeys::wake::queue_macro_hotkey(&pending_for_cb, &repaint_for_cb, name);
            }),
            on_warn: Arc::new(sqyre_ui::host::log::warn),
            panic_key: Arc::clone(&panic_key_slot),
        };
        #[cfg(feature = "native-runtime")]
        let permissions_intro = (!settings.runtime.permissions_intro_done)
            .then(permissions::intro::PermissionsIntro::new);
        #[cfg(feature = "native-runtime")]
        let hotkeys_deferred = if defer_hotkeys_at_startup(permissions_intro.is_some()) {
            Some(hotkey_callbacks)
        } else {
            if let Err(e) = hotkeys.start(hotkey_callbacks) {
                sqyre_ui::host::log::warn(format!("failed to start global hotkeys: {e}"));
            }
            None
        };
        #[cfg(not(feature = "native-runtime"))]
        if let Err(e) = hotkeys.start(hotkey_callbacks) {
            sqyre_ui::host::log::warn(format!("failed to start global hotkeys: {e}"));
        }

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

        let (db, macros, catalog, load_error) = match Database::load_default() {
            Ok(mut db) => {
                let mut catalog = Arc::unwrap_or_clone(db.program_catalog().unwrap_or_default());
                let mut macros: Vec<_> = db.macros.values().cloned().collect();
                macros
                    .sort_by(|a, b| sqyre_ui::macro_page::meta::cmp_display_name(&a.name, &b.name));
                prepare_catalog(&mut catalog, &mut db);
                let load_error = (!db.broken.is_empty()).then(|| {
                    db.broken
                        .iter()
                        .map(|(name, b)| format!("macro \"{name}\" does not load: {}", b.error))
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                (db, macros, catalog, load_error)
            }
            Err(e) => {
                let mut catalog = ProgramCatalog::default();
                seed_fresh_catalog(&mut catalog);
                (
                    Database::default(),
                    Vec::new(),
                    catalog,
                    Some(e.to_string()),
                )
            }
        };

        let platform_warning = {
            #[cfg(feature = "native-runtime")]
            {
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                {
                    // Initialize the shared OCR engine (embedded models).
                    let ocr_warning = match sqyre_vision::shared_ocrs() {
                        Ok(_) => None,
                        Err(e) => {
                            let warning = format!(
                                "OCR unavailable: {}",
                                sqyre_ui::widgets::status_banner::user_error_detail(&e)
                            );
                            sqyre_ui::host::log::warn(&warning);
                            Some(warning)
                        }
                    };
                    #[cfg(target_os = "linux")]
                    {
                        sqyre_ports::linux_session_capture_warning().or(ocr_warning)
                    }
                    #[cfg(target_os = "windows")]
                    {
                        ocr_warning
                    }
                }
                #[cfg(not(any(target_os = "linux", target_os = "windows")))]
                {
                    None
                }
            }
            #[cfg(not(feature = "native-runtime"))]
            {
                None
            }
        };

        let mut app = Self {
            workspace: Workspace {
                db,
                macros,
                catalog,
                load_error,
                platform_warning,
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
                logs_state: sqyre_ui::action_logs_ui::LogsWindowState::default(),
                run_prompt: sqyre_ui::run::prompt::RunPromptHost::default(),
            },
            tree: TreeState::default(),
            hotkey: HotkeyHost {
                hotkeys,
                screen_click,
                macro_record_bridge,
                pending_hotkey_macros,
                hotkey_repaint,
                #[cfg(feature = "native-runtime")]
                hotkey_focus_tags: crate::hotkeys::focus_tags::HotkeyFocusTagPoller::new(),
                hotkey_chooser: None,
                panic_key_slot,
                start_when_idle: None,
            },
            chord_record: ChordRecordUi::default(),
            macro_record: MacroRecordUi::default(),
            assets: AssetCaches {
                icon_cache: IconCache::new(),
                preview_tooltips: PreviewTooltipCache::new(),
            },
            add_action_picker,
            command_palette: CommandPaletteUi::default(),
            data_editor: DataEditor::default(),
            settings_ui,
            #[cfg(feature = "native-runtime")]
            permissions: Default::default(),
            variables_panel: sqyre_ui::variables_panel::VariablesPanelUi::default(),
            macro_prompt_builder: MacroPromptBuilderUi::default(),
            macro_yaml_builder: MacroYamlBuilderUi::default(),
            overlay: OverlayShell {
                hidden_for_recording: false,
                #[cfg(feature = "native-runtime")]
                recording_overlay: sqyre_overlay::RecordingOverlay::new(),
                #[cfg(feature = "native-runtime")]
                click_fx_overlay: crate::overlay::click_fx::ClickFxOverlay::new(),
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                screen_pick: Default::default(),
                #[cfg(feature = "native-runtime")]
                macro_overlay: sqyre_overlay::MacroOverlay::new(),
                #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
                overlay_visibility: sqyre_overlay::OverlayVisibilityPoller::new(
                    crate::overlay::gate_match::match_gate,
                ),
            },
            lifecycle: NativeLifecycle {
                tasks: BackgroundTasks::default(),
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                portal_probe: PortalProbe::default(),
                #[cfg(feature = "native-runtime")]
                permissions_intro,

                instance_lock: None,
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                pending_projection_run: None,
                #[cfg(feature = "native-runtime")]
                hotkeys_deferred,
            },
            #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
            quick_access: crate::overlay::quick_access::QuickAccessFan::default(),
            macro_list: sqyre_ui::macro_page::list::MacroListPanel::default(),
            shell: shell::AppShell::default(),

            tray: services::tray::SystemTray::default(),

            update: services::update::UpdateManager::default(),
        };
        app.shell = shell::AppShell::from_settings(&app.settings_ui.settings().ui);
        #[cfg(all(
            feature = "native-runtime",
            any(target_os = "linux", target_os = "windows")
        ))]
        app.overlay
            .macro_overlay
            .set_run_stop(app.run_session.state.stop.clone());
        if app.settings_ui.settings().runtime.restore_last_macro {
            let last_selected = app
                .settings_ui
                .settings()
                .runtime
                .last_selected_macro
                .clone();
            app.select_macro_by_name(&last_selected);
        }
        app.refresh_macro_hotkey_bindings();

        app.maybe_start_update_check();
        app
    }

    #[cfg(feature = "native-runtime")]
    pub(crate) fn start_deferred_hotkeys(&mut self) {
        let Some(callbacks) = self.lifecycle.hotkeys_deferred.take() else {
            return;
        };
        if let Err(e) = self.hotkey.hotkeys.start(callbacks) {
            sqyre_ui::host::log::warn(format!("failed to start global hotkeys: {e}"));
        }
    }

    /// Start a background update check when the preference is on.
    fn maybe_start_update_check(&mut self) {
        let settings = self.settings_ui.settings();
        if !settings.data.auto_update_check {
            return;
        }
        let interval_hours = settings.data.update_check_interval_hours;
        let include_prerelease = settings.data.update_include_prerelease;
        // `0` checks on every launch; otherwise skip until the interval elapses.
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if interval_hours > 0 && settings.data.last_update_check_unix > 0 {
            let elapsed_secs = now_unix - settings.data.last_update_check_unix;
            if elapsed_secs < interval_hours as i64 * 3600 {
                return;
            }
        }
        if interval_hours > 0 {
            self.settings_ui.settings_mut().data.last_update_check_unix = now_unix;
            self.settings_ui.save_or_warn("last update check");
        }
        self.update.start_check(include_prerelease);
    }
}
