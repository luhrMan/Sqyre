//! egui shell: load macros from `~/.sqyre`.

mod action_logs_ui;
mod action_tooltip;
mod add_action;
mod app_backends;
mod app_macro_ops;
mod app_run;
#[cfg(any(all(target_os = "android", feature = "native-runtime"), test))]
mod app_shot;
mod assets;
mod catalog;
mod chord_record;
#[cfg(feature = "native-runtime")]
mod click_fx;
#[cfg(feature = "native-runtime")]
mod collection_capture;
mod command_palette;
mod data_editor;
mod data_editor_preview;
mod demo_icons;
#[cfg(target_os = "linux")]
mod desktop_entry;
#[cfg(feature = "native-runtime")]
mod diag;
#[cfg(any(
    test,
    target_os = "windows",
    all(target_os = "linux", feature = "native-runtime")
))]
mod egui_keys;
mod file_dialogs;
mod focus_nav;
mod help_text;
mod hotkey_chooser;
#[cfg(feature = "native-runtime")]
mod hotkey_focus_tags;
mod hotkey_record;
pub mod test_fixture;
mod test_scaffolding;

mod hotkey_wake;
mod icon_cache;
mod icon_variants;
mod image_view;
mod key_record;
#[cfg(all(target_os = "linux", feature = "native-runtime"))]
mod linux_focused_keys;
mod log;
mod macro_meta;
mod macro_prompt_builder;
mod macro_record;
mod macro_yaml_builder;
#[cfg(feature = "native-runtime")]
mod mem_diag;
mod model_icons;
#[cfg(feature = "native-runtime")]
mod native_capture;
/// Phosphor overlay icon catalog + paint helpers (lives in `sqyre-overlay`).
mod overlay_icons {
    pub use sqyre_overlay::{
        glyph_font_id, register_phosphor_family, resolve, show_icon_picker_grid,
        style_preview_button, OverlayPaintStyle, DEFAULT_ICON_ID,
    };
}
mod overlay_chrome;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
mod overlay_context;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
mod overlay_visibility;
mod paint_ctx;
mod paint_metrics;
#[cfg(feature = "native-runtime")]
mod permissions_intro;
#[cfg(feature = "native-runtime")]
mod permissions_panel;
mod pickers;
#[cfg(feature = "native-runtime")]
mod pixel_color;
#[cfg(feature = "native-runtime")]
mod preview_tooltip;
#[cfg(not(feature = "native-runtime"))]
#[path = "preview_tooltip_stub.rs"]
mod preview_tooltip;
mod quick_access;
mod recorded_action;
#[cfg(feature = "native-runtime")]
mod recording_overlay;
mod run_prompt;
mod run_session;
#[cfg(all(target_os = "android", feature = "native-runtime"))]
mod screen_pick;
#[cfg(any(all(target_os = "android", feature = "native-runtime"), test))]
mod screen_pick_chrome;
mod settings;

mod single_instance;

mod sound;
mod status_banner;
pub mod theme;

mod app_shell;
mod tray;
mod tree_chrome;
mod tree_clipboard;
mod tree_dnd;
mod tree_history;
mod tree_state;
mod tree_swipe;
mod ui_macro_list;
mod ui_macro_tree;
mod ui_overlays;
mod ui_toolbar;

mod update;
mod var_pills;
mod variables_panel;
mod widgets;
#[cfg(target_os = "windows")]
mod win_focused_keys;

mod window_frame;
mod window_types;
mod workspace;

pub use settings::SettingsUi;

use add_action::AddActionPicker;
use app_backends::RunState;
use catalog::{apply_main_monitor_resolution, ensure_general_program_seeded, prepare_catalog};
use command_palette::CommandPaletteUi;
use data_editor::DataEditor;
use eframe::egui;
use hotkey_record::HotkeyRecordUi;
use icon_cache::IconCache;
use key_record::KeyRecordUi;
use macro_meta::MacroMetaUi;
use macro_prompt_builder::MacroPromptBuilderUi;
use macro_record::MacroRecordUi;
use macro_yaml_builder::MacroYamlBuilderUi;
use parking_lot::Mutex;
use preview_tooltip::PreviewTooltipCache;
use run_session::RunSession;
use sqyre_hotkeys::{
    default_hotkeys, HotkeyCallbacks, HotkeyService, MacroRecordBridge, ScreenClickBridge,
};
use sqyre_persist::{CatalogView, Database, ProgramCatalog, UserSettings};
use sqyre_ports::{SharedActionLog, SharedHighlighter, SharedRuntimeVars};
use std::sync::Arc;
use tree_state::TreeState;
use workspace::Workspace;

