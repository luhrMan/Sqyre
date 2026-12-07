//! Window top bar (brand, macro identity, update banner), macro-page footer
//! floats (hotkey, delay), the builder buttons, and the action toolbar.
//! Each painter reads a small context and reports what was asked for; the
//! host applies it.

use crate::command_palette::{builder_menu_entries, CommandKind};
use crate::help::chrome as ht;
use crate::icons::cache::IconCache;
use crate::macro_page::meta::{collect_macro_tag_completions, MacroMetaUi};
use crate::theme;
use crate::widgets::ButtonTone;
use sqyre_domain::Macro;
use sqyre_hotkeys::{format_hotkey, HotkeyTrigger};
use sqyre_persist::CatalogView;

/// Compact toolbar control: icon glyph + hover label.
pub(crate) fn toolbar_icon(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    enabled: bool,
) -> egui::Response {
    toolbar_icon_colored(ui, glyph, tip, enabled, ButtonTone::Default)
}

fn toolbar_icon_colored(
    ui: &mut egui::Ui,
    glyph: &str,
    tip: &str,
    enabled: bool,
    tone: ButtonTone,
) -> egui::Response {
    ui.add_enabled(enabled, crate::widgets::Button::icon(glyph, tip).tone(tone))
}

/// Brand / command palette hit target at the top-left of the window. Hit size
/// matches [`crate::layout::pair_row_height`]. While `busy` (a macro runs or
/// capture is waking) the shield keeps its outline and the S becomes the
/// trace spinner. Returns the hit rect and whether it was clicked.
pub fn paint_brand_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    running: bool,
    waking: bool,
) -> (egui::Rect, bool) {
    let busy = running || waking;
    let brand_tip = if waking {
        ht::CAPTURE_WAKE
    } else {
        ht::TB_PALETTE
    };
    let side = crate::layout::pair_row_height(ui);
    let (hit_rect, icon_resp) =
        ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    let icon_resp = icon_resp
        .on_hover_text(brand_tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::widgets::paint_icon_button_chrome(ui, hit_rect, &icon_resp);
    crate::widgets::paint_keyboard_focus_ring(ui, hit_rect, &icon_resp);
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
    let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if busy {
        // The S inside the shield becomes the trace spinner — drawn into a
        // hollow cut by `sqyre_shell` at the S's viewBox region
        // (`40.5 20.25 46.75 84` of the 128×128 shield).
        let shell = icons.sqyre_shell(ui.ctx());
        ui.painter()
            .image(shell.id(), hit_rect, full, egui::Color32::WHITE);
        let s_rect = egui::Rect::from_min_max(
            hit_rect.min
                + egui::vec2(
                    hit_rect.width() * (40.5 / 128.0),
                    hit_rect.height() * (20.25 / 128.0),
                ),
            hit_rect.min
                + egui::vec2(
                    hit_rect.width() * (87.25 / 128.0),
                    hit_rect.height() * (104.25 / 128.0),
                ),
        );
        crate::widgets::paint_trace_spinner(ui, s_rect, theme::tokens().accent);
        // Pace like the run-glow pulse — a bare request_repaint can be
        // dropped on an idle window, freezing the icon.
        ui.ctx().request_repaint_after(crate::widgets::SPINNER_TICK);
    } else {
        let tex = icons.sqyre_fallback(ui.ctx());
        ui.painter()
            .image(tex.id(), hit_rect, full, egui::Color32::WHITE);
    }
    (hit_rect, icon_resp.clicked())
}

/// What the macro identity row reads.
pub struct IdentityCtx<'a> {
    pub macros: &'a mut [Macro],
    pub idx: usize,
    pub meta: &'a mut MacroMetaUi,
    pub catalog: CatalogView<'a>,
    pub icons: &'a mut IconCache,
    /// Name / tags editable (not while a macro runs).
    pub enabled: bool,
}

/// What the identity row changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct IdentityOut {
    /// The macro's tags changed — persist it.
    pub persist: bool,
    /// The name was committed — rename the selected macro.
    pub rename_to: Option<String>,
}

/// Macro-page row-1 middle: validation icon, name entry, tag field.
pub fn paint_macro_identity(ui: &mut egui::Ui, cx: IdentityCtx<'_>) -> IdentityOut {
    let mid_w = ui.available_width();
    if mid_w <= 1.0 {
        return IdentityOut::default();
    }
    ui.scope(|ui| {
        ui.set_width(mid_w);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
            paint_name_and_tags(ui, cx)
        })
        .inner
    })
    .inner
}

