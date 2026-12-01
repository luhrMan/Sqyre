//! Window top bar (brand / Data Editor / Settings), footer (delay / hotkey / builders), and action chrome.

use crate::help_text as ht;
use crate::macro_meta::collect_macro_tag_completions;
use crate::theme;
use crate::SqyreApp;
use eframe::egui::{self, Color32};
use sqyre_hotkeys::{format_hotkey, HotkeyTrigger};
use sqyre_persist::CatalogView;
use sqyre_ui_model::action_pastel_color;
use std::sync::atomic::Ordering;

/// Compact toolbar control: icon glyph + hover label.
pub fn toolbar_icon(ui: &mut egui::Ui, glyph: &str, tip: &str, enabled: bool) -> egui::Response {
    toolbar_icon_colored(ui, glyph, tip, enabled, None)
}

/// Compact toolbar control with an optional fixed glyph color.
fn toolbar_icon_colored(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    enabled: bool,
    color: Option<Color32>,
) -> egui::Response {
    ui.add_enabled(enabled, crate::widgets::IconButton::new(glyph, tip, color))
}

/// Full-width window header above the macro list and central panel:
/// left brand column with Data Editor / Settings under it, mid name/tags,
/// right window chrome over the macro-list toggle.
/// Must be shown before the side panel so it spans the whole window width.
pub fn top_bar(app: &mut SqyreApp, ui: &mut egui::Ui) {
    egui::Panel::top("app_top_bar")
        .frame(egui::Frame::side_top_panel(ui.style()))
        .show(ui, |ui| {
            let undecorated = !app.settings_ui.settings().ui.window_decorations;

            if undecorated {
                // Interact first so later chrome keeps click priority; empty
                // gaps still drag/double-click the native window.
                crate::window_frame::top_bar_window_drag(ui, ui.max_rect());
            }
            crate::widgets::show_overflow(ui, "app_top_bar", 1.0, |ui| {
                brand_header(app, ui);
            });
        });
}

fn brand_header(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    // Two-band header via ordinary stacks — no absolute tag-plane packing:
    //   [Brand]     [Name …]              [window chrome]
    //   [DE][⚙]    [Tags …]              [☰]
    let gap = ui.spacing().item_spacing.x;
    let icon_side = crate::widgets::icon_btn_side(ui);
    // First band matches name/tag pair frames (taller than bare icon buttons).
    let brand_band_h = crate::widgets::pair_row_height(ui);
    let undecorated = !app.settings_ui.settings().ui.window_decorations;
    let banner = app.update.show_banner()
        || matches!(&app.update.state, crate::update::UpdateState::Ready { .. });
    // Cap the trailing column so a full-width `vertical` cannot steal the mid strip.
    let right_w = {
        let mut w = brand_band_h;
        if undecorated {
            w = w.max(icon_side * 3.0 + gap * 2.0);
        }
        if banner {
            w = w.max(280.0);
        }
        w
    };

    // Top inset so name/tag fields are not flush with the panel edge (brand
    // glyph already sits inside its hit pad; the mid strip needs the same 2px).
    ui.add_space(theme::SPACE_2);

    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
        ui.vertical(|ui| {
            // Dense band gap — default item_spacing.y stacked brand+chrome taller
            // than the old overlapping tag-plane packing.
            let dense = egui::vec2(ui.spacing().item_spacing.x, theme::SPACE_2);
            crate::widgets::with_item_spacing(ui, dense, |ui| {
                let _ = paint_brand_button(app, ui);
                paint_left_chrome(app, ui);
            });
        });

        // Right column first so the mid strip receives leftover width.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            ui.scope(|ui| {
                ui.set_width(right_w);
                ui.vertical(|ui| {
                    let dense = egui::vec2(ui.spacing().item_spacing.x, theme::SPACE_2);
                    crate::widgets::with_item_spacing(ui, dense, |ui| {
                        // Match the brand hit height so an empty window-chrome row
                        // still parks the list toggle on the second band with DE/⚙.
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_w, brand_band_h),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if undecorated {
                                    crate::window_frame::window_control_buttons(ui);
                                }
                                show_update_banner(app, ui);
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            paint_list_toggle(app, ui);
                        });
                    });
                });
            });

            if let Some(idx) = app.workspace.selected_macro_index() {
                let mid_w = ui.available_width();
                if mid_w > 1.0 {
                    // Width-capped; force LTR so we do not inherit the parent RTL
                    // (which would paint the validation icon on the far right).
                    // Height follows name/tags — do not allocate `available_height()`
                    // (top panels often report 0).
                    ui.scope(|ui| {
                        ui.set_width(mid_w);
                        let dense = egui::vec2(ui.spacing().item_spacing.x, theme::SPACE_2);
                        crate::widgets::with_item_spacing(ui, dense, |ui| {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                                paint_name_and_tags(app, ui, idx, !running);
                            });
                        });
                    });
                }
            }
        });
    });
}