/// Install the global Rayon pool from user settings (once per process).
#[cfg(feature = "native-runtime")]
fn apply_worker_thread_pool(worker_threads: i32) {
    let n = worker_threads.clamp(
        sqyre_persist::MIN_WORKER_THREADS,
        sqyre_persist::available_worker_threads(),
    ) as usize;
    match rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .build_global()
    {
        Ok(()) => {}
        Err(e) => crate::log::warn(format!("worker thread pool already set: {e}")),
    }
}

/// Launch the desktop shell (single-instance lock, tray, fonts).
pub fn run() -> eframe::Result<()> {
    run_with(native_options())
}

/// Android entry point, called by `android-activity` on its main thread.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Some(home) = app.internal_data_path() {
        sqyre_persist::set_home_dir(home);
    }
    let mut options = native_options();
    options.android_app = Some(app);
    if let Err(e) = run_with(options) {
        crate::log::warn(format!("eframe exited with error: {e}"));
    }
}

fn native_options() -> eframe::NativeOptions {
    // Saved geometry needs the settings file before eframe owns the viewport.
    let saved_window = UserSettings::load_default().unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: {
            let mut builder = egui::ViewportBuilder::default()
                .with_min_inner_size([100.0, 100.0])
                .with_title(sqyre_ports::APP_NAME)
                .with_app_id(assets::APP_ID)
                .with_icon(assets::app_icon())
                .with_decorations(saved_window.ui.window_decorations)
                .with_resizable(true);
            builder = if saved_window.ui.window_width > 0.0 && saved_window.ui.window_height > 0.0 {
                builder
                    .with_inner_size([saved_window.ui.window_width, saved_window.ui.window_height])
            } else {
                builder.with_inner_size([960.0, 640.0])
            };
            if let (Some(x), Some(y)) = (saved_window.ui.window_pos_x, saved_window.ui.window_pos_y)
            {
                builder = builder.with_position([x, y]);
            }
            if saved_window.ui.window_maximized {
                builder = builder.with_maximized(true);
            }
            let builder = builder;
            // wgpu deferred overlay viewports inherit transparency from the root GL/VK config.
            #[cfg(target_os = "linux")]
            let builder = builder.with_transparent(true);
            builder
        },
        // wgpu's DX12 HWND swapchain has no per-pixel alpha; glow + DWM blur-behind
        // is required for deferred overlay button transparency (egui#3632).
        // Linux Wayland: glow cannot create transparent deferred viewports; wgpu does.
        #[cfg(target_os = "windows")]
        renderer: eframe::Renderer::Glow,
        #[cfg(target_os = "linux")]
        renderer: eframe::Renderer::Wgpu,
        // GLES works on every device; wgpu picks Vulkan, which crashes the emulator's
        // SwiftShader host renderer and is unreliable on older phone drivers.
        #[cfg(target_os = "android")]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // Native Wayland: winit's set_visible / set_outer_position are no-ops, so tray-hide
    // cannot unmap the root window (the old 1×1 off-screen hack left an Alt-Tab skeleton)
    // and X11 window-type / SKIP_TASKBAR hints never apply to overlay viewports.
    // Prefer XWayland whenever DISPLAY is available (normal GNOME/Plasma/Cosmic sessions).
    #[cfg(target_os = "linux")]
    let mut options = options;
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            builder.with_x11();
        }));
        #[cfg(feature = "native-runtime")]
        sqyre_ports::note("ui: X11/XWayland event loop (tray hide + overlay Alt-Tab)");
    }
    options
}

