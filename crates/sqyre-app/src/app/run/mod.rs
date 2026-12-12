//! Macro run/stop and recording visibility for SqyreApp, plus the run session
//! and the executor adapters a run is built from.

pub(crate) mod backends;
#[cfg(feature = "native-runtime")]
pub(crate) mod catalog;
pub(crate) mod session;

use crate::app::status_line::OpError;
use crate::app::SqyreApp;
use eframe::egui;

/// A macro with a fast detection loop, queued while MediaProjection consent is
/// requested. `shell::floating::show_projection_run_gate` paints the modal and calls
/// `start_macro_by_name` once the projection reports Running.
#[cfg(all(target_os = "android", feature = "native-runtime"))]
#[derive(Debug)]
pub(crate) struct PendingProjectionRun {
    pub macro_name: String,
    pub state: sqyre_ui::run::gate::ProjectionGate,
}

impl SqyreApp {
    pub(crate) fn start_macro(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let name = self.workspace.library.macros()[idx].name.clone();
        self.start_macro_by_name(&name, ctx);
    }

    pub(crate) fn drain_pending_hotkey_macros(&mut self, ctx: &egui::Context) {
        // Don't take while a chooser is open — overlay clicks share this queue
        // and used to be discarded here. Names from the press that opened it can
        // still be arriving; drop those so the menu does not reopen after a pick.
        if let Some(open) = &self.hotkey.hotkey_chooser {
            let macros = self.workspace.library.macros();
            self.hotkey
                .pending_hotkey_macros
                .lock()
                .retain(|name| sqyre_hotkeys::chord_of(name, macros).as_ref() != Some(&open.chord));
            return;
        }
        let pending: Vec<String> = self
            .run_session
            .macro_hotkeys
            .between_fires(|| std::mem::take(&mut *self.hotkey.pending_hotkey_macros.lock()));
        if pending.is_empty() {
            return;
        }

        let (groups, direct) =
            sqyre_hotkeys::partition_pending(&pending, self.workspace.library.macros());
        for name in direct {
            #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
            if self.dispatch_quick_access_token(&name, ctx) {
                sqyre_ports::event_log("SQYRE_HUB", &[("fire", name.as_str())]);
                // Push hub fan map/unmap to the overlay host in this same drain —
                // don't wait for the later paint-path sync (lags under game focus).
                crate::shell::sync_macro_overlay(self, ctx);
                continue;
            }
            #[cfg(feature = "native-runtime")]
            sqyre_ports::event_log(
                "SQYRE_OVERLAY",
                &[("fire", "direct"), ("name", name.as_str())],
            );
            self.start_macro_by_name(&name, ctx);
        }
        for (chord_key, trigger, names) in groups {
            let chord = (chord_key, trigger);
            if names.len() <= 1 {
                if let Some(name) = names.into_iter().next() {
                    #[cfg(feature = "native-runtime")]
                    sqyre_ports::event_log(
                        "SQYRE_HOTKEY",
                        &[("fire", "start"), ("name", name.as_str())],
                    );
                    self.start_macro_by_name(&name, ctx);
                }
                continue;
            }
            #[cfg(feature = "native-runtime")]
            sqyre_ports::event_log(
                "SQYRE_HOTKEY",
                &[
                    ("fire", "choose"),
                    ("chord", chord.0.as_str()),
                    ("count", &names.len().to_string()),
                ],
            );
            self.open_hotkey_chooser(names, chord, ctx);
            // One chooser at a time; remaining groups wait for a later fire.
            break;
        }
    }

    pub(crate) fn request_stop(&mut self) {
        #[cfg(feature = "native-runtime")]
        sqyre_ports::mark_site("run:stop:requested");
        self.run_session.state.stop.request_stop();
        self.run_session.state.status.set_ok("Stop requested…");
    }

    /// Main window is unmapped for an armed screen-click or macro-action capture.
    ///
    /// `ui` returns before panels and shell shortcuts while this is true.
    #[cfg(all(not(target_arch = "wasm32"), feature = "native-runtime"))]
    pub(crate) fn recording_suppresses_shell(&self) -> bool {
        self.overlay.hidden_for_recording
            && (self.hotkey.screen_click.is_armed() || self.hotkey.macro_record_bridge.is_armed())
    }

