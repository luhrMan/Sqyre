//! Floating dialog compose (data editor, settings, builders, logs, …).

use crate::SqyreApp;
use eframe::egui;
use sqyre_persist::CatalogView;
use sqyre_ui::paint_ctx::CatalogPaint;
use std::sync::atomic::Ordering;

use super::overlay_sync::action_display_name;

pub fn show_logs_window(
    app: &mut SqyreApp,
    ctx: &egui::Context,
    pending_scale: Option<&sqyre_ui::layout::ViewportScaleEvent>,
) {
    let Some(action_id) = app.run_session.logs_window else {
        return;
    };
    let title = format!("Logs — {}", action_display_name(app, action_id));
    let is_running = app.run_session.state.running.load(Ordering::SeqCst);
    match sqyre_ui::action_logs_ui::show_logs_window(
        ctx,
        sqyre_ui::action_logs_ui::LogsTarget {
            action_id,
            title: &title,
            is_running,
        },
        &app.run_session.action_log,
        &mut app.run_session.logs_state,
        &mut app.assets.preview_tooltips,
        pending_scale,
    ) {
        sqyre_ui::action_logs_ui::LogsNav::Stay => {}
        sqyre_ui::action_logs_ui::LogsNav::Close => {
            app.run_session.logs_window = None;
            app.run_session.logs_state.clear();
        }
    }
}

/// Data editor, settings, variables, add-action picker, logs.
pub fn show_floating_windows(app: &mut SqyreApp, ctx: &egui::Context) {
    // Copy so later `&mut app` borrows do not conflict with a pending ref.
    let pending = app.viewport_scale.pending;
    let pending_scale = pending.as_ref();
    {
        let mut paint = CatalogPaint {
            catalog: CatalogView::from(&app.workspace.catalog),
            icons: &mut app.assets.icon_cache,
            previews: &mut app.assets.preview_tooltips,
        };
        app.run_session
            .run_prompt
            .paint(ctx, &mut paint, pending_scale);
    }
    show_logs_window(app, ctx, pending_scale);
    app.refresh_focused_program_hint();
    app.data_editor.show_modals(
        crate::data_editor_ctx!(app, ctx, pending_scale),
        &mut app.assets.preview_tooltips,
    );
    if app.data_editor.take_hotkey_refresh() {
        app.refresh_macro_hotkey_bindings();
    }

    {
        app.settings_ui.show_modals(
            ctx,
            &mut sqyre_ui::settings::SettingsData {
                db: &mut app.workspace.db,
                macros: &mut app.workspace.macros,
                catalog: &mut app.workspace.catalog,
            },
            &app.run_session.macro_hotkeys,
            pending_scale,
        );
        if app.settings_ui.restart_requested {
            app.settings_ui.restart_requested = false;
            crate::update::restart_app(&mut app.lifecycle.instance_lock);
        }
    }
    #[cfg(feature = "native-runtime")]
    show_permissions_intro(app, ctx);
    #[cfg(all(feature = "native-runtime", target_os = "android"))]
    show_projection_run_gate(app, ctx);
}

/// How often the consent gate repaints while it waits on the system dialog.
#[cfg(all(feature = "native-runtime", target_os = "android"))]
const PROJECTION_GATE_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// Android: a screen-reading macro was asked to run without MediaProjection
/// consent. The modal explains, fires the system dialog on Continue, and the
/// queued run starts itself once the projection reports `Running`.
#[cfg(all(feature = "native-runtime", target_os = "android"))]
fn show_projection_run_gate(app: &mut SqyreApp, ctx: &egui::Context) {
    use crate::app_run::PendingProjectionRun;
    use sqyre_android::{bridge, frames, Projection};
    use sqyre_ui::run::gate::{GateIntent, ProjectionGate};

    if app.lifecycle.pending_projection_run.is_none() {
        if let Some(macro_name) = crate::app_run::take_android_projection_request() {
            app.lifecycle.pending_projection_run = Some(PendingProjectionRun {
                macro_name,
                state: ProjectionGate::Ask,
            });
        }
    }
    // Consent can also arrive from another surface (Settings → Permissions, the
    // first-start popup); grant starts the queued run regardless of gate state.
    if frames().projection() == Projection::Running {
        if let Some(pending) = app.lifecycle.pending_projection_run.take() {
            app.start_macro_by_name(&pending.macro_name, ctx);
        }
        return;
    }
    let Some(pending) = app.lifecycle.pending_projection_run.as_mut() else {
        return;
    };
    if !app
        .workspace
        .macros
        .iter()
        .any(|m| m.name.eq_ignore_ascii_case(&pending.macro_name))
    {
        app.lifecycle.pending_projection_run = None;
        return;
    }
    if pending.state == ProjectionGate::Waiting && frames().projection() == Projection::Stopped {
        pending.state = ProjectionGate::Denied;
    }
    let macro_name = pending.macro_name.clone();
    let state = pending.state;
    ctx.request_repaint_after(PROJECTION_GATE_POLL);

    let intent = sqyre_ui::run::gate::show_projection_gate(ctx, &macro_name, state);
    let cancel = intent == Some(GateIntent::Cancel);
    let request = intent == Some(GateIntent::Request);
    if cancel {
        app.run_session
            .state
            .status
            .set_ok(format_args!("Cancelled — \"{macro_name}\" was not run."));
        app.lifecycle.pending_projection_run = None;
        return;
    }
    if request {
        frames().rearm();
        match bridge::request_projection() {
            Ok(()) => {
                if let Some(pending) = app.lifecycle.pending_projection_run.as_mut() {
                    pending.state = ProjectionGate::Waiting;
                }
            }
            Err(e) => {
                sqyre_ui::log::warn(format_args!("projection run gate: {e}"));
            }
        }
    }
}

/// First-start permissions popup. Confirming saves the flag; once every prompt has been
/// shown the deferred startup work (portal probe on Linux, hotkeys) resumes.
#[cfg(feature = "native-runtime")]
fn show_permissions_intro(app: &mut SqyreApp, ctx: &egui::Context) {
    let Some(intro) = app.lifecycle.permissions_intro.as_mut() else {
        return;
    };
    if intro.show(ctx) {
        app.settings_ui
            .settings_mut()
            .runtime
            .permissions_intro_done = true;
        if let Err(e) = app.settings_ui.save_settings() {
            sqyre_ui::log::warn(format!("save settings after permissions intro: {e}"));
        }
    }
    if !intro.finished() {
        return;
    }
    app.lifecycle.permissions_intro = None;
    // Linux starts hotkeys from `poll_deferred_capture_probe`, after the portal picker.
    #[cfg(not(target_os = "linux"))]
    app.start_deferred_hotkeys();
    ctx.request_repaint();
}