/// egui leaves the X11 WM_CLASS instance empty. Set both strings to the desktop id
/// so XWayland's toplevel app id matches `com.sqyre.app.desktop`.
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
fn publish_x11_wm_class(window: Option<&std::sync::Arc<winit::window::Window>>) {
    let Some(window) = window else {
        return;
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let xid = match handle.as_raw() {
        RawWindowHandle::Xlib(h) => h.window,
        RawWindowHandle::Xcb(h) => u64::from(h.window.get()),
        _ => return,
    };
    sqyre_capture::set_wm_class(xid, assets::APP_ID);
}

fn run_with(options: eframe::NativeOptions) -> eframe::Result<()> {
    let _ = sqyre_persist::initialize_directories();
    #[cfg(feature = "native-runtime")]
    {
        crate::app_backends::tune_process_heap();
        diag::install(sqyre_persist::sqyre_dir());
    }
    sqyre_update::cleanup_stale_update();
    #[cfg(target_os = "linux")]
    desktop_entry::install();
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    sqyre_capture::linux::app_scope::enter_app_scope(assets::APP_ID);
    // Before eframe starts GlobalShortcuts. The first portal method on the
    // shared connection freezes the app id the COSMIC permission dialog shows.
    #[cfg(all(
        feature = "native-runtime",
        feature = "portal-capture",
        target_os = "linux"
    ))]
    sqyre_capture::linux::wayland::register_portal_app_now();
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    install_x11_secondary_error_hook();

    let instance_lock = match single_instance::try_acquire() {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            crate::log::warn("Sqyre is already running");
            std::process::exit(0);
        }
        Err(e) => {
            crate::log::warn(format!("failed to acquire instance lock: {e}"));
            std::process::exit(1);
        }
    };

    let instance_lock = std::rc::Rc::new(std::cell::Cell::new(instance_lock));
    let launch = |options: eframe::NativeOptions| {
        let instance_lock = instance_lock.clone();
        eframe::run_native(
            assets::APP_ID,
            options,
            Box::new(move |cc| {
                let mut app = SqyreApp::load();
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                publish_x11_wm_class(cc.winit_window());
                app.lifecycle.instance_lock = instance_lock.take();
                SettingsUi::install_fonts(&cc.egui_ctx, app.settings_ui.settings());
                SettingsUi::apply_appearance(&cc.egui_ctx, app.settings_ui.settings());
                app.bind_hotkey_repaint(cc.egui_ctx.clone());
                app.tray =
                    tray::SystemTray::install(cc.egui_ctx.clone(), cc.winit_window().cloned());
                #[cfg(not(target_os = "android"))]
                if app.settings_ui.settings().data.start_minimized {
                    app.tray.hide_at_start(&cc.egui_ctx);
                }
                Ok(Box::new(app))
            }),
        )
    };
    #[cfg(target_os = "windows")]
    let result = match launch(options) {
        Err(e) if is_gl_startup_error(&e) => {
            // VMs / RDP / basic display drivers often expose only GDI's GL 1.1;
            // wgpu (DX12, WARP fallback) still runs, with opaque overlay buttons.
            crate::log::warn(format!("OpenGL unavailable ({e}); falling back to wgpu"));
            let mut options = native_options();
            options.renderer = eframe::Renderer::Wgpu;
            launch(options)
        }
        other => other,
    };
    #[cfg(not(target_os = "windows"))]
    let result = launch(options);
    #[cfg(feature = "native-runtime")]
    sqyre_ports::mark_site("app:run_native:returned");
    result
}

/// Glow failed before the app was created (no usable OpenGL 2.0+ context).
#[cfg(target_os = "windows")]
fn is_gl_startup_error(e: &eframe::Error) -> bool {
    matches!(
        e,
        eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..)
    )
}

/// Handle `--version` / `--help` before starting the GUI.
///
/// Returns `true` when the process should exit without opening a window.
pub fn handle_cli_args() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    handle_cli_args_from(&args)
}

/// Parse CLI flags (tests pass argv without `argv[0]`).
pub(crate) fn handle_cli_args_from(args: &[String]) -> bool {
    let Some(arg) = args.first().map(String::as_str) else {
        return false;
    };
    match arg {
        "--version" | "-V" => {
            println!("{}", crate::update::SQYRE_VERSION);
            true
        }
        "--help" | "-h" => {
            println!("Sqyre — desktop macro automation");
            println!("Usage: sqyre [--version | --help]");
            true
        }
        _ => false,
    }
}