/// Data Editor / Settings (and wasm import/export) under the brand icon.
fn paint_left_chrome(app: &mut SqyreApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if toolbar_icon(ui, "📁", "Data Editor", true).clicked() {
            app.data_editor.request_open(ui.ctx());
        }
        let permissions_missing = app.settings_ui.permissions_missing();
        let settings_tip = if permissions_missing {
            "Settings: a permission is missing"
        } else {
            "Settings"
        };
        let settings_btn = toolbar_icon(ui, "⚙", settings_tip, true);
        if permissions_missing {
            crate::widgets::warn_badge(ui, settings_btn.rect);
        }
        if settings_btn.clicked() {
            app.settings_ui.request_open(ui.ctx());
        }
    });
}

fn paint_list_toggle(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let (list_glyph, list_tip) = if app.macro_list.open {
        ("▷", "Hide macro list")
    } else {
        ("☰", "Show macro list")
    };
    if toolbar_icon(ui, list_glyph, list_tip, true).clicked() {
        app.macro_list.open = !app.macro_list.open;
    }
}

/// Brand / command palette hit target at the top-left of the window.
/// Hit size matches [`crate::widgets::pair_row_height`] (name/tag pair frames);
/// the glyph is inset by [`theme::SPACE_2`] so hover chrome has pad around the
/// shield. While a macro runs the shield keeps its outline and the S becomes
/// the animated trace spinner shared with overlay buttons and loading slots.
fn paint_brand_button(app: &mut SqyreApp, ui: &mut egui::Ui) -> egui::Rect {
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    #[cfg(feature = "native-runtime")]
    let waking = sqyre_ports::pipewire_stream_waking();
    #[cfg(not(feature = "native-runtime"))]
    let waking = false;
    let busy = running || waking;
    let brand_tip = if waking {
        ht::CAPTURE_WAKE
    } else {
        ht::TB_PALETTE
    };
    let side = crate::widgets::pair_row_height(ui);
    let (hit_rect, icon_resp) =
        ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    // Inset glyph so the hover/press frame does not hug the shield edge.
    let icon_rect = hit_rect.shrink(theme::SPACE_2);
    let icon_resp = icon_resp
        .on_hover_text(brand_tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    // Same hover/press frame a `frame_when_inactive(false)` button draws.
    let state = icon_resp.widget_state();
    if !matches!(
        state,
        egui::widget_style::WidgetState::Inactive | egui::widget_style::WidgetState::Noninteractive
    ) {
        let visuals = ui.visuals().widgets.state(state);
        ui.painter().rect(
            hit_rect.expand(visuals.expansion),
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    icon_resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            if waking {
                ht::CAPTURE_WAKE
            } else {
                sqyre_ports::APP_NAME
            },
        )
    });
    if busy {
        // The shield stays; the S inside it becomes the trace spinner —
        // drawn into a hollow cut by `sqyre_shell` at the S's exact
        // viewBox region (`40.5 20.25 46.75 84` of the 128×128 shield).
        let shell = app.assets.icon_cache.sqyre_shell(ui.ctx());
        ui.painter().image(
            shell.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        let s_rect = egui::Rect::from_min_max(
            icon_rect.min
                + egui::vec2(
                    icon_rect.width() * (40.5 / 128.0),
                    icon_rect.height() * (20.25 / 128.0),
                ),
            icon_rect.min
                + egui::vec2(
                    icon_rect.width() * (87.25 / 128.0),
                    icon_rect.height() * (104.25 / 128.0),
                ),
        );
        sqyre_overlay::icons::paint_trace_spinner(ui, s_rect, sqyre_ui_theme::accent());
        // Pace like the run-glow pulse — a bare request_repaint can be
        // dropped on an idle window (see hotkey_wake), freezing the icon.
        ui.ctx()
            .request_repaint_after(sqyre_overlay::icons::SPINNER_TICK);
    } else {
        let tex = app.assets.icon_cache.sqyre_fallback(ui.ctx());
        ui.painter().image(
            tex.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
    if icon_resp.clicked() {
        app.command_palette.open_palette();
    }
    hit_rect
}

/// Selected macro's name entry, tag field to its right, created tags below.
fn paint_name_and_tags(app: &mut SqyreApp, ui: &mut egui::Ui, idx: usize, meta_enabled: bool) {
    let validation_err = sqyre_validate::validate_macro(&app.workspace.macros[idx])
        .err()
        .map(|e| format!("Validation: {e}"));
    // Left of the Name widget (same mid strip as name/tags).
    if let Some(err) = &validation_err {
        crate::widgets::error_icon(ui, err);
    }
    app.workspace
        .macro_meta
        .sync_selection(idx, &app.workspace.macros[idx]);
    let other_names: Vec<String> = app
        .workspace
        .macros
        .iter()
        .map(|m| m.name.clone())
        .collect();
    let all_tags = collect_macro_tag_completions(
        &app.workspace.macros,
        app.workspace
            .catalog
            .program_names()
            .map(|name| name.as_str()),
    );
    let program_icons = app
        .assets
        .icon_cache
        .program_name_icons(ui.ctx(), CatalogView::from(&app.workspace.catalog));
    let m = &mut app.workspace.macros[idx];
    let laid = app.workspace.macro_meta.paint_name_and_tags(
        ui,
        m,
        &other_names,
        &all_tags,
        meta_enabled,
        Some(&program_icons),
    );
    if laid.mutations.persist {
        app.persist_macro_at(idx);
    }
    if let Some(new_name) = laid.mutations.rename_to {
        app.rename_selected_macro(new_name);
    }
}

/// Halo behind the Run / Stop button, painted into a slot reserved before the button.
/// Pulses only when `animate`; otherwise it holds full strength so idle frames need no
/// repaint.
fn paint_run_glow(
    ui: &egui::Ui,
    slot: egui::layers::ShapeIdx,
    rect: egui::Rect,
    color: egui::Color32,
    animate: bool,
) {
    let pulse = crate::widgets::controls::glow_pulse_if(ui, animate);
    let rounding = ui.visuals().widgets.inactive.corner_radius;
    let halo = crate::widgets::controls::glow_halo_shapes(rect, rounding, color, pulse);
    ui.painter().set(slot, egui::Shape::Vec(halo));
}

/// Run button that becomes a red-glowing Stop button while a macro runs, followed by a separator.
///
/// Macro run status (formerly a floating INFO icon) lives in this button's hover tip.
fn paint_run_stop(app: &mut SqyreApp, ui: &mut egui::Ui, running: bool) {
    let status = app.run_session.state.status.lock().clone();
    let glow = (running || app.settings_ui.settings().ui.run_button_glow)
        .then(|| ui.painter().add(egui::Shape::Noop));
    let (icon, tip, color) = if running {
        let action = format!(
            "Stop (Esc). {} exits Sqyre (failsafe).",
            sqyre_hotkeys::FAILSAFE_LABEL
        );
        let tip = if status.is_empty() {
            action
        } else {
            format!("{status}\n\n{action}")
        };
        ("⏹", tip, theme::MACRO_STOP)
    } else {
        let tip = if status.is_empty() {
            "Run".to_owned()
        } else {
            format!("{status}\n\nRun")
        };
        ("▶", tip, theme::MACRO_START)
    };
    let button = toolbar_icon_colored(ui, icon, &tip, true, Some(color));
    #[cfg(feature = "native-runtime")]
    if running {
        let (pressed, released, pos, focused) = ui.input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.any_released(),
                i.pointer.interact_pos(),
                i.focused,
            )
        });
        if pressed || released {
            let layer = pos.and_then(|p| ui.ctx().layer_id_at(p));
            sqyre_ports::event_log(
                "SQYRE_STOPBTN",
                &[
                    ("phase", if pressed { "press" } else { "release" }),
                    ("pos", &format!("{pos:?}").replace(' ', "")),
                    ("rect", &format!("{:?}", button.rect).replace(' ', "")),
                    ("layer", &format!("{layer:?}").replace(' ', "")),
                    (
                        "btn_layer",
                        &format!("{:?}", ui.layer_id()).replace(' ', ""),
                    ),
                    ("hovered", if button.hovered() { "yes" } else { "no" }),
                    ("clicked", if button.clicked() { "yes" } else { "no" }),
                    ("focused", if focused { "yes" } else { "no" }),
                ],
            );
        }
    }
    if let Some(slot) = glow {
        paint_run_glow(ui, slot, button.rect, color, running || button.hovered());
    }
    if button.clicked() {
        if running {
            app.request_stop();
        } else {
            app.start_macro(ui.ctx());
        }
    }
    crate::widgets::section_separator(ui);
}

