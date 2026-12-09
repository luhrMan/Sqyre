//! Macro overlay sync and action-name helpers for floating hosts.

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_domain::ActionId;
use std::sync::atomic::Ordering;

/// Always-on-top macro buttons (settings-backed); hidden while recording is armed.
///
/// Gated by `overlay-buttons` (on by default with `native-runtime`). Iterate the
/// host with `cargo run -p sqyre-overlay --features sandbox --bin overlay_sandbox`.
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub fn sync_macro_overlay(app: &mut SqyreApp, ctx: &egui::Context) {
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))]
    app.overlay
        .macro_overlay
        .set_press_stops_run(app.settings_ui.settings().overlay.overlay_press_stops_run);
    app.overlay.macro_overlay.set_show_over_sqyre(
        app.settings_ui
            .settings()
            .overlay
            .overlay_buttons_over_sqyre,
    );
    sqyre_ports::set_overlay_buttons_in_detection(
        app.settings_ui
            .settings()
            .overlay
            .overlay_buttons_in_detection,
    );
    app.overlay
        .macro_overlay
        .set_visibility_map(app.overlay.overlay_visibility.found_map());
    let moves = app.overlay.macro_overlay.drain_moves();
    let ppp = ctx.pixels_per_point();
    apply_overlay_and_hub_moves(app, moves, ppp);
    if app.hotkey.screen_click.is_armed() || app.hotkey.macro_record_bridge.is_armed() {
        app.snap_quick_access_fan_closed();
        app.overlay.macro_overlay.set_hub_fan(false, true);
        app.overlay.macro_overlay.set_hub_fan_interactive(false);
        app.overlay.macro_overlay.set_hub_fan_dismiss(false);
        // Comment above: hidden while recording — clear native buttons (do not leave last sync).
        app.overlay.macro_overlay.sync(
            ctx,
            &[],
            None,
            &app.workspace.catalog,
            &app.hotkey.pending_hotkey_macros,
            None,
            &[],
            false,
        );
        return;
    }

    let editor_shown = app.shell.page == crate::shell::Page::DataEditor;
    let relocate = editor_shown && app.data_editor.overlay_relocate_mode();
    let relocate_program = app
        .data_editor
        .overlay_relocate_program()
        .filter(|_| editor_shown)
        .map(str::to_owned);
    // Overlay editor open: hub is a normal General button (same drag + live
    // preview path as every other overlay button). Fan satellites stay down.
    // Outside the editor: hub_btns owns the face + fan; hub is excluded from
    // the macro button list so it is not drawn twice.
    let hub_cfg = resolve_hub_overlay_config(app);
    let (hub_btns, buttons) = if relocate {
        app.snap_quick_access_fan_closed();
        app.overlay.macro_overlay.set_hub_fan(false, true);
        app.overlay.macro_overlay.set_hub_fan_interactive(false);
        app.overlay.macro_overlay.set_hub_fan_dismiss(false);
        let mut buttons: Vec<_> = {
            let all = app
                .settings_ui
                .settings()
                .overlay
                .overlay_buttons
                .iter()
                .filter(|b| !sqyre_persist::is_quick_access_hub_id(&b.id));
            match relocate_program.as_deref() {
                Some(prog) => all.filter(|b| b.program == prog).cloned().collect(),
                None => Vec::new(),
            }
        };
        // Include the hub in the normal list when editing General so drag and
        // overlay_edit_preview behave like other buttons (snap only on drop).
        if relocate_program.as_deref() == Some(sqyre_domain::GENERAL_PROGRAM) {
            if let Some(hub) = hub_cfg {
                buttons.insert(0, hub);
            }
        }
        (Vec::new(), buttons)
    } else {
        let hub_btns = match &hub_cfg {
            Some(hub) => {
                // Host owns satellite travel on its poll clock so the fan stays
                // smooth while Sqyre is unfocused (egui ROOT starves on Wayland).
                // Specs always carry rested slots; host lerps from park → rest.
                app.overlay
                    .macro_overlay
                    .set_hub_fan(app.quick_access.expanded, false);
                let fan_t = app.quick_access_fan_t();
                let fan_open = app.quick_access.expanded || fan_t > 0.001;
                // Host gates satellite hits until fully open; pass expanded so a
                // late egui frame is not required to arm ShapeInput.
                app.overlay
                    .macro_overlay
                    .set_hub_fan_interactive(app.quick_access.expanded);
                app.overlay.macro_overlay.set_hub_fan_dismiss(fan_open);
                crate::overlay::quick_access::hub_overlay_buttons(hub, 1.0, ppp, false)
            }
            None => Vec::new(),
        };
        let buttons: Vec<_> = app
            .settings_ui
            .settings()
            .overlay
            .overlay_buttons
            .iter()
            .filter(|b| !sqyre_persist::is_quick_access_hub_id(&b.id))
            .cloned()
            .collect();
        (hub_btns, buttons)
    };
    let close_dist = app
        .settings_ui
        .settings()
        .runtime
        .image_search_close_matches_distance;
    app.overlay
        .overlay_visibility
        .set_paused(app.run_session.state.running.load(Ordering::SeqCst));
    app.overlay.overlay_visibility.tick(
        ctx,
        &buttons,
        &app.workspace.catalog,
        close_dist,
        app.overlay.macro_overlay.last_foreign_focus(),
    );
    // While relocating, hub live-edits go through the normal overlay preview.
    // At runtime the hub is only in hub_btns — drop a hub preview there.
    let preview = app
        .data_editor
        .overlay_edit_preview()
        .filter(|_| editor_shown)
        .filter(|btn| relocate || !sqyre_persist::is_quick_access_hub_id(&btn.id));
    let running_macro = app
        .run_session
        .state
        .running
        .load(Ordering::SeqCst)
        .then(|| {
            app.workspace
                .selected_macro_index()
                .map(|idx| app.workspace.macros[idx].name.as_str())
        })
        .flatten();
    app.overlay.macro_overlay.sync(
        ctx,
        &buttons,
        preview.as_ref(),
        &app.workspace.catalog,
        &app.hotkey.pending_hotkey_macros,
        running_macro,
        &hub_btns,
        relocate,
    );
    #[cfg(target_os = "android")]
    crate::app::run::refresh_android_overlay_kit(app, ctx);
}

