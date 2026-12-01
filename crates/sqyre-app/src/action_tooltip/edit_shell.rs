//! Pinned action edit window shell (Save/Cancel chrome + scroll).

use super::edit;
use super::edit_header::paint_action_edit_header;
use super::geom::{tip_max_width, TIP_FALLBACK_ORIGIN};
use super::sections;
use super::{apply_picker_result, TooltipState};
use crate::paint_ctx::{CatalogPaint, EditFieldsCtx, RecordBridges, TipUiCtx, VarTheme};
use crate::pickers::{self, ActivePicker};
use crate::widgets::SaveCancel;
use eframe::egui::{self, Key, Order, Vec2};
use sqyre_domain::{action_type_label, Action, ActionId, Macro};
use sqyre_ui_model::action_pastel_color;

pub(super) fn edit_tip_area_id(action_id: ActionId) -> egui::Id {
    // Bump salt when changing default/min/max sizing so persisted locked sizes are discarded.
    egui::Id::new(("action_edit_tip", "grow_v12", action_id))
}
fn edit_window_user_resized(ctx: &egui::Context, area_id: egui::Id) -> bool {
    let dragged = |id: egui::Id| {
        ctx.read_response(id)
            .is_some_and(|r| r.dragged() || r.drag_stopped())
    };
    for salt in [
        "left",
        "right",
        "top",
        "bottom",
        "left_top",
        "right_top",
        "left_bottom",
        "right_bottom",
    ] {
        if dragged(area_id.with(salt)) {
            return true;
        }
    }
    // Interior Resize corner widget used by `Window`.
    dragged(area_id.with("resize").with("__resize_corner"))
}