/// Keep winit from storing X errors that originate on Sqyre's secondary Displays.
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
fn install_x11_secondary_error_hook() {
    winit::platform::x11::register_xlib_error_hook(Box::new(|display, _event| {
        sqyre_capture::owns_secondary_x_display(display)
    }));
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

/// Results awaited from worker threads, drained on the UI thread each frame.
///
#[derive(Default)]
pub(crate) struct BackgroundTasks {
    /// In-flight automatic backup.
    pub backup:
        Option<std::sync::mpsc::Receiver<Result<std::path::PathBuf, sqyre_persist::BackupError>>>,
    /// Find Pixel color sample taken off the UI thread.
    #[cfg(feature = "native-runtime")]
    pub pixel_sample:
        Option<std::sync::mpsc::Receiver<Result<String, crate::pixel_color::PixelColorError>>>,
}

/// Deferred Linux/Wayland startup work.
///
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
#[derive(Default)]
pub(crate) struct PortalProbe {
    /// Background portal ScreenCast probe (must not block startup).
    pending: Option<std::sync::mpsc::Receiver<Result<(), sqyre_ports::CaptureError>>>,
    /// True once the deferred probe has been started (or skipped).
    finished: bool,
    /// Do not start portal ScreenCast before this instant, so the first frames
    /// stay responsive.
    not_before: Option<std::time::Instant>,
}

#[cfg(all(feature = "native-runtime", target_os = "linux"))]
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
    pub(crate) recording_overlay: crate::recording_overlay::RecordingOverlay,
    /// Gold square flash where automated clicks land (Settings → Macros).
    #[cfg(feature = "native-runtime")]
    pub(crate) click_fx_overlay: click_fx::ClickFxOverlay,
    /// Android: still of the previous app to place a recorded point or search area on.
    #[cfg(all(target_os = "android", feature = "native-runtime"))]
    pub(crate) screen_pick: crate::screen_pick::ScreenPick,
    /// Always-on-top floating buttons that start macros.
    #[cfg(feature = "native-runtime")]
    pub(crate) macro_overlay: sqyre_overlay::MacroOverlay,
    /// Image-search visibility gate for overlay buttons.
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub(crate) overlay_visibility: overlay_visibility::OverlayVisibilityPoller,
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
    pub(crate) permissions_intro: Option<permissions_intro::PermissionsIntro>,
    /// Process-wide single-instance lock (held for the app lifetime).
    pub(crate) instance_lock: Option<single_instance::InstanceLock>,
    /// Android: a screen-reading run parked behind the consent modal.
    #[cfg(all(target_os = "android", feature = "native-runtime"))]
    pub(crate) pending_projection_run: Option<app_run::PendingProjectionRun>,
    /// Hotkeys not started yet: until the first-start permissions popup is confirmed,
    /// and on Wayland until after the ScreenCast picker (evdev fds would steal its clicks).
    #[cfg(feature = "native-runtime")]
    pub(crate) hotkeys_deferred: Option<HotkeyCallbacks>,
}

/// Global hotkey service and related wake / chooser / focus-tag state.
///
/// Recording UIs (`hotkey_record`, `key_record`, `macro_record`) stay on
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
    pub(crate) hotkey_focus_tags: hotkey_focus_tags::HotkeyFocusTagPoller,
    /// Near-cursor menu when multiple macros share a hotkey chord.
    pub(crate) hotkey_chooser: Option<hotkey_chooser::HotkeyChooserState>,
    /// Live panic-key name shared with the global hotkey hook; synced from
    /// settings each frame so edits apply without restarting the hook.
    pub(crate) panic_key_slot: Arc<parking_lot::RwLock<String>>,
    /// Macro to start once the current run stops (chooser pick while busy).
    pub(crate) start_when_idle: Option<String>,
}

pub struct SqyreApp {
    pub(crate) workspace: Workspace,
    pub(crate) run_session: RunSession,
    pub(crate) tree: TreeState,
    /// Global hotkey service, bridges, chooser, and wake slots.
    hotkey: HotkeyHost,
    hotkey_record: HotkeyRecordUi,
    key_record: KeyRecordUi,
    macro_record: MacroRecordUi,
    /// Texture / preview caches for chrome and tooltips.
    assets: AssetCaches,
    add_action_picker: AddActionPicker,
    command_palette: CommandPaletteUi,
    data_editor: DataEditor,
    settings_ui: SettingsUi,
    variables_panel: variables_panel::VariablesPanelUi,
    macro_prompt_builder: MacroPromptBuilderUi,
    macro_yaml_builder: MacroYamlBuilderUi,
    /// Recording / click-FX / macro-button / screen-pick overlay hosts.
    overlay: OverlayShell,
    /// Native startup / process lifecycle (tasks, portal, permissions, import).
    lifecycle: NativeLifecycle,
    /// Edge hub radial fan animation state.
    quick_access: quick_access::QuickAccessFan,
    /// Left macro-list panel (open, filter, delete confirm).
    macro_list: crate::ui_macro_list::MacroListPanel,
    /// Shared push-panel shell (Main / Data Editor / Settings).
    shell: app_shell::AppShell,

    tray: tray::SystemTray,
    /// Main-viewport size tracker for proportional floating-dialog scale.
    viewport_scale: crate::widgets::ViewportScaleState,
    /// Background update check / download (native only).
    update: update::UpdateManager,
}