fn show_update_banner(app: &mut SqyreApp, ui: &mut egui::Ui) {
    use crate::update::UpdateState;

    if !app.update.show_banner() {
        if let UpdateState::Ready { version } = &app.update.state {
            let version = version.clone();
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::ok_fg(),
                    format!("v{version} installed — restart to finish"),
                );
                if ui.small_button("Restart").clicked() {
                    crate::update::restart_app(&mut app.lifecycle.instance_lock);
                }
            });
        }
        return;
    }
    let version = app.update.available_version().unwrap_or("?").to_string();
    ui.horizontal(|ui| {
        ui.colored_label(theme::ok_fg(), format!("Update available: v{version}"));
        if ui.small_button("Download & install").clicked() {
            app.update.start_download();
        }
        if ui.small_button("Dismiss").clicked() {
            app.update.dismiss_banner();
        }
    });
}

/// Keep the selected-macro index valid before painting the action toolbar / tree.
/// Returns `false` if macros became empty (caller should stop drawing the editor).
pub fn show_meta_and_hotkey(app: &mut SqyreApp, _ui: &mut egui::Ui) -> bool {
    app.workspace.selected_macro = app.workspace.selected_macro_index().unwrap_or(0);
    !app.workspace.macros.is_empty()
}

/// Returns `true` when the hotkey floater should close (record modal opened).
fn paint_hotkey_controls(app: &mut SqyreApp, ui: &mut egui::Ui, idx: usize, running: bool) -> bool {
    let mut dismiss_floater = false;
    if crate::widgets::record_icon_button(ui, "Record a global hotkey chord", !running).clicked() {
        app.hotkey_record.open(&app.run_session.macro_hotkeys);
        // Record opens a separate modal — dismiss the floater so it does not
        // linger under the recorder (nested-popups: parent closes when leaving).
        dismiss_floater = true;
    }
    if toolbar_icon_colored(
        ui,
        egui_phosphor::regular::ERASER,
        crate::action_tooltip::help::META_HOTKEY_CLEAR,
        !running && !app.workspace.macros[idx].hotkey.is_empty(),
        Some(theme::MACRO_STOP),
    )
    .clicked()
    {
        app.apply_hotkey_to_selected(Vec::new(), None);
    }

    let mut on_press =
        HotkeyTrigger::parse(&app.workspace.macros[idx].hotkey_trigger) == HotkeyTrigger::Press;
    let tip = if on_press {
        crate::action_tooltip::help::META_HOTKEY_PRESS
    } else {
        crate::action_tooltip::help::META_HOTKEY_RELEASE
    };
    let toggled = ui
        .add_enabled(
            !running,
            crate::widgets::IconToggle::new(
                &mut on_press,
                tip,
                egui_phosphor::regular::HAND_TAP,
                egui_phosphor::fill::HAND_TAP,
            ),
        )
        .changed();
    if toggled {
        let trigger = if on_press {
            HotkeyTrigger::Press
        } else {
            HotkeyTrigger::Release
        };
        let chord = app.workspace.macros[idx].hotkey.clone();
        app.apply_hotkey_to_selected(chord, Some(trigger));
    }
    dismiss_floater
}

