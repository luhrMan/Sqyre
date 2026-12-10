//! [`SqyreApp`]: the app's state and wiring. Construction lives in `load`,
//! the eframe frame loop in `frame`, teardown in `shutdown`; macro library and
//! tree edits in `edit`, macro runs in `run`.

pub(crate) mod commands;
pub(crate) mod edit;
mod frame;
pub(crate) mod host;
mod load;
pub(crate) mod run;
mod settings_sync;
mod shutdown;
pub(crate) mod status_line;
pub(crate) mod workspace;

#[cfg(feature = "native-runtime")]
use crate::permissions;
use crate::{hotkeys, services, shell, startup};
use eframe::egui;
use parking_lot::Mutex;
use run::session::RunSession;
#[cfg(feature = "native-runtime")]
use sqyre_hotkeys::HotkeyCallbacks;
use sqyre_hotkeys::{HotkeyService, MacroRecordBridge, ScreenClickBridge};
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::command_palette::CommandPaletteUi;
use sqyre_ui::data_editor::DataEditor;
use sqyre_ui::icons::cache::IconCache;
use sqyre_ui::macro_page::prompt_builder::MacroPromptBuilderUi;
use sqyre_ui::macro_page::yaml_builder::MacroYamlBuilderUi;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use sqyre_ui::record::chord::ChordRecordUi;
use sqyre_ui::record::macro_record::MacroRecordUi;
use sqyre_ui::settings::SettingsUi;
use sqyre_ui::tree::state::TreeState;
use std::sync::Arc;
use workspace::Workspace;

/// Results awaited from worker threads, drained on the UI thread each frame.
///
#[derive(Default)]
pub(crate) struct BackgroundTasks {
    /// In-flight automatic backup.
    pub backup:
        Option<std::sync::mpsc::Receiver<Result<std::path::PathBuf, sqyre_persist::BackupError>>>,
    /// Find Pixel color sample taken off the UI thread.
    #[cfg(feature = "native-runtime")]
    pub pixel_sample: Option<
        std::sync::mpsc::Receiver<Result<String, crate::native::pixel_color::PixelColorError>>,
    >,
}

/// Deferred Linux/Wayland startup work.
///
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
#[derive(Default)]
pub(crate) struct PortalProbe {
    /// Background portal ScreenCast probe (must not block startup).
    pub(crate) pending: Option<std::sync::mpsc::Receiver<Result<(), sqyre_ports::CaptureError>>>,
    /// True once the deferred probe has been started (or skipped).
    pub(crate) finished: bool,
    /// Do not start portal ScreenCast before this instant, so the first frames
    /// stay responsive.
    pub(crate) not_before: Option<std::time::Instant>,
}

#[cfg(all(test, feature = "native-runtime", target_os = "linux"))]
impl PortalProbe {
    /// Already-probed state, for harnesses that never start capture.
    pub(crate) fn finished() -> Self {
        Self {
            finished: true,
            ..Self::default()
        }
    }
}

/// Texture / preview caches owned by the app shell.
pub(crate) struct AssetCaches {
    pub icon_cache: IconCache,
    pub preview_tooltips: PreviewTooltipCache,
}

/// Desktop overlay hosts (recording outlines, click FX, macro buttons, pick).
///
/// Field cfgs match the previous flat `SqyreApp` layout; the bundle itself is
/// always present so call sites share one `overlay.` prefix.
pub(crate) struct OverlayShell {
    /// Window was hidden because a point/search-area recording is armed.
    pub(crate) hidden_for_recording: bool,
    /// Outline windows for live search-area selection rect.
    #[cfg(feature = "native-runtime")]
    pub(crate) recording_overlay: sqyre_overlay::RecordingOverlay,
    /// Gold square flash where automated clicks land (Settings → Macros).
    #[cfg(feature = "native-runtime")]
    pub(crate) click_fx_overlay: crate::overlay::click_fx::ClickFxOverlay,
    /// Android: still of the previous app to place a recorded point or search area on.
    #[cfg(all(target_os = "android", feature = "native-runtime"))]
    pub(crate) screen_pick: crate::android::screen_pick::ScreenPick,
    /// Always-on-top floating buttons that start macros.
    #[cfg(feature = "native-runtime")]
    pub(crate) macro_overlay: sqyre_overlay::MacroOverlay,
    /// Image-search visibility gate for overlay buttons.
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub(crate) overlay_visibility: sqyre_overlay::OverlayVisibilityPoller,
}