impl SqyreApp {
    fn load() -> Self {
        #[cfg(feature = "native-runtime")]
        sqyre_capture::wire_ports_capture_status();
        let settings = UserSettings::load_default().unwrap_or_else(|e| {
            crate::log::warn(format!("failed to load settings: {e}"));
            let mut s = UserSettings::default();
            // Same as load_from_path: clamp seeds the Quick Access hub on first run.
            s.clamp();
            s
        });
        settings.apply_sqyre_dir_override();
        settings.apply_backup_dir_override();
        SettingsUi::apply_action_colors(&settings);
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
            crate::app_run::install_android_overlay_run();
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
                crate::log::warn(format!(
                    "failsafe {} — exiting",
                    sqyre_hotkeys::FAILSAFE_LABEL
                ));
                sqyre_input::release_held_inputs();
                std::process::exit(0);
            }),
            on_macro_hotkey: Arc::new(move |name| {
                crate::hotkey_wake::queue_macro_hotkey(&pending_for_cb, &repaint_for_cb, name);
            }),
            on_warn: Arc::new(crate::log::warn),
            panic_key: Arc::clone(&panic_key_slot),
        };
        #[cfg(feature = "native-runtime")]
        let permissions_intro = (!settings.runtime.permissions_intro_done)
            .then(permissions_intro::PermissionsIntro::new);
        #[cfg(feature = "native-runtime")]
        let hotkeys_deferred = if defer_hotkeys_at_startup(permissions_intro.is_some()) {
            Some(hotkey_callbacks)
        } else {
            if let Err(e) = hotkeys.start(hotkey_callbacks) {
                crate::log::warn(format!("failed to start global hotkeys: {e}"));
            }
            None
        };
        #[cfg(not(feature = "native-runtime"))]
        if let Err(e) = hotkeys.start(hotkey_callbacks) {
            crate::log::warn(format!("failed to start global hotkeys: {e}"));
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

        let (db, macros, catalog, load_error) = match Database::load_default_with_warnings() {
            Ok((mut db, load_warnings)) => {
                let mut catalog = Arc::unwrap_or_clone(db.program_catalog().unwrap_or_default());
                let mut macros: Vec<_> = db.macros.values().cloned().collect();
                macros.sort_by(|a, b| crate::macro_meta::cmp_display_name(&a.name, &b.name));
                let _ = prepare_catalog(&mut catalog, &mut db);
                let load_error = if load_warnings.is_empty() {
                    None
                } else {
                    Some(load_warnings.join("\n"))
                };
                (db, macros, catalog, load_error)
            }
            Err(e) => {
                let mut catalog = ProgramCatalog::default();
                apply_main_monitor_resolution(&mut catalog);
                let _ = ensure_general_program_seeded(&mut catalog);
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
                                crate::status_banner::user_error_detail(&e)
                            );
                            crate::log::warn(&warning);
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
                logs_state: action_logs_ui::LogsWindowState::default(),
                run_prompt: crate::run_prompt::RunPromptHost::default(),
            },
            tree: TreeState::default(),
            hotkey: HotkeyHost {
                hotkeys,
                screen_click,
                macro_record_bridge,
                pending_hotkey_macros,
                hotkey_repaint,
                #[cfg(feature = "native-runtime")]
                hotkey_focus_tags: hotkey_focus_tags::HotkeyFocusTagPoller::new(),
                hotkey_chooser: None,
                panic_key_slot,
                start_when_idle: None,
            },
            hotkey_record: HotkeyRecordUi::default(),
            key_record: KeyRecordUi::default(),
            macro_record: MacroRecordUi::default(),
            assets: AssetCaches {
                icon_cache: IconCache::new(),
                preview_tooltips: PreviewTooltipCache::new(),
            },
            add_action_picker,
            command_palette: CommandPaletteUi::default(),
            data_editor: DataEditor::default(),
            settings_ui,
            variables_panel: variables_panel::VariablesPanelUi::default(),
            macro_prompt_builder: MacroPromptBuilderUi::default(),
            macro_yaml_builder: MacroYamlBuilderUi::default(),
            overlay: OverlayShell {
                hidden_for_recording: false,
                #[cfg(feature = "native-runtime")]
                recording_overlay: recording_overlay::RecordingOverlay::new(),
                #[cfg(feature = "native-runtime")]
                click_fx_overlay: click_fx::ClickFxOverlay::new(),
                #[cfg(all(target_os = "android", feature = "native-runtime"))]
                screen_pick: Default::default(),
                #[cfg(feature = "native-runtime")]
                macro_overlay: sqyre_overlay::MacroOverlay::new(),
                #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
                overlay_visibility: overlay_visibility::OverlayVisibilityPoller::new(),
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
            quick_access: quick_access::QuickAccessFan::default(),
            macro_list: crate::ui_macro_list::MacroListPanel::default(),
            shell: app_shell::AppShell::default(),

            tray: tray::SystemTray::default(),
            viewport_scale: crate::widgets::ViewportScaleState::default(),

            update: update::UpdateManager::default(),
        };
        app.shell = app_shell::AppShell::from_settings(&app.settings_ui.settings().ui);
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
            crate::log::warn(format!("failed to start global hotkeys: {e}"));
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
            let _ = self.settings_ui.save_settings();
        }
        self.update.start_check(include_prerelease);
    }

    /// Persist the last window size/position/maximized state; `native_options`
    /// restores it on the next launch. While maximized the normal geometry is
    /// left untouched so un-maximizing restores the remembered window.
    #[cfg(feature = "native-runtime")]
    fn save_window_geometry(&mut self) {
        let Some(window) = self.tray.root_window().cloned() else {
            return;
        };
        let settings = self.settings_ui.settings_mut();
        let maximized = window.is_maximized();
        settings.ui.window_maximized = maximized;
        if !maximized {
            let ppp = (window.scale_factor() as f32).max(0.01);
            let size = window.inner_size();
            settings.ui.window_width = size.width as f32 / ppp;
            settings.ui.window_height = size.height as f32 / ppp;
            if let Ok(pos) = window.outer_position() {
                settings.ui.window_pos_x = Some(pos.x as f32 / ppp);
                settings.ui.window_pos_y = Some(pos.y as f32 / ppp);
            }
        }
        let _ = self.settings_ui.save_settings();
    }

    /// Route a finished [`file_dialogs::request`] to the panel that asked for it.
    fn apply_picked_file(&mut self, ctx: &egui::Context) {
        if file_dialogs::pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let Some(picked) = file_dialogs::take_picked() else {
            return;
        };
        match picked.purpose {
            file_dialogs::PickPurpose::IconVariant => self.data_editor.add_picked_variant(
                CatalogView::from(&self.workspace.catalog),
                &mut self.assets.icon_cache,
                self.settings_ui.settings(),
                picked.path,
            ),
            file_dialogs::PickPurpose::MaskImage => self.data_editor.upload_mask_image(
                CatalogView::from(&self.workspace.catalog),
                &mut self.assets.icon_cache,
                picked.path,
            ),
            purpose @ (file_dialogs::PickPurpose::RestoreBackup
            | file_dialogs::PickPurpose::SqyreLocation
            | file_dialogs::PickPurpose::HostSqyreLocation
            | file_dialogs::PickPurpose::FinishSound
            | file_dialogs::PickPurpose::AddSound
            | file_dialogs::PickPurpose::DeleteSound
            | file_dialogs::PickPurpose::BackupDir) => {
                self.settings_ui.apply_pick(purpose, picked.path);
            }
        }
    }
}