    /// Hide the main window while a screen-click recording is armed.
    pub(crate) fn update_recording_visibility(&mut self, ctx: &egui::Context) {
        {
            // Android has one window; hiding it leaves a black screen with nothing to pick on.
            let should_hide = !cfg!(target_os = "android")
                && self.settings_ui.settings().ui.hide_app_during_recording
                && (self.hotkey.screen_click.is_armed()
                    || self.hotkey.macro_record_bridge.is_armed());
            if should_hide && !self.overlay.hidden_for_recording {
                self.overlay.hidden_for_recording = true;
                #[cfg(feature = "native-runtime")]
                sqyre_ports::mark_site("recording:hide_main");
                // Same unmap path as tray Hide — ViewportCommand alone is not enough
                // to remap afterward on GNOME/XWayland (recording looks "frozen").
                self.tray.set_root_visible(ctx, false);
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                if sqyre_capture::LinuxSessionInfo::detect().has_wayland {
                    sqyre_ports::event_log("SQYRE_HUD", &[("hide", "wayland-unmap")]);
                    sqyre_ports::nudge_portal_capture_after_ui_hide();
                }
            } else if !should_hide && self.overlay.hidden_for_recording {
                self.overlay.hidden_for_recording = false;
                #[cfg(feature = "native-runtime")]
                sqyre_ports::mark_site("recording:show_main");
                self.tray.set_root_visible(ctx, true);
                #[cfg(all(feature = "native-runtime", target_os = "linux"))]
                sqyre_ports::event_log("SQYRE_HUD", &[("show", "remap")]);
            }
        }
    }

    /// Live selection outline + coords HUD while recording, or while a tooltip
    /// preview requests the desktop outline for a point / search area.
    pub(crate) fn sync_recording_overlay(&mut self, ctx: &egui::Context) {
        #[cfg(feature = "native-runtime")]
        {
            self.assets.preview_tooltips.set_desktop_outlines_enabled(
                self.settings_ui.settings().ui.preview_desktop_outline,
            );
            let preview_outline = self.assets.preview_tooltips.take_desktop_outline();
            self.overlay.recording_overlay.sync_with_macro_record(
                ctx,
                &self.hotkey.screen_click,
                Some(&self.hotkey.macro_record_bridge),
                preview_outline,
                self.overlay.hidden_for_recording,
            );
            let markers = sqyre_ui::record::macro_record::desktop_marker_points(
                &self.macro_record,
                &self.hotkey.macro_record_bridge,
                &sqyre_ui::record::macro_record::RecordThresholds::from_settings(
                    self.settings_ui.settings(),
                ),
            );
            self.overlay.recording_overlay.sync_point_markers(&markers);
            #[cfg(target_os = "android")]
            self.overlay
                .screen_pick
                .sync(ctx, &self.hotkey.screen_click);
        }
        #[cfg(not(feature = "native-runtime"))]
        let _ = ctx;
    }

    #[cfg(not(feature = "native-runtime"))]
    pub(crate) fn start_macro_by_name(&mut self, _name: &str, _ctx: &egui::Context) {
        self.run_session
            .state
            .status
            .set_err(&OpError::new("Run", "not available in the browser editor."));
    }
}

#[cfg(feature = "native-runtime")]
mod native_run {
    use super::*;
    use crate::app::run::backends::{
        os_automation, trim_process_heap, BridgeContinueWait, StopWatchAutomation,
    };
    use crate::app::run::catalog::{CatalogIcons, CatalogResolver, SnapshotMacros};
    use crate::app::status_line::StatusLine;
    use sqyre_capture::{shared_capturer, OsWindowFocuser, SharedRunCapturer};
    use sqyre_domain::Macro;
    use sqyre_executor::{execute_macro_with, ExecDeps, OcrEngine};
    use sqyre_persist::variables_path;
    use sqyre_ports::AutomationBackend;
    use sqyre_vision::shared_ocrs;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;

    const ALREADY_RUNNING: &str = "already running — stop it first.";
    const NO_SUCH_MACRO: &str = "no macro by that name.";

    /// Why `Run "{name}"` did not start, for the status line.
    fn run_refused(name: &str, why: impl std::fmt::Display) -> OpError {
        OpError::new(format!("Run \"{name}\""), why)
    }

    type RunningMacroSlot = Arc<parking_lot::Mutex<Option<String>>>;

    /// Clears `running` and wakes the UI even if the worker panics mid-macro.
    /// Without this, overlay buttons stay busy and `start_macro_by_name` no-ops forever.
    struct RunningClearOnDrop {
        running: Arc<AtomicBool>,
        running_macro: RunningMacroSlot,
        ctx: egui::Context,
    }