/// Key icon that pops up the chord label and hotkey edit controls.
fn paint_hotkey_menu(app: &mut SqyreApp, ui: &mut egui::Ui, idx: usize, running: bool) {
    let resp = app.workspace.macro_meta.paint_hotkey_toggle(ui);
    let hk_label = {
        let m = &app.workspace.macros[idx];
        if m.hotkey.is_empty() {
            sqyre_domain::EMPTY_NOT_SET.to_string()
        } else {
            format_hotkey(&m.hotkey)
        }
    };
    // Local open flag so the popup borrow does not overlap `&mut app` inside.
    let mut open = app.workspace.macro_meta.hotkey_open;
    let mut dismiss = false;
    egui::Popup::from_response(&resp)
        .id(egui::Id::new("macro_hotkey_popup"))
        .kind(egui::PopupKind::Popup)
        .align(egui::RectAlign::TOP_END)
        .align_alternatives(&[
            egui::RectAlign::TOP_START,
            egui::RectAlign::TOP,
            egui::RectAlign::LEFT_END,
        ])
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .open_bool(&mut open)
        .show(|ui| {
            ui.horizontal(|ui| {
                ui.weak(hk_label);
                dismiss = paint_hotkey_controls(app, ui, idx, running);
            });
        });
    if dismiss {
        open = false;
    }
    app.workspace.macro_meta.hotkey_open = open;
}