impl eframe::App for SqyreApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Earliest chance to hand the pointer serial to xdg_toplevel.resize —
        // before tray/hotkey work and before any paint. Late BeginResize is what
        // made the window lurch, then sit still, then catch up.

        if !self.settings_ui.settings().ui.window_decorations {
            window_frame::poll_borderless_resize_start(ctx);
            if window_frame::is_borderless_resize_active() {
                return;
            }
        }
        #[cfg(feature = "native-runtime")]
        crate::mem_diag::tick(ctx);

        self.tray.poll_commands(ctx, frame);
        // Runs while minimized: eframe skips `ui` for a hidden root viewport.
        #[cfg(feature = "native-runtime")]
        {
            let enabled = self
                .settings_ui
                .settings()
                .runtime
                .hotkey_tags_while_focused;
            if let Some(tags) = self.hotkey.hotkey_focus_tags.poll(
                enabled,
                sqyre_persist::CatalogView::from(&self.workspace.catalog),
            ) {
                self.set_hotkey_tag_filters(tags);
            }
        }
        // Sync the panic key into the hotkey hook's shared slot (Settings edits
        // apply without restarting the hook thread).
        {
            let configured = &self.settings_ui.settings().runtime.panic_key;
            if *self.hotkey.panic_key_slot.read() != *configured {
                *self.hotkey.panic_key_slot.write() = configured.clone();
            }
        }
        self.add_action_picker
            .sync_from_settings(self.settings_ui.settings());
        self.drain_pending_hotkey_macros(ctx);
        #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
        self.drain_overlay_context_actions(ctx);
        #[cfg(all(target_os = "android", feature = "native-runtime"))]
        if let Some(name) = crate::app_run::take_android_overlay_started() {
            if let Some(idx) = self
                .workspace
                .macros
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(&name))
            {
                self.workspace.selected_macro = idx;
                self.tree.last_exec_follow = None;
                self.run_session.logs_state.clear();
            }
        }
        if let Some(name) = self.poll_native_hotkey_chooser(ctx) {
            self.start_chosen_macro(name, ctx);
        }
        self.poll_hotkey_chooser_escape(ctx);
        self.poll_quick_access_escape(ctx);
        self.start_deferred_pick(ctx);
        self.apply_picked_file(ctx);
        // Unmap as soon as the WM asks to close so portal/tray/wgpu teardown
        // is not user-visible (Drop alone was finishing in <1s while the window
        // stayed up for ~2s afterward).
        #[cfg(feature = "native-runtime")]
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.settings_ui.settings().data.close_to_tray && self.tray.is_active() {
                sqyre_ports::mark_site("app:close_to_tray");
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.tray.hide(ctx, frame);
            } else {
                sqyre_ports::set_process_exiting();
                sqyre_ports::mark_site("app:close_requested");
                if let Some(win) = frame.winit_window().or(self.tray.root_window()) {
                    win.set_visible(false);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
    }

    // egui-winit fills safe-area insets only on iOS.
    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let px = sqyre_android::insets().get();
        let ppp = ctx.pixels_per_point();
        raw_input.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
            left: f32::from(px.left) / ppp,
            right: f32::from(px.right) / ppp,
            top: f32::from(px.top) / ppp,
            bottom: f32::from(px.bottom) / ppp,
        }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        focus_nav::lock_to_window(ui.ctx());
        #[cfg(feature = "native-runtime")]
        if sqyre_ports::pipewire_stream_waking() {
            ui.ctx()
                .request_repaint_after(sqyre_overlay::icons::SPINNER_TICK);
        }

        let borderless = !self.settings_ui.settings().ui.window_decorations;

        // Re-fit spacing when the viewport crosses the auto-compact threshold.
        // Spacing density sync removed; egui owns spacing.
        // Poll background tasks before floating windows so Settings sees fresh update state.
        ui_overlays::sync_frame_state(self, ui.ctx());
        #[cfg(all(not(target_arch = "wasm32"), feature = "native-runtime"))]
        if self.recording_suppresses_shell() {
            // Poll grab/snapshot while the main window is unmapped. If the
            // completing click lands this frame, fall through so visibility is
            // restored and Data Editor can take the recorded point/area —
            // otherwise the wake poller stops and the frozen cover stays up.
            self.sync_recording_overlay(ui.ctx());
            if self.hotkey.screen_click.is_armed() || self.hotkey.macro_record_bridge.is_armed() {
                return;
            }
            self.update_recording_visibility(ui.ctx());
        }

        if self.tray.application_hidden() {
            return;
        }

        action_tooltip::claim_view_tip_scroll(ui.ctx());
        ui_overlays::show_floating_windows(self, ui.ctx());

        // The root viewport is transparent; translucent panel separators sit in
        // gaps between panel fills and would show the desktop through them.
        ui.painter()
            .rect_filled(ui.ctx().viewport_rect(), 0.0, ui.visuals().panel_fill);

        // The root Ui spans the whole viewport, including Android's system bars.
        let content = ui.ctx().content_rect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            self.show_panels(ui);
        });

        // After tips/panels paint so tooltip preview outlines apply this frame.
        self.sync_recording_overlay(ui.ctx());
        #[cfg(feature = "native-runtime")]
        self.overlay.click_fx_overlay.sync(
            &self.run_session.click_fx,
            self.settings_ui.settings().runtime.click_flash_ms,
            self.settings_ui.settings().runtime.click_effect,
        );

        if self.settings_ui.settings().ui.window_border {
            paint_window_border(ui.ctx());
        }

        if borderless {
            window_frame::handle_borderless_resize(ui.ctx());
        }

        // Modal sits above painted Sqyre chrome; skip shortcuts/palette while open.
        if self.macro_yaml_builder.is_open() || self.macro_prompt_builder.is_open() {
            return;
        }
        #[cfg(feature = "native-runtime")]
        if self.lifecycle.permissions_intro.is_some() {
            return;
        }
        ui_overlays::handle_shortcuts(self, ui);
        ui_overlays::show_command_palette(self, ui.ctx());
    }

    /// Fully transparent clear so deferred overlay viewports (`with_transparent(true)`)
    /// don't paint eframe's default dark plate behind the gold chrome.
    ///
    /// During a client-side borderless resize the clear stays opaque panel fill
    /// while UI still paints live — a transparent clear + wgpu surface recreate
    /// flashes the desktop each configure. On wasm there are no transparent OS
    /// overlay windows — an opaque clear keeps a panic/blank frame from looking
    /// like the page body color bleeding through.
    /// Persist every piece of UI: egui `Memory` (incl. `PanelState` + chrome) across restarts.
    fn persist_egui_memory(&self) -> bool {
        true
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {}

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if window_frame::is_borderless_resize_active() {
            egui::Rgba::from(visuals.panel_fill).to_array()
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }
}