fn paint_name_and_tags(ui: &mut egui::Ui, cx: IdentityCtx<'_>) -> IdentityOut {
    let IdentityCtx {
        macros,
        idx,
        meta,
        catalog,
        icons,
        enabled,
    } = cx;
    let validation_err = sqyre_validate::validate_macro(&macros[idx])
        .err()
        .map(|e| format!("Validation: {e}"));
    // Left of the Name widget (same mid strip as name/tags).
    if let Some(err) = &validation_err {
        crate::widgets::status_icon(ui, crate::widgets::Severity::Error, err);
    }
    meta.sync_selection(idx, &macros[idx]);
    let other_names: Vec<String> = macros.iter().map(|m| m.name.clone()).collect();
    let all_tags =
        collect_macro_tag_completions(macros, catalog.program_names().map(|n| n.as_str()));
    let program_icons = icons.program_name_icons(ui.ctx(), catalog);
    let laid = meta.paint_name_and_tags(
        ui,
        &mut macros[idx],
        &other_names,
        &all_tags,
        enabled,
        Some(&program_icons),
    );
    IdentityOut {
        persist: laid.mutations.persist,
        rename_to: laid.mutations.rename_to,
    }
}

/// What the update banner shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateBanner {
    Hidden,
    /// Installed; a restart finishes it.
    Installed {
        version: String,
    },
    Available {
        version: String,
    },
}

/// Update banner buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateIntent {
    Restart,
    Download,
    Dismiss,
}

/// Permanent top-right chrome: window controls (undecorated) + update banner.
pub fn paint_window_chrome(
    ui: &mut egui::Ui,
    undecorated: bool,
    banner: &UpdateBanner,
) -> Option<UpdateIntent> {
    if undecorated {
        crate::layout::window_frame::window_control_buttons(ui);
    }
    let mut intent = None;
    match banner {
        UpdateBanner::Hidden => {}
        UpdateBanner::Installed { version } => {
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::tokens().success,
                    format!("v{version} installed — restart to finish"),
                );
                if ui.add(crate::widgets::Button::text("Restart")).clicked() {
                    intent = Some(UpdateIntent::Restart);
                }
            });
        }
        UpdateBanner::Available { version } => {
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::tokens().success,
                    format!("Update available: v{version}"),
                );
                if ui
                    .add(crate::widgets::Button::text("Download & install"))
                    .clicked()
                {
                    intent = Some(UpdateIntent::Download);
                }
                if ui.add(crate::widgets::Button::text("Dismiss")).clicked() {
                    intent = Some(UpdateIntent::Dismiss);
                }
            });
        }
    }
    intent
}

/// Builder buttons in the macro page's left panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuilderIntent {
    Command(CommandKind),
    /// Close any builder so the macro tree shows in the middle.
    ShowTree,
}

/// AI + YAML Macro Builder triggers as separate buttons, plus one returning
/// the macro tree to the middle pane (enabled while a builder shows).
pub fn paint_builder_buttons(ui: &mut egui::Ui, tree_shown: bool) -> Option<BuilderIntent> {
    let mut intent = None;
    for entry in builder_menu_entries() {
        if ui.add(crate::widgets::Button::text(&entry.label)).clicked() {
            intent = Some(BuilderIntent::Command(entry.kind));
        }
    }
    if toolbar_icon(
        ui,
        egui_phosphor::regular::TREE_STRUCTURE,
        "Macro tree",
        tree_shown,
    )
    .clicked()
    {
        intent = Some(BuilderIntent::ShowTree);
    }
    intent
}

/// What the footer floats changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FooterOut {
    /// Delay changed — persist the macro.
    pub persist: bool,
    /// Open the global hotkey recorder.
    pub record_hotkey: bool,
    /// Apply this chord (and trigger, when changed) to the macro.
    pub set_hotkey: Option<(Vec<String>, Option<HotkeyTrigger>)>,
}