    impl Drop for RunningClearOnDrop {
        fn drop(&mut self) {
            self.running.store(false, Ordering::SeqCst);
            *self.running_macro.lock() = None;
            self.ctx.request_repaint();
        }
    }

    /// Mirror a run status line into the projection notification so it stays
    /// visible in the shade while Sqyre is backgrounded.
    #[cfg(target_os = "android")]
    fn mirror_run_status(msg: &str) {
        if let Err(e) = sqyre_android::bridge::set_run_status(msg) {
            sqyre_ui::host::log::warn(format_args!("run status notification: {e}"));
        }
    }

    impl SqyreApp {
        pub(crate) fn start_macro_by_name(&mut self, name: &str, ctx: &egui::Context) {
            if self.run_session.state.running.load(Ordering::SeqCst) {
                // Re-triggering the *running* macro follows the hotkey-while-running
                // policy; any other start still waits for the run to end.
                let running_name = self
                    .overlay
                    .macro_overlay
                    .running_macro_slot()
                    .lock()
                    .clone();
                if running_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                {
                    match self.settings_ui.settings().runtime.hotkey_while_running {
                        sqyre_persist::HotkeyWhileRunning::Stop => {
                            self.request_stop();
                            self.run_session.state.status.set_ok("Stopping…");
                            ctx.request_repaint();
                            return;
                        }
                        sqyre_persist::HotkeyWhileRunning::Restart => {
                            self.request_stop();
                            self.hotkey.start_when_idle = Some(name.to_string());
                            self.run_session.state.status.set_ok("Restarting…");
                            ctx.request_repaint();
                            return;
                        }
                        sqyre_persist::HotkeyWhileRunning::Ignore => {}
                    }
                }
                sqyre_ports::mark_site("overlay:start:skip-running");
                sqyre_ports::note(&format!(
                    "overlay: start skipped already-running name={name}"
                ));
                sqyre_ports::event_log(
                    "SQYRE_OVERLAY",
                    &[
                        ("start", "skip"),
                        ("reason", "already-running"),
                        ("name", name),
                    ],
                );
                self.run_session
                    .state
                    .status
                    .set_err(&run_refused(name, ALREADY_RUNNING));
                ctx.request_repaint();
                return;
            }
            let Some(idx) = self
                .workspace
                .library
                .macros()
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name))
            else {
                sqyre_ports::mark_site("overlay:start:skip-unknown");
                sqyre_ports::note(&format!("overlay: start skipped unknown-macro name={name}"));
                sqyre_ports::event_log(
                    "SQYRE_OVERLAY",
                    &[
                        ("start", "skip"),
                        ("reason", "unknown-macro"),
                        ("name", name),
                    ],
                );
                self.run_session
                    .state
                    .status
                    .set_err(&run_refused(name, NO_SUCH_MACRO));
                ctx.request_repaint();
                return;
            };
            if let Err(e) = sqyre_validate::validate_macro(&self.workspace.library.macros()[idx]) {
                self.run_session
                    .state
                    .status
                    .set_err(&run_refused(name, &e));
                sqyre_ports::note(&format!(
                    "overlay: start skipped invalid-macro name={name} err={e}"
                ));
                ctx.request_repaint();
                return;
            }
            // A loop faster than a screenshot parks behind the consent gate instead
            // of firing the system dialog mid-run once the first capture asks.
            #[cfg(target_os = "android")]
            if needs_projection_consent(
                &self.workspace.library.macros()[idx],
                self.workspace.library.macros(),
            ) {
                self.lifecycle.pending_projection_run = Some(PendingProjectionRun {
                    macro_name: self.workspace.library.macros()[idx].name.clone(),
                    state: sqyre_ui::run::gate::ProjectionGate::Ask,
                });
                sqyre_ports::event_log("SQYRE_OVERLAY", &[("start", "gate"), ("name", name)]);
                ctx.request_repaint();
                return;
            }
            // Show the running macro's tree so highlight overlays have matching rows.
            self.workspace.selected_macro = idx;
            self.run_session.logs_state.clear();
            self.tree.last_exec_follow = None;
            self.launch_macro(ctx, idx);
        }

        fn launch_macro(&self, ctx: &egui::Context, idx: usize) {
            let settings = self.settings_ui.settings();
            MacroLaunch {
                kit: RunKit {
                    macros: self.workspace.library.macros().to_vec(),
                    catalog: self.workspace.library.catalog().clone(),
                    ctx: ctx.clone(),
                    running: Arc::clone(&self.run_session.state.running),
                    status: self.run_session.state.status.clone(),
                    stop: self.run_session.state.stop.clone(),
                    action_log: self.run_session.action_log.clone(),
                    runtime_vars: self.run_session.runtime_vars.clone(),
                    highlighter: self.run_session.highlighter.clone(),
                    click_fx: self.run_session.click_fx.clone(),
                    continue_wait: self.run_session.continue_wait.clone(),
                    macro_hotkeys: self.run_session.macro_hotkeys.clone(),
                    run_prompt: self.run_session.run_prompt.clone(),
                    close_matches: settings.runtime.image_search_close_matches_distance,
                    variant_exit_early: settings.runtime.image_search_variant_exit_early,
                    release_held_inputs: settings.runtime.release_held_inputs_on_end,
                    while_max_iterations: settings.runtime.while_max_iterations,
                    run_macro_max_depth: settings.runtime.run_macro_max_depth.max(1) as usize,
                    log_image_max_edge: settings.runtime.log_image_max_edge.max(1) as usize,
                    restore_cursor: settings.runtime.restore_cursor_on_end,
                    play_finish_sound: settings.sound.play_finish_sound,
                    finish_sound_file: settings.sound.finish_sound_file.clone(),
                    sound_volume: settings.sound.sound_volume,
                },
                macro_: self.workspace.library.macros()[idx].clone(),
                running_macro: self.overlay.macro_overlay.running_macro_slot(),
            }
            .start();
        }
    }

    /// Shared run inputs (catalog, run-state bridges, settings) carried by both
    /// the direct launch and the stashed Android overlay kit.
    #[derive(Clone)]
    struct RunKit {
        macros: Vec<Macro>,
        catalog: sqyre_persist::ProgramCatalog,
        ctx: egui::Context,
        running: Arc<AtomicBool>,
        status: StatusLine,
        stop: sqyre_hotkeys::StopFlag,
        action_log: sqyre_ports::SharedActionLog,
        runtime_vars: sqyre_ports::SharedRuntimeVars,
        highlighter: sqyre_ports::SharedHighlighter,
        click_fx: sqyre_ports::SharedClickFx,
        continue_wait: sqyre_hotkeys::ContinueWaitBridge,
        macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
        run_prompt: sqyre_ui::run::prompt::RunPromptHost,
        close_matches: i32,
        variant_exit_early: bool,
        release_held_inputs: bool,
        while_max_iterations: i32,
        run_macro_max_depth: usize,
        log_image_max_edge: usize,
        restore_cursor: bool,
        play_finish_sound: bool,
        finish_sound_file: String,
        sound_volume: f32,
    }

    struct MacroLaunch {
        kit: RunKit,
        macro_: Macro,
        running_macro: RunningMacroSlot,
    }

    impl MacroLaunch {
        fn start(self) {
            let Self {
                kit,
                macro_,
                running_macro,
            } = self;
            let mut macro_ = macro_;
            let RunKit {
                macros,
                catalog,
                ctx,
                running,
                status,
                stop,
                action_log,
                runtime_vars,
                highlighter,
                click_fx,
                continue_wait,
                macro_hotkeys,
                run_prompt,
                close_matches,
                variant_exit_early,
                release_held_inputs,
                while_max_iterations,
                run_macro_max_depth,
                log_image_max_edge,
                restore_cursor,
                play_finish_sound,
                finish_sound_file,
                sound_volume,
            } = kit;
            stop.clear();
            action_log.clear();
            runtime_vars.clear();
            highlighter.clear_all();
            let macro_lookup = {
                let map: BTreeMap<String, Arc<Macro>> = macros
                    .iter()
                    .map(|m| (m.name.clone(), Arc::new(m.clone())))
                    .collect();
                SnapshotMacros(Arc::new(map))
            };
            running.store(true, Ordering::SeqCst);
            let running_msg = format!("Running {}…", macro_.name);
            status.set_ok(&running_msg);
            #[cfg(target_os = "android")]
            mirror_run_status(&running_msg);
            *running_macro.lock() = Some(macro_.name.clone());
            #[cfg(target_os = "android")]
            {
                *OVERLAY_STARTED.lock() = Some(macro_.name.clone());
            }
            let name = macro_.name.clone();
            sqyre_ports::mark_site(&format!("overlay:start:ok:{name}"));
            sqyre_ports::note(&format!("overlay: start ok name={name}"));
            sqyre_ports::event_log("SQYRE_OVERLAY", &[("start", "ok"), ("name", name.as_str())]);
            // Hide overlay buttons for this whole run when they should not appear
            // in detection. Per-grab hiding restores between attempts and flickers.
            let hide_overlay = sqyre_ports::OverlayMacroHide::enter();

            // Must run on the UI thread: winit's SetCapture/ReleaseCapture are
            // thread-affine. Doing this only on the worker never clears Start-click capture.
            sqyre_input::prepare_for_automation();
            // A screen recording the user stopped may be requested again by this run.
            #[cfg(target_os = "android")]
            sqyre_android::frames().rearm();

            let continue_wait = BridgeContinueWait {
                continue_wait,
                macro_hotkeys,
            };
            let stop_flag = stop;
            let running_macro_slot = running_macro;
            thread::spawn(move || {
                let _hide_overlay = hide_overlay;
                let _clear_running = RunningClearOnDrop {
                    running: Arc::clone(&running),
                    running_macro: running_macro_slot,
                    ctx: ctx.clone(),
                };
                sqyre_ports::mark_site("run:worker:begin");
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    #[cfg(target_os = "android")]
                    let _shots = screenshot_guard(&macro_, &macros);
                    let mut automation = os_automation().map_err(|e| format!("automation: {e}"))?;
                    let capturer_arc = shared_capturer().map_err(|e| format!("capture: {e}"))?;
                    let mut capturer = SharedRunCapturer(capturer_arc);
                    let resolver = CatalogResolver((&catalog).into());
                    let icons = CatalogIcons((&catalog).into());
                    let focuser = OsWindowFocuser;
                    let ocr_engine = shared_ocrs()
                        .map_err(|e| {
                            sqyre_ui::host::log::warn(format_args!("{e}"));
                            e
                        })
                        .ok();
                    let stop_raw = stop_flag.raw();
                    let mut watched = StopWatchAutomation {
                        inner: &mut automation,
                        stop: &stop_flag,
                    };
                    let vars_dir = variables_path();
                    let pre_run_cursor = if restore_cursor {
                        watched.cursor_position()
                    } else {
                        None
                    };
                    sqyre_ports::mark_site("run:worker:exec");
                    let exec_result = execute_macro_with(
                        &mut macro_,
                        ExecDeps {
                            automation: &mut watched,
                            capturer: Some(&mut capturer),
                            close_matches_distance: close_matches,
                            variant_exit_early,
                            release_held_inputs,
                            while_max_iterations,
                            run_macro_max_depth,
                            log_image_max_edge,
                            resolver: Some(&resolver),
                            icons: Some(&icons),
                            macros: Some(&macro_lookup),
                            continue_waiter: Some(&continue_wait),
                            run_prompt: Some(&run_prompt),
                            window_focuser: Some(&focuser),
                            ocr: ocr_engine.as_ref().map(|e| e.as_ref() as &dyn OcrEngine),
                            stop_flag: Some(stop_raw.as_ref()),
                            logger: Some(&action_log),
                            highlighter: Some(&highlighter),
                            runtime_vars: Some(&runtime_vars),
                            variables_dir: Some(vars_dir.as_path()),
                            click_fx: Some(&click_fx),
                        },
                    )
                    .map_err(|e| e.to_string());
                    if let Some((x, y)) = pre_run_cursor {
                        watched
                            .inner
                            .move_to(x, y, sqyre_ports::MoveOptions::default());
                    }
                    exec_result
                }));
                sqyre_ports::mark_site("run:worker:exec-done");

                crate::startup::mem_diag::sample("pre_clear");
                sqyre_vision::clear_search_cache();
                sqyre_ports::release_capture_frame_cache();
                trim_process_heap();
                crate::startup::mem_diag::sample_with_action_log("post_run", &action_log);

                let msg = match result {
                    Ok(Ok(())) if stop_flag.is_stopped() => "Stopped.".into(),
                    Ok(Ok(())) => {
                        if play_finish_sound {
                            crate::services::sound::play_finish_sound(
                                sound_volume,
                                &finish_sound_file,
                            );
                        }
                        "Finished.".into()
                    }
                    Ok(Err(e)) => {
                        format!(
                            "Error: {}",
                            sqyre_ui::widgets::status_banner::user_error_detail(&e)
                        )
                    }
                    Err(_) => {
                        sqyre_ports::note("overlay: run worker panicked; cleared running");
                        sqyre_ports::event_log(
                            "SQYRE_OVERLAY",
                            &[("run", "panic"), ("running", "cleared")],
                        );
                        "Crashed (see crash.log).".into()
                    }
                };
                status.set_ok(&msg);
                #[cfg(target_os = "android")]
                mirror_run_status(&msg);
                let done = status.text().replace(' ', "_");
                sqyre_ports::note(&format!("overlay: run done status={done}"));
            });
        }
    }

    /// Recording consent when screenshots cannot keep up, or on API 29.
    #[cfg(target_os = "android")]
    fn needs_projection_consent(macro_: &Macro, macros: &[Macro]) -> bool {
        if sqyre_android::frames().projection() == sqyre_android::Projection::Running {
            return false;
        }
        if !sqyre_android::bridge::screenshot_supported().unwrap_or(false) {
            return macro_.uses_screen_capture(macros);
        }
        macro_.needs_fast_capture(macros)
    }

    /// Arm screenshots for a run whose captures stay at least 333 ms apart.
    #[cfg(target_os = "android")]
    fn screenshot_guard(
        macro_: &Macro,
        macros: &[Macro],
    ) -> Option<sqyre_android::ScreenshotGuard> {
        let use_shots = sqyre_android::bridge::screenshot_supported().unwrap_or(false)
            && sqyre_android::frames().projection() != sqyre_android::Projection::Running
            && macro_.uses_screen_capture(macros)
            && !macro_.needs_fast_capture(macros);
        use_shots.then(sqyre_android::enter_screenshot_capture)
    }

    /// Last macro an overlay button started. Applied to the tree selection on the next frame.
    #[cfg(target_os = "android")]
    static OVERLAY_STARTED: parking_lot::Mutex<Option<String>> = parking_lot::Mutex::new(None);

    /// Screen-reading overlay run waiting for the consent modal (the activity was in the background).
    #[cfg(target_os = "android")]
    static OVERLAY_PROJECTION: parking_lot::Mutex<Option<String>> = parking_lot::Mutex::new(None);

    /// Stashed run inputs an overlay tap can launch after Sqyre backgrounds.
    #[cfg(target_os = "android")]
    static OVERLAY_KIT: parking_lot::Mutex<Option<Arc<OverlayKit>>> = parking_lot::Mutex::new(None);

    /// Shared kit plus the app-owned running-name slot for an Android overlay launch.
    #[cfg(target_os = "android")]
    struct OverlayKit {
        kit: RunKit,
        running_macro: RunningMacroSlot,
    }

    /// Remember the macros and settings an overlay tap can run after Sqyre leaves the screen.
    #[cfg(target_os = "android")]
    pub(crate) fn refresh_android_overlay_kit(app: &SqyreApp, ctx: &egui::Context) {
        let settings = app.settings_ui.settings();
        let kit = RunKit {
            ctx: ctx.clone(),
            macros: app.workspace.library.macros().to_vec(),
            catalog: app.workspace.library.catalog().clone(),
            running: Arc::clone(&app.run_session.state.running),
            status: app.run_session.state.status.clone(),
            stop: app.run_session.state.stop.clone(),
            action_log: app.run_session.action_log.clone(),
            runtime_vars: app.run_session.runtime_vars.clone(),
            highlighter: app.run_session.highlighter.clone(),
            click_fx: app.run_session.click_fx.clone(),
            continue_wait: app.run_session.continue_wait.clone(),
            macro_hotkeys: app.run_session.macro_hotkeys.clone(),
            run_prompt: app.run_session.run_prompt.clone(),
            close_matches: settings.runtime.image_search_close_matches_distance,
            variant_exit_early: settings.runtime.image_search_variant_exit_early,
            release_held_inputs: settings.runtime.release_held_inputs_on_end,
            while_max_iterations: settings.runtime.while_max_iterations,
            run_macro_max_depth: settings.runtime.run_macro_max_depth.max(1) as usize,
            log_image_max_edge: settings.runtime.log_image_max_edge.max(1) as usize,
            restore_cursor: settings.runtime.restore_cursor_on_end,
            play_finish_sound: settings.sound.play_finish_sound,
            finish_sound_file: settings.sound.finish_sound_file.clone(),
            sound_volume: settings.sound.sound_volume,
        };
        *OVERLAY_KIT.lock() = Some(Arc::new(OverlayKit {
            kit,
            running_macro: app.overlay.macro_overlay.running_macro_slot(),
        }));
    }

    /// Install the tap handler once. The kit is filled by [`refresh_android_overlay_kit`].
    #[cfg(target_os = "android")]
    pub(crate) fn install_android_overlay_run() {
        sqyre_android::set_overlay_run_handler(Arc::new(|name| launch_overlay_macro(name)));
    }

    #[cfg(target_os = "android")]
    pub(crate) fn take_android_overlay_started() -> Option<String> {
        OVERLAY_STARTED.lock().take()
    }

    #[cfg(target_os = "android")]
    pub(crate) fn take_android_projection_request() -> Option<String> {
        OVERLAY_PROJECTION.lock().take()
    }

    #[cfg(target_os = "android")]
    fn launch_overlay_macro(name: &str) {
        let overlay_kit = OVERLAY_KIT.lock().clone();
        let Some(overlay_kit) = overlay_kit else {
            sqyre_ports::note("overlay: start skipped no-kit");
            return;
        };
        let kit = &overlay_kit.kit;
        if kit.running.load(Ordering::SeqCst) {
            kit.status.set_err(&run_refused(name, ALREADY_RUNNING));
            kit.ctx.request_repaint();
            return;
        }
        let Some(idx) = kit
            .macros
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name))
        else {
            kit.status.set_err(&run_refused(name, NO_SUCH_MACRO));
            kit.ctx.request_repaint();
            return;
        };
        if let Err(e) = sqyre_validate::validate_macro(&kit.macros[idx]) {
            kit.status.set_err(&run_refused(name, &e));
            kit.ctx.request_repaint();
            return;
        }
        if needs_projection_consent(&kit.macros[idx], &kit.macros) {
            *OVERLAY_PROJECTION.lock() = Some(kit.macros[idx].name.clone());
            if !sqyre_android::frames().shell_visible() {
                if let Err(e) = sqyre_android::bridge::show_shell() {
                    sqyre_ports::note(&format!("overlay: show shell for projection gate: {e}"));
                }
            }
            kit.ctx.request_repaint();
            sqyre_ports::event_log("SQYRE_OVERLAY", &[("start", "gate"), ("name", name)]);
            return;
        }
        MacroLaunch {
            kit: kit.clone(),
            macro_: kit.macros[idx].clone(),
            running_macro: Arc::clone(&overlay_kit.running_macro),
        }
        .start();
    }
}