impl SqyreApp {
    /// Top bar, push side panels, central surface, floating chrome.
    fn show_panels(&mut self, ui: &mut egui::Ui) {
        app_shell::show_panels(self, ui);
    }

    /// Add Action picker body + floating defaults tips for the Main right panel.
    pub(crate) fn paint_add_action_right(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Option<sqyre_domain::Action> {
        use paint_ctx::{CatalogPaint, RecordBridges, TipUiCtx, VarTheme};

        let catalog = CatalogView::from(&self.workspace.catalog);
        let macros: Vec<(String, Vec<String>)> = self
            .workspace
            .macros
            .iter()
            .map(|m| (m.name.clone(), m.tags.clone()))
            .collect();
        let known_vars = if self.workspace.macros.is_empty() {
            sqyre_domain::KnownVariableNames::default()
        } else {
            let idx = self
                .workspace
                .selected_macro
                .min(self.workspace.macros.len() - 1);
            self.tree
                .known_vars_cached(&self.workspace.macros[idx])
                .clone()
        };
        let mut defaults_to_persist = false;
        let is_dark = ui.ctx().global_style().visuals.dark_mode;
        let pending = self.viewport_scale.pending;
        let mut tip = TipUiCtx {
            paint: CatalogPaint {
                catalog,
                icons: &mut self.assets.icon_cache,
                previews: &mut self.assets.preview_tooltips,
            },
            theme: VarTheme {
                known_vars: &known_vars,
                is_dark,
            },
            bridges: RecordBridges {
                key_record: &mut self.key_record,
                hotkey_record: &mut self.hotkey_record,
                macro_hotkeys: &self.run_session.macro_hotkeys,
                screen_click: &self.hotkey.screen_click,
            },
            compact_program_headers: self.settings_ui.settings().ui.compact_program_headers,
            pending_scale: pending.as_ref(),
        };
        let picked = self.add_action_picker.paint(ui, &mut tip, &macros, |_| {
            defaults_to_persist = true;
        });
        if defaults_to_persist {
            self.add_action_picker
                .store_into_settings(self.settings_ui.settings_mut());
            if let Err(e) = self.settings_ui.save_settings() {
                crate::log::warn(format!("save action defaults: {e}"));
            }
        }
        picked
    }
}

fn paint_window_border(ctx: &egui::Context) {
    let stroke = theme::window_border_stroke();
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("sqyre_window_border"),
    ))
    .rect_stroke(
        ctx.content_rect(),
        theme::WINDOW_BORDER_RADIUS,
        stroke,
        egui::StrokeKind::Inside,
    );
}