/// Single icon that pops up the AI and YAML Macro Builder entries.
fn paint_builder_menu(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let resp = toolbar_icon(
        ui,
        egui_phosphor::regular::MAGIC_WAND,
        "Macro builders",
        true,
    );
    egui::Popup::menu(&resp).show(|ui| {
        for entry in crate::command_palette::builder_menu_entries() {
            if crate::widgets::menu_item(ui, &entry.label, true) {
                app.run_command(ui.ctx(), entry.kind);
            }
        }
    });
}

/// Floating delay / hotkey / builder icons pinned to the central panel's
/// bottom-right corner. Each opens a popup from its icon.
pub fn footer_floats(app: &mut SqyreApp, ui: &mut egui::Ui) {
    if app.workspace.macros.is_empty() {
        return;
    }
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    let idx = app.workspace.selected_macro_index().unwrap_or(0);
    crate::widgets::float_bottom_right(ui, ui.clip_rect(), |ui| {
        // Right-to-left: builder, hotkey, delay (each pops its own panel).
        paint_builder_menu(app, ui);
        paint_hotkey_menu(app, ui, idx, running);
        let delay_out = app.workspace.macro_meta.paint_delay_control(
            ui,
            &mut app.workspace.macros[idx],
            !running,
        );
        if delay_out.persist {
            app.persist_macro_at(idx);
        }
        // Native: run status lives on the play/stop tip. Wasm has no run button,
        // so keep the hoverable INFO glyph here for import/export messages.
    });
}

