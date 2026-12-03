//! Floating dialog compose (data editor, settings, builders, logs, …).

use crate::paint_ctx::CatalogPaint;
use crate::SqyreApp;
use eframe::egui;
use sqyre_persist::CatalogView;
use std::sync::atomic::Ordering;

use super::overlay_sync::action_display_name;

pub fn show_logs_window(
    app: &mut SqyreApp,
    ctx: &egui::Context,
    pending_scale: Option<&crate::widgets::ViewportScaleEvent>,
) {
    let Some(action_id) = app.run_session.logs_window else {
        return;
    };
    let title = format!("Logs — {}", action_display_name(app, action_id));
    let is_running = app.run_session.state.running.load(Ordering::SeqCst);
    match crate::action_logs_ui::show_logs_window(
        ctx,
        action_id,
        &title,
        &app.run_session.action_log,
        &mut app.run_session.logs_state,
        &mut app.assets.preview_tooltips,
        is_running,
        pending_scale,
    ) {
        crate::action_logs_ui::LogsNav::Stay => {}
        crate::action_logs_ui::LogsNav::Close => {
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
            &mut crate::settings::SettingsData {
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
    match app.macro_prompt_builder.show(
        ctx,
        &app.workspace.macros,
        CatalogView::from(&app.workspace.catalog),
        pending_scale,
    ) {
        crate::macro_prompt_builder::PromptBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_prompt_builder(*macro_);
        }
        crate::macro_prompt_builder::PromptBuilderOutcome::None => {}
    }
    match app.macro_yaml_builder.show(
        ctx,
        &app.workspace.macros,
        CatalogView::from(&app.workspace.catalog),
        pending_scale,
        app.run_session.state.running.load(Ordering::SeqCst),
    ) {
        crate::macro_yaml_builder::YamlBuilderOutcome::ApplyMacro(macro_) => {
            app.apply_macro_from_yaml_builder(*macro_);
        }
        crate::macro_yaml_builder::YamlBuilderOutcome::ImportMacro(macro_) => {
            app.import_macro_from_yaml_builder(*macro_);
        }
        crate::macro_yaml_builder::YamlBuilderOutcome::None => {}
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
    use crate::app_run::{PendingProjectionRun, ProjectionGate};
    use crate::help_text as ht;
    use sqyre_android::{bridge, frames, Projection};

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

    let id = egui::Id::new("sqyre_projection_run_gate");
    let bounds = crate::widgets::dialog_constrain_rect(ctx);
    let frame = crate::theme::popup_frame_ctx(ctx);
    let margin = frame.total_margin().sum();
    let body_w = (bounds.width() - margin.x).clamp(0.0, 440.0);
    let mut request = false;
    let mut cancel = false;
    egui::Modal::new(id)
        .area(
            egui::Modal::default_area(id)
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(bounds.center())
                .constrain_to(bounds),
        )
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(body_w);
            ui.label(
                egui::RichText::new("Screen recording needed")
                    .strong()
                    .heading(),
            );
            match state {
                ProjectionGate::Ask => {
                    ui.label(
                        egui::RichText::new(format!(
                            "\"{macro_name}\" reads the screen — image search, OCR, and \
                             find pixel can't see it without recording."
                        ))
                        .weak(),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Android will ask to record the screen. The macro starts right \
                             after it is allowed.",
                        )
                        .weak()
                        .small(),
                    );
                    ui.horizontal(|ui| {
                        request = crate::widgets::confirm_icon_button(ui, "Continue")
                            .on_hover_text(ht::OVL_REC_PROMPT)
                            .clicked();
                        cancel = crate::widgets::consume_escape(ui)
                            || crate::widgets::cancel_icon_button(ui, "Cancel").clicked();
                    });
                }
                ProjectionGate::Waiting => {
                    ui.horizontal(|ui| {
                        crate::widgets::brand_spinner(ui);
                        ui.weak("Waiting for Android's screen recording prompt…");
                    });
                    cancel = crate::widgets::consume_escape(ui)
                        || crate::widgets::cancel_icon_button(ui, "Cancel").clicked();
                }
                ProjectionGate::Denied => {
                    crate::widgets::warn_icon(ui, "Screen recording was declined.");
                    ui.label(
                        egui::RichText::new(format!("\"{macro_name}\" cannot run without it."))
                            .weak()
                            .small(),
                    );
                    ui.horizontal(|ui| {
                        request = crate::widgets::icon_button(
                            ui,
                            egui_phosphor::regular::ARROW_CLOCKWISE,
                            "Try again",
                        )
                        .on_hover_text(ht::OVL_REC_PROMPT_AGAIN)
                        .clicked();
                        cancel = crate::widgets::consume_escape(ui)
                            || crate::widgets::cancel_icon_button(ui, "Cancel").clicked();
                    });
                }
            }
        });

    if cancel {
        *app.run_session.state.status.lock() = format!("Cancelled — \"{macro_name}\" was not run.");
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
                crate::log::warn(format_args!("projection run gate: {e}"));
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
            crate::log::warn(format!("save settings after permissions intro: {e}"));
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