#[cfg(all(target_os = "android", feature = "native-runtime"))]
pub(crate) use native_run::{
    install_android_overlay_run, refresh_android_overlay_kit, take_android_overlay_started,
    take_android_projection_request,
};

#[cfg(all(test, not(target_arch = "wasm32"), feature = "native-runtime"))]
mod visibility_tests {
    use super::SqyreApp;
    use eframe::egui;

    fn frame(app: &mut SqyreApp) {
        let ctx = egui::Context::default();
        app.update_recording_visibility(&ctx);
    }

    #[test]
    fn armed_recording_may_hide_main_window() {
        let mut app = SqyreApp::for_tests();
        app.settings_ui.settings_mut().ui.hide_app_during_recording = true;
        app.hotkey.screen_click.arm_point();
        frame(&mut app);
        assert!(app.overlay.hidden_for_recording);
        assert!(app.recording_suppresses_shell());

        app.hotkey.screen_click.disarm();
        frame(&mut app);
        assert!(!app.overlay.hidden_for_recording);
        assert!(!app.recording_suppresses_shell());

        app.hotkey.macro_record_bridge.arm();
        frame(&mut app);
        assert!(app.overlay.hidden_for_recording);
        assert!(app.recording_suppresses_shell());

        app.hotkey.macro_record_bridge.disarm();
        frame(&mut app);
        assert!(!app.overlay.hidden_for_recording);

        app.settings_ui.settings_mut().ui.hide_app_during_recording = false;
        app.hotkey.screen_click.arm_point();
        frame(&mut app);
        assert!(!app.overlay.hidden_for_recording);
        assert!(!app.recording_suppresses_shell());
    }
}
