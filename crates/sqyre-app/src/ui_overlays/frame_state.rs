//! Per-frame shell bookkeeping (hotkeys, backup, updates, …).

use crate::add_action::AddActionPicker;
use crate::catalog::apply_main_monitor_resolution;
use crate::data_editor::DataEditor;
#[cfg(feature = "native-runtime")]
use crate::pixel_color;
use crate::variables_panel;
use crate::SqyreApp;
use eframe::egui;
use sqyre_ui::icon_cache::IconCache;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use std::sync::atomic::Ordering;

use super::overlay_sync::sync_macro_overlay;

/// Outside runs, previews / color picks re-enable the portal frame mirror; drop it
/// after this long without captures so PipeWire frames stop being copied.
#[cfg(feature = "native-runtime")]
const IDLE_FRAME_CACHE_RELEASE: std::time::Duration = std::time::Duration::from_secs(10);

/// Settings reload, highlighter / log prefs, color sample, recording + macro overlays,
/// hotkey/key record UI, and repaint pacing.
pub fn sync_frame_state(app: &mut SqyreApp, ctx: &egui::Context) {
    poll_scheduled_backup(app, ctx);

    poll_update(app, ctx);
    #[cfg(all(feature = "native-runtime", target_os = "linux"))]
    poll_deferred_capture_probe(app, ctx);
    #[cfg(feature = "native-runtime")]
    if app.lifecycle.permissions_intro.is_none() {
        app.settings_ui.tick_permissions(ctx);
    }

    app.viewport_scale.sync(ctx);

    // Keep highlighter enable flag in sync with the preference.
    let highlight_on = app.settings_ui.settings().runtime.highlight_active_action;
    if app.run_session.highlighter.is_enabled() != highlight_on {
        app.run_session.highlighter.set_enabled(highlight_on);
    }
    // Keep click-effect enable flag in sync with the preference.
    let click_fx_on = app.settings_ui.settings().runtime.click_effect;
    if app.run_session.click_fx.is_enabled() != click_fx_on {
        app.run_session.click_fx.set_enabled(click_fx_on);
    }
    let log_images = app.settings_ui.settings().runtime.save_meta_images;
    app.run_session.action_log.set_log_images(log_images);
    app.run_session.action_log.set_log_verbose(log_images);
    app.run_session.action_log.set_max_entries(
        app.settings_ui
            .settings()
            .runtime
            .action_log_max_entries
            .max(1) as usize,
    );
    if app.settings_ui.reload_requested {
        app.settings_ui.reload_requested = false;
        apply_main_monitor_resolution(&mut app.workspace.catalog);
        app.workspace.selected_macro = 0;
        app.clear_selected_actions();
        app.tree.histories.clear();
        app.tree.tooltip.cancel();
        app.add_action_picker = AddActionPicker::default();
        app.add_action_picker
            .load_from_settings(app.settings_ui.settings());
        let editor_open = app.data_editor.nav.open;
        app.data_editor = DataEditor::default();
        app.data_editor.nav.open = editor_open;
        let vars_open = app.variables_panel.open;
        app.variables_panel = variables_panel::VariablesPanelUi::default();
        app.variables_panel.open = vars_open;
        app.macro_list.pending_delete = None;
        app.assets.icon_cache = IconCache::new();
        app.assets.preview_tooltips = PreviewTooltipCache::new();
        app.refresh_macro_hotkey_bindings();
    }

    // Sample color before restoring visibility so the app isn't under the cursor.
    #[cfg(feature = "native-runtime")]
    {
        use std::sync::mpsc::TryRecvError;

        if let Some(rx) = app.lifecycle.tasks.pixel_sample.as_ref() {
            match rx.try_recv() {
                Ok(Ok(hex)) => {
                    app.lifecycle.tasks.pixel_sample = None;
                    app.tree.tooltip.apply_recorded_color(hex.clone());
                    app.add_action_picker.apply_recorded_color(hex);
                }
                Ok(Err(e)) => {
                    app.lifecycle.tasks.pixel_sample = None;
                    note_pixel_sample_failure(app, &e.to_string());
                }
                Err(TryRecvError::Empty) => ctx.request_repaint(),
                Err(TryRecvError::Disconnected) => {
                    app.lifecycle.tasks.pixel_sample = None;
                    note_pixel_sample_failure(app, "capture worker stopped");
                }
            }
        }
        if app.lifecycle.tasks.pixel_sample.is_none() {
            if let Some((x, y)) = app.hotkey.screen_click.take_color_point() {
                #[cfg(target_os = "linux")]
                if let Some(hex) = app.overlay.recording_overlay.sample_frozen_pixel_hex(x, y) {
                    app.tree.tooltip.apply_recorded_color(hex.clone());
                    app.add_action_picker.apply_recorded_color(hex);
                } else {
                    match crate::native_capture::open_shared_run() {
                        Ok(capturer) => {
                            app.lifecycle.tasks.pixel_sample =
                                Some(pixel_color::spawn_sample_pixel_hex_with(capturer, x, y));
                            ctx.request_repaint();
                        }
                        Err(e) => note_pixel_sample_failure(app, &e.to_string()),
                    }
                }
                #[cfg(not(target_os = "linux"))]
                match crate::native_capture::open_shared_run() {
                    Ok(capturer) => {
                        app.lifecycle.tasks.pixel_sample =
                            Some(pixel_color::spawn_sample_pixel_hex_with(capturer, x, y));
                        ctx.request_repaint();
                    }
                    Err(e) => note_pixel_sample_failure(app, &e.to_string()),
                }
            }
        }
    }
    app.update_recording_visibility(ctx);
    #[cfg(feature = "native-runtime")]
    sync_macro_overlay(app, ctx);
    // Raw Input (Windows) and Wayland focus delivery suppress global hooks; mirror
    // egui keys into the hotkey bridges so Record / Esc / chords still work.
    #[cfg(target_os = "windows")]
    crate::win_focused_keys::feed_focused_keyboard(app, ctx);
    #[cfg(all(target_os = "linux", feature = "native-runtime"))]
    crate::linux_focused_keys::feed_focused_keyboard(app, ctx);
    if let Some(name) = app.paint_hotkey_chooser(ctx) {
        app.start_chosen_macro(name, ctx);
    }

    if let Some((chord, target)) = app.hotkey_record.show(
        ctx,
        &app.run_session.macro_hotkeys,
        app.viewport_scale.pending_ref(),
    ) {
        if !app.tree.tooltip.apply_recorded_chord(chord.clone(), target)
            && !app
                .add_action_picker
                .apply_recorded_chord(chord.clone(), target)
        {
            app.apply_hotkey_to_selected(chord, None);
        }
    }
    if let Some(key) = app.key_record.show(
        ctx,
        &app.run_session.macro_hotkeys,
        app.viewport_scale.pending_ref(),
    ) {
        app.tree.tooltip.apply_recorded_key(key.clone());
        app.add_action_picker.apply_recorded_key(key);
    }
    if let Some(copied) = {
        let pending = app.viewport_scale.pending;
        let macros: Vec<(String, Vec<String>)> = app
            .workspace
            .macros
            .iter()
            .map(|m| (m.name.clone(), m.tags.clone()))
            .collect();
        let result = app.macro_record.show(crate::macro_record::MacroRecordShow {
            ctx,
            macro_hotkeys: &app.run_session.macro_hotkeys,
            bridge: &app.hotkey.macro_record_bridge,
            catalog: &mut app.workspace.catalog,
            icons: &mut app.assets.icon_cache,
            previews: &mut app.assets.preview_tooltips,
            key_record: &mut app.key_record,
            hotkey_record: &mut app.hotkey_record,
            screen_click: &app.hotkey.screen_click,
            macros: &macros,
            compact_program_headers: app.settings_ui.settings().ui.compact_program_headers,
            pending_scale: pending.as_ref(),
            thresholds: crate::macro_record::RecordThresholds::from_settings(
                app.settings_ui.settings(),
            ),
        });
        if result.catalog_changed {
            if let Err(e) = app.workspace.persist_database() {
                app.report_persist_failure("Save after macro-record points", &e.to_string());
            }
        }
        result.copy
    } {
        app.set_action_clipboard(ctx, copied.maps, &copied.yaml);
    }

    let running = app.run_session.state.running.load(Ordering::SeqCst);
    #[cfg(feature = "native-runtime")]
    if !running {
        if let Some(wait) = sqyre_ports::release_idle_capture_frame_cache(IDLE_FRAME_CACHE_RELEASE)
        {
            ctx.request_repaint_after(wait);
        }
    }
    let highlight_on = app.settings_ui.settings().runtime.highlight_active_action;
    if running && (highlight_on || app.settings_ui.settings().runtime.click_effect) {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    } else if running {
        // Keep ROOT coarse while a macro runs.
        ctx.request_repaint_after(std::time::Duration::from_millis(1000));
    } else if app.hotkey_record.is_open()
        || app.key_record.is_open()
        || app.macro_record.is_open()
        || app.hotkey.screen_click.is_armed()
        || app.hotkey.macro_record_bridge.is_armed()
    {
        ctx.request_repaint();
    } else if app
        .settings_ui
        .settings()
        .overlay
        .overlay_buttons
        .iter()
        .any(|b| b.enabled)
    {
        // Overlay focus-gating + native click drain into pending macros.
        ctx.request_repaint_after(std::time::Duration::from_millis(1000));
    } else {
        {
            // While an update worker is running, poll_update already scheduled a short wake.
            if !app.update.is_busy()
                && (app.settings_ui.settings().data.backup_enabled
                    || app.settings_ui.settings().data.auto_update_check)
            {
                // Coarse wake so automatic backups / update polls can fire while idle.
                ctx.request_repaint_after(std::time::Duration::from_secs(60));
            }
        }
    }
}