/// Action chrome (run/stop, add/vars/clipboard/history/expand-or-collapse).
/// `any_collapsed` comes from [`crate::ui_macro_tree::any_branch_collapsed`].
/// Returns expand/collapse force.
pub fn action_toolbar(
    app: &mut SqyreApp,
    ui: &mut egui::Ui,
    any_collapsed: Option<bool>,
) -> Option<bool> {
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    let mut force_openness: Option<bool> = None;
    ui.horizontal_wrapped(|ui| {
        paint_run_stop(app, ui, running);
        let can_copy = app.can_copy_selection();
        let can_paste = app.can_paste_clipboard();
        let can_undo = app.can_undo();
        let can_redo = app.can_redo();
        use crate::command_palette::CommandKind;
        if toolbar_icon_colored(
            ui,
            "+",
            "Add Action (Ctrl+A)",
            !running,
            Some(theme::MACRO_START),
        )
        .clicked()
        {
            app.run_command(ui.ctx(), CommandKind::OpenAddActionPicker);
        }
        if crate::widgets::record_icon_button(ui, "Record actions (Esc to finish)", !running)
            .clicked()
            && app.macro_record.open(
                &app.run_session.macro_hotkeys,
                &app.hotkey.macro_record_bridge,
                &mut app.workspace.catalog,
            )
        {
            if let Err(e) = app.workspace.persist_database() {
                app.report_persist_failure("Save after record prep", &e);
            }
        }
        // Light-theme variables pastel reads better as a glyph on dark chrome.
        let vars_color = theme::rgba(action_pastel_color("setvariable", false));
        if toolbar_icon_colored(ui, "x", "Variables", true, Some(vars_color)).clicked() {
            app.run_command(ui.ctx(), CommandKind::OpenVariables);
        }
        crate::widgets::section_separator(ui);
        if toolbar_icon(ui, "📄", "Copy (Ctrl+C)", can_copy && !running).clicked() {
            app.run_command(ui.ctx(), CommandKind::CopySelection);
        }
        if toolbar_icon(ui, "✂", "Cut (Ctrl+X)", can_copy && !running).clicked() {
            app.run_command(ui.ctx(), CommandKind::CutSelection);
        }
        if toolbar_icon(ui, "📋", "Paste (Ctrl+V)", can_paste && !running).clicked() {
            app.run_command(ui.ctx(), CommandKind::PasteClipboard);
        }
        if toolbar_icon(ui, "↺", "Undo (Ctrl+Z)", can_undo && !running).clicked() {
            app.run_command(ui.ctx(), CommandKind::UndoTree);
        }
        if toolbar_icon(ui, "↻", "Redo (Ctrl+Y)", can_redo && !running).clicked() {
            app.run_command(ui.ctx(), CommandKind::RedoTree);
        }
        let expand = any_collapsed.unwrap_or(false);
        let (glyph, tip) = if expand {
            (egui_phosphor::regular::TREE_VIEW, "Expand all branches")
        } else {
            (
                egui_phosphor::regular::SQUARE_SPLIT_VERTICAL,
                "Collapse all branches",
            )
        };
        if toolbar_icon(ui, glyph, tip, any_collapsed.is_some()).clicked() {
            force_openness = Some(expand);
        }
    });
    force_openness
}