impl Drop for SqyreApp {
    fn drop(&mut self) {
        #[cfg(feature = "native-runtime")]
        self.save_window_geometry();
        #[cfg(feature = "native-runtime")]
        {
            sqyre_ports::set_process_exiting();
            sqyre_ports::mark_site("app:drop:start");
            // Belt-and-suspenders if close_requested was missed (e.g. tray Quit).
            if let Some(win) = self.tray.root_window() {
                win.set_visible(false);
            }
        }

        sqyre_input::release_held_inputs();
        #[cfg(feature = "native-runtime")]
        let t_hk = web_time::Instant::now();
        self.hotkey.hotkeys.stop();
        #[cfg(feature = "native-runtime")]
        {
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("hotkeys_ms={}", t_hk.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_hotkeys");
        }

        // Tear down known-slow fields before automatic drop order so we get
        // timed sites if quit hangs (tray dbus, X11 outline under XWayland games,
        // portal kick/PipeWire join).
        #[cfg(feature = "native-runtime")]
        {
            let t = web_time::Instant::now();
            self.tray = tray::SystemTray::default();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("tray_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_tray");

            let t = web_time::Instant::now();
            self.overlay.macro_overlay = sqyre_overlay::MacroOverlay::new();
            #[cfg(feature = "overlay-buttons")]
            {
                self.overlay.overlay_visibility =
                    overlay_visibility::OverlayVisibilityPoller::new();
            }
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("macro_overlay_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_macro_overlay");

            let t = web_time::Instant::now();
            self.overlay.recording_overlay = recording_overlay::RecordingOverlay::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("recording_overlay_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_recording_overlay");

            let t = web_time::Instant::now();
            self.overlay.click_fx_overlay = click_fx::ClickFxOverlay::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("click_fx_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_click_fx");

            let t = web_time::Instant::now();
            self.assets.preview_tooltips = preview_tooltip::PreviewTooltipCache::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("preview_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_preview");

            let t = web_time::Instant::now();
            sqyre_capture::reset_shared_capturer();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("capturer_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:done");
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::handle_cli_args_from;

    #[test]
    fn version_and_help_are_consumed() {
        assert!(handle_cli_args_from(&["--version".into()]));
        assert!(handle_cli_args_from(&["-V".into()]));
        assert!(handle_cli_args_from(&["--help".into()]));
        assert!(handle_cli_args_from(&["-h".into()]));
        assert!(!handle_cli_args_from(&[]));
        assert!(!handle_cli_args_from(&["--unknown".into()]));
    }
}