/// Floating hotkey / delay icons pinned to the center's bottom-right corner;
/// each opens a popup from its icon.
pub fn paint_footer_floats(
    ui: &mut egui::Ui,
    macro_: &mut Macro,
    meta: &mut MacroMetaUi,
    running: bool,
) -> FooterOut {
    let mut out = FooterOut::default();
    crate::layout::float_bottom_right(ui, ui.clip_rect(), |ui| {
        // Right-to-left: hotkey, delay (builder triggers live in the left panel).
        paint_hotkey_menu(ui, macro_, meta, running, &mut out);
        if meta.paint_delay_control(ui, macro_, !running).persist {
            out.persist = true;
        }
    });
    out
}

/// Key icon that pops up the chord label and hotkey edit controls.
fn paint_hotkey_menu(
    ui: &mut egui::Ui,
    macro_: &Macro,
    meta: &mut MacroMetaUi,
    running: bool,
    out: &mut FooterOut,
) {
    let resp = meta.paint_hotkey_toggle(ui);
    let hk_label = if macro_.hotkey.is_empty() {
        sqyre_domain::EMPTY_NOT_SET.to_string()
    } else {
        format_hotkey(&macro_.hotkey)
    };
    let mut open = meta.hotkey_open;
    let mut dismiss = false;
    crate::widgets::button_popup(
        &resp,
        egui::Id::new("macro_hotkey_popup"),
        &mut open,
        |ui| {
            ui.horizontal(|ui| {
                ui.weak(hk_label);
                dismiss = paint_hotkey_controls(ui, macro_, running, out);
            });
        },
    );
    if dismiss {
        open = false;
    }
    meta.hotkey_open = open;
}

/// Returns `true` when the hotkey popup should close (record modal opened).
fn paint_hotkey_controls(
    ui: &mut egui::Ui,
    macro_: &Macro,
    running: bool,
    out: &mut FooterOut,
) -> bool {
    let mut dismiss = false;
    if ui
        .add_enabled(
            !running,
            crate::widgets::Button::record("Record a global hotkey chord"),
        )
        .clicked()
    {
        out.record_hotkey = true;
        // Record opens a separate modal — dismiss the popup so it does not
        // linger under the recorder (nested-popups: parent closes when leaving).
        dismiss = true;
    }
    if toolbar_icon_colored(
        ui,
        egui_phosphor::regular::ERASER,
        crate::help::META_HOTKEY_CLEAR,
        !running && !macro_.hotkey.is_empty(),
        ButtonTone::Danger,
    )
    .clicked()
    {
        out.set_hotkey = Some((Vec::new(), None));
    }
    let mut on_press = HotkeyTrigger::parse(&macro_.hotkey_trigger) == HotkeyTrigger::Press;
    let tip = if on_press {
        crate::help::META_HOTKEY_PRESS
    } else {
        crate::help::META_HOTKEY_RELEASE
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
        out.set_hotkey = Some((macro_.hotkey.clone(), Some(trigger)));
    }
    dismiss
}

/// What the action toolbar reads.
pub struct ActionToolbarCtx<'a> {
    pub running: bool,
    /// Run status line for the Run / Stop tip.
    pub status: &'a str,
    /// Glow behind Run while idle (setting).
    pub run_glow: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// `Some(true)` when a branch is collapsed, `None` without branches.
    pub any_collapsed: Option<bool>,
}

/// What the action toolbar asked for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ActionToolbarOut {
    pub command: Option<CommandKind>,
    /// Run (`Some(true)`) or Stop (`Some(false)`).
    pub run: Option<bool>,
    /// Start recording actions.
    pub record: bool,
    /// Expand (`true`) / collapse all branches.
    pub force_openness: Option<bool>,
}