#[cfg(test)]
mod tests {
    /// Brand hit matches a name/tag pair frame (not the smaller bare icon buttons).
    #[test]
    fn brand_button_matches_pair_row_height() {
        let mut app = crate::SqyreApp::for_docs();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let mut expected = 0.0;
        let mut brand_h = 0.0;
        let out = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
            expected = crate::widgets::pair_row_height(ui);
            brand_h = super::paint_brand_button(&mut app, ui).height();
        });
        out.drop_without_applying_deltas();
        assert!(
            (expected - brand_h).abs() < 0.5,
            "brand={brand_h} pair_row_height={expected}"
        );
    }

    /// Data Editor stacks under the brand; the list toggle shares that second band.
    #[test]
    fn header_stacks_chrome_under_brand() {
        let mut app = crate::SqyreApp::for_docs();
        app.workspace.macros[0].name = "Header stack sample".into();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 640.0),
        );
        let mut name_y = 0.0;
        let mut data_editor_y = None;
        let mut list_toggle_y = None;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    super::top_bar(&mut app, ui);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    if label.contains("Header stack") {
                        name_y = text.pos.y;
                    } else if label == "📁" {
                        data_editor_y = Some(text.pos.y);
                    } else if label == "☰" || label == "▷" {
                        list_toggle_y = Some(text.pos.y);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        let data_editor_y = data_editor_y.expect("Data Editor icon under the brand");
        let list_toggle_y = list_toggle_y.expect("macro list toggle");
        assert!(
            data_editor_y > name_y + 8.0,
            "Data Editor ({data_editor_y}) should sit under the name band ({name_y})"
        );
        assert!(
            (list_toggle_y - data_editor_y).abs() < 24.0,
            "list toggle ({list_toggle_y}) should share the Data Editor band ({data_editor_y})"
        );
    }

    /// The tag field sits in the header gap. On a narrow window that gap cannot
    /// hold both entries, and the name used to collapse to a sliver.
    #[test]
    fn narrow_header_shows_the_macro_name() {
        let mut app = crate::SqyreApp::for_docs();
        app.workspace.macros[0].name =
            "Inventory restock and backup routine for the evening".into();
        let ctx = eframe::egui::Context::default();
        // Chrome icons moved off this row, so the name/tag gap is wider than
        // before — keep the window tight enough that the tag field still wraps.
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(320.0, 640.0),
        );
        let mut visible = 0.0;
        let mut name_y = 0.0;
        let mut tag_y = None;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    super::top_bar(&mut app, ui);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    if label.contains("Inventory") {
                        let galley =
                            eframe::egui::Rect::from_min_size(text.pos, text.galley.size());
                        visible = galley.intersect(clipped.clip_rect).width();
                        name_y = text.pos.y;
                    } else if label.contains("Add tag") {
                        tag_y = Some(text.pos.y);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(
            visible > 80.0,
            "macro name text is clipped to {visible}px in the header"
        );
        let tag_y = tag_y.expect("tag field");
        assert!(
            tag_y > name_y + 8.0,
            "tag field did not wrap under the name (name_y {name_y}, tag_y {tag_y})"
        );
    }

    /// Macro validation status sits immediately left of the Name field in the header.
    #[test]
    fn validation_icon_sits_left_of_name() {
        let mut app = crate::SqyreApp::for_docs();
        // Catalog delimiter makes the stored name fail `validate_macro`.
        app.workspace.macros[0].name = "bad~name".into();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 640.0),
        );
        let mut icon_x = None;
        let mut name_x = None;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    super::top_bar(&mut app, ui);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    if label == egui_phosphor::regular::X_CIRCLE {
                        icon_x = Some(text.pos.x);
                    } else if label.contains("bad~name") {
                        name_x = Some(text.pos.x);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        let icon_x = icon_x.expect("validation icon in the header");
        let name_x = name_x.expect("macro name in the header");
        assert!(
            icon_x < name_x,
            "validation icon ({icon_x}) should be left of Name ({name_x})"
        );
    }

    /// Delay popup fields appear when open, hug the delay rows, and do not resize the footer chip.
    #[test]
    fn delay_popup_opens_from_timer_icon() {
        let mut app = crate::SqyreApp::for_docs();
        app.workspace.macro_meta.open_delay_for_docs();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let popup_id = eframe::egui::Id::new("macro_delay_popup");
        let mut chip = eframe::egui::Rect::NOTHING;
        let mut row_span = eframe::egui::Rect::NOTHING;
        // First frame is a sizing pass; assert on the settled popup.
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| super::footer_floats(&mut app, ui),
            );
            chip = eframe::egui::Rect::NOTHING;
            row_span = eframe::egui::Rect::NOTHING;
            let popup_now = ctx.memory(|m| m.area_rect(popup_id));
            let value_rects: Vec<eframe::egui::Rect> = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    eframe::egui::Shape::Text(text) if text.galley.text().contains(" ms") => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .collect();
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Rect(rect) = &clipped.shape {
                    let r = rect.rect;
                    if r.top() > 540.0 && r.height() > 8.0 && r.width() > chip.width() {
                        chip = r;
                    }
                    // Pair frames around the delay values, not the popup chrome.
                    let in_popup = popup_now.is_some_and(|popup| {
                        popup.contains_rect(r.shrink(1.0)) && r.width() + 8.0 < popup.width()
                    });
                    if in_popup && value_rects.iter().any(|value| r.contains_rect(*value)) {
                        row_span = row_span.union(r);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        let popup = ctx
            .memory(|m| m.area_rect(popup_id))
            .expect("delay popup area should be open");
        assert!(
            popup.width() > 40.0 && popup.height() > 40.0,
            "delay popup too small: {popup:?}"
        );
        assert!(
            row_span.width() > 24.0,
            "delay rows not painted inside the popup: {row_span:?}"
        );
        let slack = popup.width() - row_span.width();
        // Chrome only (popup margin and stroke). The old 220px floor left a blank column.
        assert!(
            slack < 36.0,
            "delay popup should hug its rows (slack {slack}): popup {popup:?} rows {row_span:?}"
        );
        // Anchored near the footer icons (egui may flip above/beside to fit).
        assert!(
            popup.right() + 8.0 >= chip.left() && popup.left() <= chip.right() + 8.0,
            "delay popup should stay near the footer icons: popup {popup:?} chip {chip:?}"
        );
        assert!(
            chip.width() > 40.0 && chip.width() < 200.0,
            "delay popup must not inflate the footer chip: {chip:?}"
        );
    }

    /// Hotkey / delay popups must not grow the footer chip — only the icons stay in-chip.
    #[test]
    fn hotkey_popup_keeps_footer_chip_hugged() {
        let mut app = crate::SqyreApp::for_docs();
        app.workspace.macros[0].hotkey = vec!["ctrl".into(), "shift".into(), "f1".into()];
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let measure = |app: &mut crate::SqyreApp| {
            let mut chip = eframe::egui::Rect::NOTHING;
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| super::footer_floats(app, ui),
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Rect(rect) = &clipped.shape {
                    let r = rect.rect;
                    if r.top() > 540.0 && r.height() > 8.0 && r.width() > chip.width() {
                        chip = r;
                    }
                }
            }
            out.drop_without_applying_deltas();
            chip
        };
        app.workspace.macro_meta.hotkey_open = false;
        let closed = measure(&mut app);
        app.workspace.macro_meta.hotkey_open = true;
        let open = measure(&mut app);
        assert!(
            closed.width() > 40.0 && closed.height() > 8.0,
            "closed chip not found: {closed:?}"
        );
        assert!(
            (open.width() - closed.width()).abs() < 2.0
                && (open.height() - closed.height()).abs() < 2.0,
            "hotkey popup must not resize the footer chip: closed {closed:?} open {open:?}"
        );
        // Popup content (chord text) lives outside the chip layer.
        let mut saw_chord = false;
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| super::footer_floats(&mut app, ui),
        );
        for clipped in &out.shapes {
            if let eframe::egui::Shape::Text(text) = &clipped.shape {
                if text.galley.text().contains("Ctrl") || text.galley.text().contains("ctrl") {
                    saw_chord = true;
                }
            }
        }
        out.drop_without_applying_deltas();
        assert!(saw_chord, "open hotkey popup should show the chord");
    }

    /// Run status used to live on a floating INFO icon; hover the play button instead.
    #[test]
    fn run_button_tooltip_shows_status() {
        let mut app = crate::SqyreApp::for_docs();
        *app.run_session.state.status.lock() = "Running Demo…".into();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let mut play_center = None;
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let _ = super::action_toolbar(&mut app, ui, None);
            },
        );
        for clipped in &out.shapes {
            if let eframe::egui::Shape::Text(text) = &clipped.shape {
                if text.galley.text() == "▶" {
                    play_center = Some(
                        eframe::egui::Rect::from_min_size(text.pos, text.galley.size()).center(),
                    );
                }
            }
        }
        out.drop_without_applying_deltas();
        let play = play_center.expect("play glyph in the action toolbar");
        let mut saw_status = false;
        for frame in 0..10 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.25),
                    predicted_dt: 0.25,
                    events: if frame == 0 {
                        vec![eframe::egui::Event::PointerMoved(play)]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                },
                |ui| {
                    let _ = super::action_toolbar(&mut app, ui, None);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    if text.galley.text().contains("Running Demo") {
                        saw_status = true;
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(
            saw_status,
            "play/stop hover tip should include the run status"
        );
    }

    /// Native: status must not reappear as an INFO glyph in the footer float.
    #[test]
    fn footer_floats_omit_status_info_icon() {
        let mut app = crate::SqyreApp::for_docs();
        *app.run_session.state.status.lock() = "Running Demo…".into();
        let ctx = eframe::egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        crate::theme::apply(&ctx);
        crate::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| super::footer_floats(&mut app, ui),
        );
        let info = egui_phosphor::regular::INFO;
        let saw_info = out.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                eframe::egui::Shape::Text(text) if text.galley.text() == info
            )
        });
        out.drop_without_applying_deltas();
        assert!(
            !saw_info,
            "footer must not paint the status INFO icon on native"
        );
    }
}