/// Primary click outside the edit window, once it has already been on screen.
///
/// `blocked` skips the check while a record modal or screen click owns the
/// pointer. Layers above the window (combo menus, suggestion lists, pickers)
/// and sublayers of the window itself are not outside.
fn edit_tip_clicked_outside(ctx: &egui::Context, area_id: egui::Id, blocked: bool) -> bool {
    if blocked {
        return false;
    }
    let layer = egui::LayerId::new(Order::Middle, area_id);
    let was_open = ctx.memory(|m| m.areas().visible_last_frame(&layer));
    if !was_open {
        return false;
    }
    let Some(pos) = ctx.input(|i| {
        if i.pointer.button_clicked(egui::PointerButton::Primary) {
            i.pointer.interact_pos()
        } else {
            None
        }
    }) else {
        return false;
    };
    if ctx
        .memory(|m| m.area_rect(area_id))
        .is_some_and(|rect| rect.contains(pos))
    {
        return false;
    }
    if let Some(hit) = ctx.layer_id_at(pos) {
        if hit.order > Order::Middle {
            return false;
        }
        if hit == layer || ctx.memory(|m| m.areas().parent_layer(hit) == Some(layer)) {
            return false;
        }
    }
    true
}
pub(super) fn show_edit_window(
    state: &mut TooltipState,
    ctx: &egui::Context,
    macro_: &mut Macro,
    macros: &[(String, Vec<String>)],
    ui: &mut TipUiCtx<'_>,
    before_mutate: &mut dyn FnMut(&Action),
) -> Vec<ActionId> {
    let TipUiCtx {
        paint,
        theme,
        bridges,
        compact_program_headers,
        pending_scale,
    } = ui;
    let VarTheme { is_dark, .. } = *theme;
    let (action_id, anchor, type_key) = match state {
        TooltipState::Edit(edit) => (edit.action_id, edit.anchor, edit.draft.type_key()),
        _ => return Vec::new(),
    };

    let label = action_type_label(type_key);
    let pastel = crate::theme::rgba(action_pastel_color(type_key, is_dark));
    let screen = crate::widgets::dialog_constrain_rect(ctx);
    let max_w = tip_max_width(screen.width());
    // Grow with content from a modest default; ScrollArea caps at the window height.
    // Type pill + Save row + separator + popup frame margins (density-aware).
    let edit_chrome = {
        let m = crate::theme::chrome_inner_margin_ctx(ctx);
        let row = ctx
            .global_style()
            .as_ref()
            .spacing
            .interact_size
            .y
            .max(crate::theme::SPACE_12 + crate::theme::SPACE_4 + crate::theme::SPACE_2);
        f32::from(m.top + m.bottom) + row * 2.0 + crate::theme::SPACE_8 + crate::theme::SPACE_4
    };
    let max_scroll_h =
        (screen.height() - edit_chrome).max(crate::theme::SPACE_8 * 12.0 + crate::theme::SPACE_4);

    // Picker modal first (foreground); apply result onto draft.
    if let TooltipState::Edit(edit) = state {
        let result = pickers::show_active_picker(
            ctx,
            &mut edit.picker,
            paint,
            macros,
            *compact_program_headers,
            *pending_scale,
        );
        apply_picker_result(&mut edit.draft, result);
    }

    let catalog = paint.catalog;
    let CatalogPaint {
        icons, previews, ..
    } = paint;

    let mut save = false;
    let mut cancel = false;
    let mut open = true;

    // Stable Area id (also keys egui's resize state as `area_id.with("resize")`).
    let area_id = edit_tip_area_id(action_id);
    let (fitting, fit_fields_h) = match state {
        TooltipState::Edit(edit) => (edit.auto_fit, edit.fields_height),
        _ => (false, 0.0),
    };
    // While fitting, raise min height to the last measured fields column so
    // egui's sticky Resize `desired_size` grows. Content is pinned with
    // `fill_resize_body` so sections cannot lock/ratchet horizontal size.
    let fit_min_h = if fitting && fit_fields_h > 0.0 {
        (edit_chrome + fit_fields_h.min(max_scroll_h))
            .clamp(crate::theme::SPACE_12 * 4.0, screen.height())
    } else {
        crate::theme::SPACE_12 * 4.0
    };

    // Popup chrome (no title bar). Height is driven by `fit_min_h` while
    // `auto_fit` is set. Default width matches the view tip; user can drag
    // wider (up to the dialog edge margin) or narrower (down to min_size).
    // `fit_dialog_popup` already caps max_size to `dialog_constrain_rect`.
    crate::widgets::fit_dialog_popup(
        egui::Window::new(label)
            .open(&mut open)
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_pos(anchor + Vec2::new(crate::theme::SPACE_12, crate::theme::SPACE_12))
            .default_size([max_w, 1.0])
            .min_size([crate::widgets::FLOATER_MIN_COMPACT[0], fit_min_h])
            .frame(crate::theme::popup_frame_ctx(ctx)),
        ctx,
        area_id,
        *pending_scale,
    )
    .show(ctx, |ui| {
        crate::widgets::fill_resize_body(ui, |ui| {
            let (err, save_enabled) = match state {
                TooltipState::Edit(edit) => (edit.error.as_deref(), edit.save_enabled()),
                _ => (None, false),
            };
            match paint_action_edit_header(ui, label, pastel, None, err, save_enabled, true) {
                SaveCancel::Cancel => cancel = true,
                SaveCancel::Save => save = true,
                SaveCancel::None => {}
            }
            if let TooltipState::Edit(edit) = state {
                let mut fields = EditFieldsCtx {
                    paint: CatalogPaint {
                        catalog,
                        icons,
                        previews,
                    },
                    bridges: RecordBridges {
                        key_record: bridges.key_record,
                        hotkey_record: bridges.hotkey_record,
                        macro_hotkeys: bridges.macro_hotkeys,
                        screen_click: bridges.screen_click,
                    },
                    theme: *theme,
                    macros,
                    active_macro: Some(&*macro_),
                };
                let scroll_h = ui
                    .available_height()
                    .max(TIP_FALLBACK_ORIGIN)
                    .min(max_scroll_h);
                // No x-shrink: the window is user-resized, not content-sized, so
                // a shrunk viewport would float the V-bar left of the frame edge.
                let measured = crate::widgets::show_dialog_scroll_mod(
                    ui,
                    ui.available_width(),
                    scroll_h,
                    |s| s.id_salt("edit_fields"),
                    |ui| {
                        edit::paint_edit_fields(
                            ui,
                            &mut edit.draft,
                            &mut edit.picker,
                            &mut fields,
                        );
                    })
                    .content_size
                    .y;
                let prev_h = edit.fields_height;
                let height_stable = (measured - prev_h).abs() <= 1.0;
                if !height_stable {
                    ui.ctx().request_repaint();
                }
                edit.fields_height = measured;

                let refit = sections::take_edit_tip_refit(ui.ctx());
                if refit {
                    edit.auto_fit = true;
                    #[cfg(feature = "native-runtime")]
                    if sqyre_ports::disk_logging_enabled() {
                        sqyre_ports::event_log(
                            "SQYRE_EDIT_TIP",
                            &[
                                ("refit", "advanced"),
                                ("measured", &format!("{measured:.0}")),
                                ("prev", &format!("{prev_h:.0}")),
                                ("fit_min", &format!("{fit_min_h:.0}")),
                            ],
                        );
                    }
                    ui.ctx().request_repaint();
                } else if edit.auto_fit {
                    if measured > 0.0 && height_stable && fitting {
                        // Settle only after a frame that applied fit_min_h.
                        edit.auto_fit = false;
                        #[cfg(feature = "native-runtime")]
                        if sqyre_ports::disk_logging_enabled() {
                            sqyre_ports::event_log(
                                "SQYRE_EDIT_TIP",
                                &[
                                    ("fit", "settle"),
                                    ("measured", &format!("{measured:.0}")),
                                    ("fit_min", &format!("{fit_min_h:.0}")),
                                ],
                            );
                        }
                    } else {
                        ui.ctx().request_repaint();
                    }
                }
            }

            if ui.input(|i| i.key_pressed(Key::Enter))
                && !ui.input(|i| i.modifiers.shift)
            {
                // Don't steal Enter while a picker is open, a focused widget in
                // this window owns the key, or another window is on top (same
                // layering rule as Escape).
                if matches!(state, TooltipState::Edit(edit) if matches!(edit.picker, ActivePicker::None))
                    && crate::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
                    && !crate::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
                {
                    save = true;
                }
            }
        });
    });

    if edit_window_user_resized(ctx, area_id) {
        if let TooltipState::Edit(edit) = state {
            edit.auto_fit = false;
        }
    }

    // Click outside the window cancels, same as the Close button and Escape.
    // The click that opened the editor is still in this frame's input, and the
    // window was not visible last frame, so that click does not dismiss it.
    // Clicks on a popup, menu, or picker (layers above the window) stay with
    // that surface. Record modals and an armed screen click own the pointer.
    let record_busy = bridges.key_record.is_open()
        || bridges.hotkey_record.is_open()
        || bridges.screen_click.is_armed();
    if !cancel && edit_tip_clicked_outside(ctx, area_id, record_busy) {
        cancel = true;
    }

    if !open || cancel {
        return state.cancel();
    }
    if save {
        // Snapshot for expression checks without conflicting with `&mut root`.
        let snap = Macro {
            name: macro_.name.clone(),
            root: macro_.root.clone(),
            global_delay: macro_.global_delay,
            keyboard_delay: macro_.keyboard_delay,
            mouse_delay: macro_.mouse_delay,
            hotkey: macro_.hotkey.clone(),
            hotkey_trigger: macro_.hotkey_trigger.clone(),
            tags: macro_.tags.clone(),
            variable_decls: macro_.variable_decls.clone(),
            variables: macro_.variables.clone(),
        };
        let _ = state.try_save_validated(&mut macro_.root, Some(&snap), before_mutate);
    }
    Vec::new()
}