/// Pixel dropper failed: keep the diagnostic log line, and surface it where the
/// sample was going (edit dialogs) plus the toolbar status line.
#[cfg(feature = "native-runtime")]
fn note_pixel_sample_failure(app: &mut SqyreApp, detail: &str) {
    crate::log::warn(format!("sample pixel color: {detail}"));
    let msg = format!(
        "Pixel sample failed: {}",
        sqyre_ui::widgets::status_banner::user_error_detail(detail)
    );
    app.tree.tooltip.note_recorded_color_error(msg.clone());
    app.add_action_picker.note_recorded_color_error(msg.clone());
    *app.run_session.state.status.lock() = msg;
}

fn poll_scheduled_backup(app: &mut SqyreApp, ctx: &egui::Context) {
    use std::sync::mpsc;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    // Poll in-flight task first.
    if let Some(rx) = app.lifecycle.tasks.backup.take() {
        match rx.try_recv() {
            Ok(Ok(path)) => {
                app.settings_ui.note_backup_success(&path);
            }
            Ok(Err(e)) => {
                app.settings_ui.note_backup_failure(&e.to_string());
                *app.run_session.state.status.lock() = format!(
                    "Automatic backup failed: {}",
                    sqyre_ui::widgets::status_banner::user_error_detail(&e)
                );
            }
            Err(mpsc::TryRecvError::Empty) => {
                app.lifecycle.tasks.backup = Some(rx);
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                app.settings_ui
                    .note_backup_failure("backup worker stopped unexpectedly");
                *app.run_session.state.status.lock() =
                    "Automatic backup failed (worker stopped).".to_string();
            }
        }
    }

    let settings = app.settings_ui.settings();
    if !settings.data.backup_enabled || app.lifecycle.tasks.backup.is_some() {
        return;
    }
    let interval_secs = (settings.data.backup_interval_hours.max(1) as u64).saturating_mul(3600);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let due = settings.data.last_backup_unix <= 0
        || now.saturating_sub(settings.data.last_backup_unix) as u64 >= interval_secs;
    if !due {
        return;
    }

    let keep = settings.data.backup_max_keep.max(1) as usize;
    let (tx, rx) = mpsc::channel();
    app.lifecycle.tasks.backup = Some(rx);
    thread::spawn(move || {
        let result = (|| {
            let path = sqyre_persist::create_backup()?;
            sqyre_persist::prune_backups(keep)?;
            Ok(path)
        })();
        let _ = tx.send(result);
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

fn poll_update(app: &mut SqyreApp, ctx: &egui::Context) {
    if app.update.poll() {
        match &app.update.state {
            crate::update::UpdateState::UpToDate
            | crate::update::UpdateState::Available { .. }
            | crate::update::UpdateState::Failed { .. } => {
                crate::update::note_check_time(app.settings_ui.settings_mut());
                app.settings_ui.persist();
            }
            crate::update::UpdateState::Ready { version } => {
                app.settings_ui.set_update_status_ok(format!(
                    "Update {version} installed. Restart to finish."
                ));
            }
            _ => {}
        }
        ctx.request_repaint();
    } else if app.update.is_busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// Open portal ScreenCast after the window is up (startup must not block on the picker).
///
/// Runs once: `shared_capturer_open_may_block()` stays true for the whole Wayland
/// session, so treating a finished probe as idle would spawn a thread and
/// `request_repaint()` every frame.
#[cfg(all(feature = "native-runtime", target_os = "linux"))]
fn poll_deferred_capture_probe(app: &mut SqyreApp, ctx: &egui::Context) {
    use std::sync::mpsc::TryRecvError;
    use std::time::Duration;

    if app.lifecycle.portal_probe.finished || app.lifecycle.permissions_intro.is_some() {
        return;
    }

    if app.lifecycle.portal_probe.pending.is_none() {
        if !sqyre_ports::shared_capturer_open_may_block() {
            app.lifecycle.portal_probe.finished = true;
            app.start_deferred_hotkeys();
            return;
        }
        let now = std::time::Instant::now();
        match app.lifecycle.portal_probe.not_before {
            None => {
                app.lifecycle.portal_probe.not_before = Some(now + Duration::from_millis(750));
                ctx.request_repaint_after(Duration::from_millis(750));
                return;
            }
            Some(t) => {
                if let Some(wait) = t.checked_duration_since(now) {
                    ctx.request_repaint_after(wait);
                    return;
                }
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        app.lifecycle.portal_probe.pending = Some(rx);
        std::thread::spawn(move || {
            let result = match sqyre_capture::shared_capturer() {
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            };
            let _ = tx.send(result);
        });
    }

    let Some(rx) = app.lifecycle.portal_probe.pending.as_ref() else {
        return;
    };
    match rx.try_recv() {
        Ok(Ok(())) => {
            app.lifecycle.portal_probe.pending = None;
            app.lifecycle.portal_probe.finished = true;
            app.start_deferred_hotkeys();
            apply_main_monitor_resolution(&mut app.workspace.catalog);
            let _ =
                crate::catalog::prepare_catalog(&mut app.workspace.catalog, &mut app.workspace.db);
            ctx.request_repaint();
        }
        Ok(Err(warn)) => {
            let warn = format!(
                "Screen capture unavailable: {}",
                sqyre_ui::widgets::status_banner::user_error_detail(&warn)
            );
            app.lifecycle.portal_probe.pending = None;
            app.lifecycle.portal_probe.finished = true;
            app.start_deferred_hotkeys();
            app.workspace.platform_warning = Some(match app.workspace.platform_warning.take() {
                Some(existing) => format!("{existing}\n{warn}"),
                None => warn,
            });
            ctx.request_repaint();
        }
        Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
        Err(TryRecvError::Disconnected) => {
            app.lifecycle.portal_probe.pending = None;
            app.lifecycle.portal_probe.finished = true;
            app.start_deferred_hotkeys();
        }
    }
}