/// Native startup / process lifecycle owned by the app shell.
///
/// Bundles deferred hotkeys, portal probe, permissions intro, background
/// tasks, instance lock, and import/projection handoff so `SqyreApp` does not
/// keep them as flat siblings. Field cfgs match the previous layout.
pub(crate) struct NativeLifecycle {
    /// Work handed to worker threads and polled each frame (native only).
    pub(crate) tasks: BackgroundTasks,
    /// Deferred Linux/Wayland portal startup.
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    pub(crate) portal_probe: PortalProbe,
    /// First-start permissions popup; `None` once confirmed and every prompt was shown.
    #[cfg(feature = "native-runtime")]
    pub(crate) permissions_intro: Option<permissions::intro::PermissionsIntro>,
    /// Process-wide single-instance lock (held for the app lifetime).
    pub(crate) instance_lock: Option<startup::single_instance::InstanceLock>,
    /// Android: a screen-reading run parked behind the consent modal.
    #[cfg(all(target_os = "android", feature = "native-runtime"))]
    pub(crate) pending_projection_run: Option<run::PendingProjectionRun>,
    /// Hotkeys not started yet: until the first-start permissions popup is confirmed,
    /// and on Wayland until after the ScreenCast picker (evdev fds would steal its clicks).
    #[cfg(feature = "native-runtime")]
    pub(crate) hotkeys_deferred: Option<HotkeyCallbacks>,
}

/// Global hotkey service and related wake / chooser / focus-tag state.
///
/// Recording UIs (`chord_record`, `macro_record`) stay on
/// `SqyreApp` — this nest is the runtime host only.
pub(crate) struct HotkeyHost {
    pub(crate) hotkeys: Box<dyn HotkeyService>,
    pub(crate) screen_click: ScreenClickBridge,
    pub(crate) macro_record_bridge: MacroRecordBridge,
    /// Macro names requested by the hotkey thread (drained each frame).
    pub(crate) pending_hotkey_macros: Arc<Mutex<Vec<String>>>,
    /// egui context for waking the UI when a hotkey queues a macro while idle/unfocused.
    pub(crate) hotkey_repaint: Arc<Mutex<Option<egui::Context>>>,
    /// Auto-select Program macro tags for hotkeys while that program owns focus.
    #[cfg(feature = "native-runtime")]
    pub(crate) hotkey_focus_tags: hotkeys::focus_tags::HotkeyFocusTagPoller,
    /// Near-cursor menu when multiple macros share a hotkey chord.
    pub(crate) hotkey_chooser: Option<hotkeys::chooser::HotkeyChooserState>,
    /// Live panic-key name shared with the global hotkey hook; synced from
    /// settings each frame so edits apply without restarting the hook.
    pub(crate) panic_key_slot: Arc<parking_lot::RwLock<Option<sqyre_domain::Key>>>,
    /// Macro to start once the current run stops (chooser pick while busy).
    pub(crate) start_when_idle: Option<String>,
}

pub(crate) struct SqyreApp {
    pub(crate) workspace: Workspace,
    pub(crate) run_session: RunSession,
    pub(crate) tree: TreeState,
    /// Global hotkey service, bridges, chooser, and wake slots.
    pub(crate) hotkey: HotkeyHost,
    pub(crate) chord_record: ChordRecordUi,
    pub(crate) macro_record: MacroRecordUi,
    /// Texture / preview caches for chrome and tooltips.
    pub(crate) assets: AssetCaches,
    pub(crate) add_action_picker: AddActionPicker,
    pub(crate) command_palette: CommandPaletteUi,
    pub(crate) data_editor: DataEditor,
    pub(crate) settings_ui: SettingsUi,
    /// Settings → Permissions (OS permission probes).
    #[cfg(feature = "native-runtime")]
    pub(crate) permissions: permissions::panel::PermissionsPanel,
    pub(crate) variables_panel: sqyre_ui::variables_panel::VariablesPanelUi,
    pub(crate) macro_prompt_builder: MacroPromptBuilderUi,
    pub(crate) macro_yaml_builder: MacroYamlBuilderUi,
    /// Recording / click-FX / macro-button / screen-pick overlay hosts.
    pub(crate) overlay: OverlayShell,
    /// Native startup / process lifecycle (tasks, portal, permissions, import).
    pub(crate) lifecycle: NativeLifecycle,
    /// Edge hub radial fan animation state.
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub(crate) quick_access: crate::overlay::quick_access::QuickAccessFan,
    /// Left macro-list panel (open, filter, delete confirm).
    pub(crate) macro_list: sqyre_ui::macro_page::list::MacroListPanel,
    /// Shared push-panel shell (Main / Data Editor / Settings).
    pub(crate) shell: shell::AppShell,
    /// System tray icon and its Focus / Hide / Quit menu.
    pub(crate) tray: services::tray::SystemTray,
    /// Background update check / download (native only).
    pub(crate) update: services::update::UpdateManager,
}