/// Saved hub button with locked chrome (brand icon, clear face).
///
/// Live form size/position/opacity while the hub is selected is applied via
/// [`DataEditor::overlay_edit_preview`] during Overlay relocate — same as other
/// buttons — so this helper only supplies the settings-backed face for the
/// runtime fan path and the relocate button list seed.
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
fn resolve_hub_overlay_config(app: &SqyreApp) -> Option<sqyre_persist::OverlayButtonConfig> {
    let mut hub = app
        .settings_ui
        .settings()
        .overlay
        .overlay_buttons
        .iter()
        .find(|b| sqyre_persist::is_quick_access_hub_id(&b.id))
        .cloned()?;
    hub.program = sqyre_domain::GENERAL_PROGRAM.into();
    hub.macro_name = sqyre_persist::QUICK_ACCESS_HUB_ID.into();
    hub.icon = sqyre_persist::QUICK_ACCESS_HUB_ICON.into();
    hub.point.clear();
    hub.border_width = 0.0;
    hub.border_alpha = 0;
    hub.bg_alpha = 0;
    hub.visibility_gate = Default::default();
    Some(hub)
}

#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
fn apply_overlay_and_hub_moves(
    app: &mut SqyreApp,
    moves: Vec<sqyre_overlay::OverlayButtonMove>,
    ppp: f32,
) {
    if moves.is_empty() {
        return;
    }
    let ppp = ppp.max(0.01);
    let mut relocated = Vec::new();
    for m in moves {
        if sqyre_persist::is_quick_access_hub_id(&m.id) {
            let size_pt = app
                .settings_ui
                .settings()
                .overlay
                .overlay_buttons
                .iter()
                .find(|b| sqyre_persist::is_quick_access_hub_id(&b.id))
                .map(|b| b.size)
                .unwrap_or(sqyre_persist::DEFAULT_OVERLAY_BUTTON_SIZE);
            let size_px = (size_pt * ppp).round().max(1.0);
            let x = m.x as f32;
            let y = m.y as f32;
            let (mon_x, mon_y, mon_w, mon_h) = sqyre_ui::host::desktop::monitor_for_point(x, y);
            let (_edge, sx, sy) =
                sqyre_persist::snap_hub_xy_to_monitor(x, y, size_px, mon_x, mon_y, mon_w, mon_h);
            relocated.push((m.id, sx.round() as i32, sy.round() as i32));
        } else {
            relocated.push((m.id, m.x, m.y));
        }
    }
    app.data_editor
        .apply_overlay_relocations(app.settings_ui.settings_mut(), relocated);
}

#[cfg(all(feature = "native-runtime", not(feature = "overlay-buttons")))]
pub fn sync_macro_overlay(_app: &mut SqyreApp, _ctx: &egui::Context) {}

#[cfg(not(feature = "native-runtime"))]
pub fn sync_macro_overlay(_app: &mut SqyreApp, _ctx: &egui::Context) {}

pub(super) fn action_display_name(app: &SqyreApp, action_id: ActionId) -> String {
    if app.workspace.macros.is_empty() {
        return action_id.as_str();
    }
    let idx = app
        .workspace
        .selected_macro
        .min(app.workspace.macros.len() - 1);
    let root = &app.workspace.macros[idx].root;
    let action = if action_id.is_root() {
        Some(root)
    } else {
        root.find_by_id(action_id)
    };
    action
        .map(|a| a.display_name())
        .unwrap_or_else(|| action_id.as_str())
}