/// Action chrome: run/stop, add, record, variables, clipboard, history,
/// expand/collapse.
pub fn paint_action_toolbar(ui: &mut egui::Ui, cx: ActionToolbarCtx<'_>) -> ActionToolbarOut {
    let mut out = ActionToolbarOut::default();
    let running = cx.running;
    ui.horizontal_wrapped(|ui| {
        out.run = paint_run_stop(ui, running, cx.status, cx.run_glow);
        let mut command = |ui: &mut egui::Ui,
                           glyph: &str,
                           tip: &str,
                           enabled: bool,
                           tone: ButtonTone,
                           kind: CommandKind| {
            if toolbar_icon_colored(ui, glyph, tip, enabled, tone).clicked() {
                out.command = Some(kind);
            }
        };
        command(
            ui,
            "+",
            "Add Action (Ctrl+A)",
            !running,
            ButtonTone::Start,
            CommandKind::OpenAddActionPicker,
        );
        if ui
            .add_enabled(
                !running,
                crate::widgets::Button::record("Record actions (Esc to finish)"),
            )
            .clicked()
        {
            out.record = true;
        }
        // Light-theme variables pastel reads better as a glyph on dark chrome.
        let vars_color =
            crate::theme::action_color(ui.ctx(), sqyre_domain::ActionType::SetVariable, false);
        command(
            ui,
            "x",
            "Variables",
            true,
            ButtonTone::Custom(vars_color),
            CommandKind::OpenVariables,
        );
        crate::layout::section_separator(ui);
        let copy = cx.can_copy && !running;
        command(
            ui,
            "📄",
            "Copy (Ctrl+C)",
            copy,
            ButtonTone::Default,
            CommandKind::CopySelection,
        );
        command(
            ui,
            "✂",
            "Cut (Ctrl+X)",
            copy,
            ButtonTone::Default,
            CommandKind::CutSelection,
        );
        command(
            ui,
            "📋",
            "Paste (Ctrl+V)",
            cx.can_paste && !running,
            ButtonTone::Default,
            CommandKind::PasteClipboard,
        );
        command(
            ui,
            "↺",
            "Undo (Ctrl+Z)",
            cx.can_undo && !running,
            ButtonTone::Default,
            CommandKind::UndoTree,
        );
        command(
            ui,
            "↻",
            "Redo (Ctrl+Y)",
            cx.can_redo && !running,
            ButtonTone::Default,
            CommandKind::RedoTree,
        );
        let expand = cx.any_collapsed.unwrap_or(false);
        let (glyph, tip) = if expand {
            (egui_phosphor::regular::TREE_VIEW, "Expand all branches")
        } else {
            (
                egui_phosphor::regular::SQUARE_SPLIT_VERTICAL,
                "Collapse all branches",
            )
        };
        if toolbar_icon(ui, glyph, tip, cx.any_collapsed.is_some()).clicked() {
            out.force_openness = Some(expand);
        }
    });
    out
}

/// Halo behind the Run / Stop button, painted into a slot reserved before the
/// button. Pulses only when `animate`; otherwise it holds full strength so
/// idle frames need no repaint.
fn paint_run_glow(
    ui: &egui::Ui,
    slot: egui::layers::ShapeIdx,
    rect: egui::Rect,
    color: egui::Color32,
    animate: bool,
) {
    let pulse = crate::widgets::glow_pulse_if(ui, animate);
    let rounding = ui.visuals().widgets.inactive.corner_radius;
    let halo = crate::widgets::glow_halo_shapes(rect, rounding, color, pulse);
    ui.painter().set(slot, egui::Shape::Vec(halo));
}

/// Run button that becomes a red-glowing Stop button while a macro runs,
/// followed by a separator. The run status lives in its hover tip. Returns
/// `Some(true)` for Run, `Some(false)` for Stop.
fn paint_run_stop(ui: &mut egui::Ui, running: bool, status: &str, glow: bool) -> Option<bool> {
    let glow = (running || glow).then(|| ui.painter().add(egui::Shape::Noop));
    let (icon, tip, tone, color) = if running {
        let action = format!(
            "Stop (Esc). {} exits Sqyre (failsafe).",
            sqyre_hotkeys::FAILSAFE_LABEL
        );
        let tip = if status.is_empty() {
            action
        } else {
            format!("{status}\n\n{action}")
        };
        ("⏹", tip, ButtonTone::Danger, theme::tokens().run_stop)
    } else {
        let tip = if status.is_empty() {
            "Run".to_owned()
        } else {
            format!("{status}\n\nRun")
        };
        ("▶", tip, ButtonTone::Start, theme::tokens().run_start)
    };
    let button = toolbar_icon_colored(ui, icon, &tip, true, tone);
    if running {
        log_stop_button_pointer(ui, &button);
    }
    if let Some(slot) = glow {
        paint_run_glow(ui, slot, button.rect, color, running || button.hovered());
    }
    crate::layout::section_separator(ui);
    button.clicked().then_some(!running)
}

/// Stop-button pointer diagnostics (a stop that does not register).
fn log_stop_button_pointer(ui: &egui::Ui, button: &egui::Response) {
    let (pressed, released, pos, focused) = ui.input(|i| {
        (
            i.pointer.any_pressed(),
            i.pointer.any_released(),
            i.pointer.interact_pos(),
            i.focused,
        )
    });
    if !(pressed || released) {
        return;
    }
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
