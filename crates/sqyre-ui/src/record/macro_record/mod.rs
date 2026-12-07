//! Macro recording: capture moves/clicks/keys/waits until Esc, then review/copy.

mod convert;

use convert::{
    actions_to_clipboard, actions_to_yaml_text, events_to_actions, live_record_points,
    nearby_saved_point, replace_temporary_points, reset_temporary_program,
    sync_move_refs_to_points,
};

use crate::action_tooltip::TooltipState;
use crate::help::chrome as ht;
use crate::icons::cache::IconCache;
use crate::model::SummaryPill;
use crate::paint_ctx::{CatalogPaint, PillPaint, RecordBridges, TipUiCtx};
use crate::preview_tooltip::PreviewTooltipCache;
use crate::record::hotkey::HotkeyRecordUi;
use crate::record::key::KeyRecordUi;
use crate::tree::chrome::{RowAction, RowChrome, RowHighlight, RowInteraction};
use crate::vars::VarTheme;
use crate::widgets::status_banner::StatusBanner;
use sqyre_domain::{
    collect_known_variable_names, root_loop, Action, ActionId, Macro, TEMPORARY_PROGRAM,
};
use sqyre_hotkeys::{MacroHotkeyBridge, MacroRecordBridge, ScreenClickBridge};
use sqyre_persist::{CatalogView, ProgramCatalog};
use std::collections::HashMap;
use std::time::Duration;

/// Recording thresholds from Settings → Recording.
#[derive(Debug, Clone, Copy)]
pub struct RecordThresholds {
    /// Minimum gap (ms) before inserting a Wait between recorded actions.
    pub(crate) wait_ms: i64,
    /// Collapse mouse-move samples closer than this (pixels).
    pub(crate) move_min_px: i32,
    /// Collapse Tap when press→release is at most this (ms).
    pub(crate) tap_max_ms: i64,
    /// Max Chebyshev distance (px) to surface a nearby saved-point recommendation.
    pub(crate) snap_point_px: i32,
}

impl RecordThresholds {
    pub fn from_settings(s: &sqyre_persist::UserSettings) -> Self {
        Self {
            wait_ms: s.runtime.record_wait_threshold_ms,
            move_min_px: s.runtime.record_move_min_distance,
            tap_max_ms: s.runtime.record_tap_max_ms,
            snap_point_px: s.runtime.record_snap_point_px,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TempPoint {
    /// Name used when the Move action was created (for rename → ref rewrite).
    pub(crate) original_name: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    /// When true, Copy / Save points will upsert into the catalog and draw on screen.
    pub save: bool,
    /// When set, Move actions link to this existing catalog point (`Program~Name`)
    /// instead of `{TEMPORARY_PROGRAM}~{name}`.
    pub(crate) link_to: Option<String>,
}

/// Horizontal offset aligning the "Nearby" hint under the point fields above it.
/// Result of Copy from the review window.
pub struct MacroRecordCopy {
    pub maps: Vec<serde_yaml::Mapping>,
    pub yaml: String,
}

/// Outcome of one [`MacroRecordUi::show`] frame.
pub struct MacroRecordShowResult {
    pub copy: Option<MacroRecordCopy>,
    /// Catalog was mutated (temporary program wipe / point upsert) — persist `db.yaml`.
    pub catalog_changed: bool,
}

/// Borrowed UI deps for the recorded-actions review popup.
pub struct MacroRecordShow<'a> {
    pub ctx: &'a egui::Context,
    pub macro_hotkeys: &'a MacroHotkeyBridge,
    pub bridge: &'a MacroRecordBridge,
    pub catalog: &'a mut ProgramCatalog,
    pub icons: &'a mut IconCache,
    pub previews: &'a mut PreviewTooltipCache,
    pub key_record: &'a mut KeyRecordUi,
    pub hotkey_record: &'a mut HotkeyRecordUi,
    pub screen_click: &'a ScreenClickBridge,
    pub macros: &'a [(String, Vec<String>)],
    pub thresholds: RecordThresholds,
}

#[derive(Debug, Clone)]
pub struct ReviewState {
    /// Synthetic macro whose root children are the recorded actions.
    draft: Macro,
    points: Vec<TempPoint>,
    status: StatusBanner,
    tooltip: TooltipState,
    pills_cache: HashMap<ActionId, (u64, Vec<SummaryPill>)>,
    paint_revision: u64,
}

#[derive(Debug, Clone, Default)]
pub enum MacroRecordUi {
    #[default]
    Closed,
    /// Capturing input via [`MacroRecordBridge`].
    Recording,
    /// Esc finished capture; user can edit / save points / copy.
    Review(Box<ReviewState>),
}

impl MacroRecordUi {
    /// The review's action tip, while reviewing.
    pub fn tooltip_mut(&mut self) -> Option<&mut TooltipState> {
        match self {
            Self::Review(review) => Some(&mut review.tooltip),
            Self::Closed | Self::Recording => None,
        }
    }

    /// True while the review's edit tip has a picker open.
    pub fn picker_open(&self) -> bool {
        matches!(self, Self::Review(review) if review.tooltip.picker_open())
    }

    pub fn open(
        &mut self,
        macro_hotkeys: &MacroHotkeyBridge,
        bridge: &MacroRecordBridge,
        catalog: &mut ProgramCatalog,
    ) -> bool {
        if !matches!(self, Self::Closed) {
            return false;
        }
        macro_hotkeys.suspend();
        bridge.arm();
        *self = Self::Recording;
        // Each new recording overwrites the scratch `temporary` program.
        reset_temporary_program(catalog).is_ok()
    }

    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Draw recording chrome / review popup.
    ///
    /// On Copy / Save points: replaces [`TEMPORARY_PROGRAM`] points with the checked set.
    pub fn show(&mut self, ui: MacroRecordShow<'_>) -> MacroRecordShowResult {
        let MacroRecordShow {
            ctx,
            macro_hotkeys,
            bridge,
            catalog,
            icons,
            previews,
            key_record,
            hotkey_record,
            screen_click,
            macros,
            thresholds,
        } = ui;
        match self {
            Self::Closed => MacroRecordShowResult {
                copy: None,
                catalog_changed: false,
            },
            Self::Recording => {
                if bridge.take_cancelled() {
                    macro_hotkeys.resume();
                    *self = Self::Closed;
                    return MacroRecordShowResult {
                        copy: None,
                        catalog_changed: false,
                    };
                }
                // Pull keys from the hotkey bridge each frame (same source as Key
                // Record). Avoids missing presses when the HUD briefly steals focus
                // or OS hooks suppress LL keyboard until another window is clicked.
                {
                    let pressed = macro_hotkeys.pressed_keys();
                    let set: std::collections::HashSet<&str> =
                        pressed.iter().map(String::as_str).collect();
                    bridge.sync_pressed_keys(&set);
                }
                if let Some((started, events)) = bridge.take_finished() {
                    macro_hotkeys.resume();
                    let (actions, points) =
                        events_to_actions(&events, started, catalog, &thresholds);
                    *self = Self::Review(Box::new(ReviewState {
                        draft: Macro {
                            name: "Recorded".into(),
                            root: root_loop(actions),
                            ..Macro::new("Recorded", 0, Vec::new())
                        },
                        points,
                        status: StatusBanner::default(),
                        tooltip: TooltipState::default(),
                        pills_cache: HashMap::new(),
                        paint_revision: 0,
                    }));
                    // Bring the main window back before the review popup.

                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    ctx.request_repaint();
                    return MacroRecordShowResult {
                        copy: None,
                        catalog_changed: false,
                    };
                }
                // Point squares are OS windows (see recording overlay). Deferred
                // egui viewports ignore position on Wayland and pile up mid-screen.
                // Status lives on the recording HUD (main window may be hidden).
                ctx.request_repaint_after(Duration::from_millis(16));
                MacroRecordShowResult {
                    copy: None,
                    catalog_changed: false,
                }
            }
            Self::Review(review) => match paint_review(
                review,
                MacroRecordShow {
                    ctx,
                    macro_hotkeys,
                    bridge,
                    catalog,
                    icons,
                    previews,
                    key_record,
                    hotkey_record,
                    screen_click,
                    macros,
                    thresholds,
                },
            ) {
                ReviewFrame::Continue { catalog_changed } => MacroRecordShowResult {
                    copy: None,
                    catalog_changed,
                },
                ReviewFrame::Copied(copy) => MacroRecordShowResult {
                    copy: Some(copy),
                    catalog_changed: true,
                },
                ReviewFrame::Close => {
                    *self = Self::Closed;
                    MacroRecordShowResult {
                        copy: None,
                        catalog_changed: false,
                    }
                }
            },
        }
    }
}

enum ReviewFrame {
    Continue { catalog_changed: bool },
    Copied(MacroRecordCopy),
    Close,
}

fn paint_review(review: &mut ReviewState, ui: MacroRecordShow<'_>) -> ReviewFrame {
    let MacroRecordShow {
        ctx,
        macro_hotkeys,
        bridge: _,
        catalog,
        icons,
        previews,
        key_record,
        hotkey_record,
        screen_click,
        macros,
        thresholds,
    } = ui;
    let ReviewState {
        draft,
        points,
        status,
        tooltip,
        pills_cache,
        paint_revision,
    } = review;

    let mut close = false;
    let mut copy = false;
    let mut save_points = false;
    let mut row_events: Vec<(ActionId, RowInteraction)> = Vec::new();
    let mut delete_id: Option<ActionId> = None;
    let mut is_dark = false;
    // Adopt nearby: (temp index, full CoordinateRef string, display name).
    let mut adopt_nearby: Option<(usize, String, String)> = None;
    let known_vars = collect_known_variable_names(draft);

    let screen = crate::layout::dialog_constrain_rect(ctx);
    let default_w = (screen.width() * 0.75).max(480.0);
    let default_h = (screen.height() * 0.50).max(320.0);
    let default_pos = egui::pos2(
        screen.center().x - default_w * 0.5,
        screen.center().y - default_h * 0.5,
    );

    let mut open = true;
    crate::layout::show_floater(
        ctx,
        crate::layout::FloaterOpts::panel(
            "Recorded actions",
            egui::Id::new("sqyre_macro_record_review"),
            &mut open,
            crate::layout::FLOATER_MIN_PICKER,
            [default_w, default_h],
        )
        .collapsible(false)
        .default_pos(default_pos),
        |ui| {
            is_dark = ui.visuals().dark_mode;
            ui.label(
                "Hover for view tip, middle-click or double-click to edit, right-click for Edit, Disable, or Delete. Copy and paste into a macro.",
            );
            crate::layout::section_separator(ui);

            if !points.is_empty() {
                crate::layout::heading_with_count(ui, "Temporary points", points.len());
                ui.label(format!(
                    "Saved into program “{TEMPORARY_PROGRAM}” at the current resolution (replaced each recording). Enabled points are drawn on screen."
                ));
                let points_h = (ui.available_height() * 0.28).clamp(96.0, 220.0);
                let points_w = crate::layout::visible_width(ui);
                crate::layout::show_dialog_scroll_mod(
                    ui,
                    points_w,
                    points_h,
                    |s| s.id_salt("macro_record_points"),
                    |ui| {
                        ui.set_max_width(points_w);
                        for (i, pt) in points.iter_mut().enumerate() {
                            let nearby = nearby_saved_point(catalog, pt, thresholds.snap_point_px);
                            ui.horizontal(|ui| {
                                let enabled = ui.add(
                                    crate::widgets::Checkbox::new(&mut pt.save, "")
                                        .tip(ht::REC_SAVE_CATALOG),
                                );
                                if enabled.changed() && pt.save {
                                    pt.link_to = None;
                                }
                                let name_w = crate::widgets::name_edit_width(ui, &pt.name, "");
                                let name = ui.add(
                                    crate::widgets::TextEdit::singleline(&mut pt.name)
                                        .width(crate::widgets::TextWidth::Fixed(name_w)),
                                );
                                // Editing the name after linking drops the link so refs
                                // follow temporary~name again.
                                if name.changed() {
                                    pt.link_to = None;
                                }
                                ui.label("X");
                                ui.add(
                                    crate::widgets::num_entry(&mut pt.x)
                                        .speed(1)
                                        .suffix(" px")
                                        .tip(ht::REC_SCREEN_X),
                                );
                                ui.label("Y");
                                ui.add(
                                    crate::widgets::num_entry(&mut pt.y)
                                        .speed(1)
                                        .suffix(" px")
                                        .tip(ht::REC_SCREEN_Y),
                                );
                            });
                            if let Some(near) = nearby {
                                ui.horizontal(|ui| {
                                    ui.weak(format!("Nearby: {} ({} px)", near.display, near.dist));
                                    let linked =
                                        pt.link_to.as_deref() == Some(near.coord_ref.as_str());
                                    if linked {
                                        ui.weak("linked");
                                    } else if ui
                                        .add(crate::widgets::Button::text("Use").tip(&format!(
                                            "Link Move to {} and skip saving a new point",
                                            near.display
                                        )))
                                        .clicked()
                                    {
                                        adopt_nearby =
                                            Some((i, near.coord_ref.clone(), near.name.clone()));
                                    }
                                });
                            }
                        }
                    },
                );
                if ui
                    .add(crate::widgets::Button::icon(
                        egui_phosphor::regular::FLOPPY_DISK,
                        "Save selected points",
                    ))
                    .clicked()
                {
                    save_points = true;
                }
                crate::layout::section_separator(ui);
            }

            let action_count = draft.root.children().len();
            crate::layout::heading_with_count(ui, "Actions", action_count);
            // Leave room for Copy (+ status) so the list grows with the window.
            let footer_reserve = if status.is_set() { 60.0 } else { 40.0 };
            let actions_h = (ui.available_height() - footer_reserve)
                .max(crate::layout::metrics::MIN_EDITOR_BODY_H);
            let actions_w = crate::layout::visible_width(ui);
            crate::layout::show_dialog_scroll_mod(
                ui,
                actions_w,
                actions_h,
                |s| s.id_salt("macro_record_actions"),
                |ui| {
                    ui.set_max_width(actions_w);
                    let actions: Vec<Action> = draft.root.children().to_vec();
                    for action in &actions {
                        let interaction = crate::tree::chrome::paint_action_row(
                            ui,
                            action,
                            &mut PillPaint {
                                catalog: CatalogView::new(catalog),
                                icons,
                                theme: VarTheme {
                                    known_vars: &known_vars,
                                    is_dark,
                                },
                            },
                            pills_cache,
                            *paint_revision,
                            RowChrome {
                                highlight: RowHighlight::None,
                                validation_error: None,
                                show_logs: false,
                                ancestor_disabled: false,
                            },
                        );
                        if interaction.action == RowAction::Delete {
                            delete_id = Some(action.id);
                        }
                        row_events.push((action.id, interaction));
                    }
                },
            );

            crate::layout::section_separator(ui);
            ui.horizontal(|ui| {
                if ui.add(crate::widgets::Button::text("Copy")).clicked() {
                    copy = true;
                }
            });
            status.paint(ui);
            // Title-bar ✕ + Esc close — no painted Close twin.
            if !close
                && !crate::layout::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
                && crate::widgets::consume_escape(ui)
            {
                close = true;
            }
        },
    );
    if !open {
        close = true;
    }

    if let Some((i, coord_ref, name)) = adopt_nearby {
        if let Some(pt) = points.get_mut(i) {
            pt.link_to = Some(coord_ref);
            pt.name = name;
            pt.save = false;
        }
        if let Some(kids) = draft.root.children_mut() {
            sync_move_refs_to_points(kids, points);
        }
        *paint_revision = paint_revision.wrapping_add(1);
    }

    if let Some(aid) = delete_id {
        let _ = draft.root.remove_by_id(aid);
        if tooltip.action_id() == Some(aid) {
            tooltip.cancel();
        }
        *paint_revision = paint_revision.wrapping_add(1);
    }

    let pointer = ctx.pointer_interact_pos();
    let mut any_view_hover = false;
    for (aid, interaction) in &row_events {
        if interaction.hovered || interaction.pointer_in_row {
            any_view_hover = true;
        }
        if let Some(action) = draft.root.find_by_id(*aid) {
            let action = action.clone();
            crate::action_tooltip::ingest_row(tooltip, &action, *interaction, pointer);
        }
    }
    crate::action_tooltip::end_hover_pass(tooltip, any_view_hover);

    let was_editing = tooltip.is_editing();
    {
        let mut tip_ui = TipUiCtx {
            paint: CatalogPaint {
                catalog: CatalogView::new(catalog),
                icons,
                previews,
            },
            theme: VarTheme {
                known_vars: &known_vars,
                is_dark,
            },
            bridges: RecordBridges {
                key_record,
                hotkey_record,
                macro_hotkeys,
                screen_click,
            },
        };
        let _ = crate::action_tooltip::show(tooltip, ctx, draft, macros, &mut tip_ui, |_| {});
    }
    if was_editing && !tooltip.is_editing() {
        *paint_revision = paint_revision.wrapping_add(1);
    }

    let mut catalog_changed = false;

    if save_points {
        if let Some(kids) = draft.root.children_mut() {
            sync_move_refs_to_points(kids, points);
        }
        match replace_temporary_points(catalog, points) {
            Ok(n) => {
                status.set_ok(format!("Saved {n} point(s) into “{TEMPORARY_PROGRAM}”"));
                catalog_changed = true;
            }
            Err(e) => status.set_err(format!(
                "Save points failed: {}",
                crate::widgets::status_banner::user_error_detail(&e)
            )),
        }
    }

    if copy {
        if let Some(kids) = draft.root.children_mut() {
            sync_move_refs_to_points(kids, points);
        }
        if let Err(e) = replace_temporary_points(catalog, points) {
            status.set_err(format!(
                "Copy failed (points): {}",
                crate::widgets::status_banner::user_error_detail(&e)
            ));
            return ReviewFrame::Continue { catalog_changed };
        }
        catalog_changed = true;
        let actions = draft.root.children();
        let maps = match actions_to_clipboard(actions) {
            Ok(m) => m,
            Err(e) => {
                status.set_err(format!(
                    "Copy failed: {}",
                    crate::widgets::status_banner::user_error_detail(&e)
                ));
                return ReviewFrame::Continue { catalog_changed };
            }
        };
        let yaml = actions_to_yaml_text(actions).unwrap_or_default();
        status.set_ok(format!(
            "Copied {} action(s) — paste into the macro tree",
            maps.len()
        ));
        return ReviewFrame::Copied(MacroRecordCopy { maps, yaml });
    }

    if close {
        ReviewFrame::Close
    } else {
        ReviewFrame::Continue { catalog_changed }
    }
}

/// Desktop pixels to mark while recording or reviewing.
///
/// Drawn by the recording overlay as override-redirect / topmost windows.
/// egui deferred viewports cannot be positioned on Wayland, so they stacked
/// in a cascade down the middle of the screen.
pub fn desktop_marker_points(
    ui: &MacroRecordUi,
    bridge: &MacroRecordBridge,
    thresholds: &RecordThresholds,
) -> Vec<(i32, i32)> {
    match ui {
        MacroRecordUi::Closed => Vec::new(),
        MacroRecordUi::Recording => live_record_points(&bridge.peek_events(), thresholds)
            .into_iter()
            .map(|p| (p.x, p.y))
            .collect(),
        MacroRecordUi::Review(review) => review
            .points
            .iter()
            .filter(|p| p.save || p.link_to.is_some())
            .map(|p| (p.x, p.y))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::convert::*;
    use super::*;
    use sqyre_domain::{ActionKind, PressState};
    use sqyre_hotkeys::{MacroRecordEvent, RecordMouseButton};
    use std::time::Instant;

    #[test]
    fn compress_keeps_last_move_before_click() {
        let t0 = Instant::now();
        let events = vec![
            MacroRecordEvent::MouseMove { x: 1, y: 1, at: t0 },
            MacroRecordEvent::MouseMove {
                x: 2,
                y: 2,
                at: t0 + Duration::from_millis(5),
            },
            MacroRecordEvent::Button {
                button: RecordMouseButton::Left,
                pressed: true,
                x: 2,
                y: 2,
                at: t0 + Duration::from_millis(10),
            },
            MacroRecordEvent::Button {
                button: RecordMouseButton::Left,
                pressed: false,
                x: 2,
                y: 2,
                at: t0 + Duration::from_millis(20),
            },
        ];
        let compressed = compress_events(&events);
        assert_eq!(compressed.len(), 3);
        let cat = ProgramCatalog::default();
        let t = RecordThresholds::from_settings(&sqyre_persist::UserSettings::default());
        let (actions, points) = events_to_actions(&compressed, t0, &cat, &t);
        assert_eq!(points.len(), 1);
        assert!(matches!(actions[0].kind, ActionKind::Move { .. }));
        assert!(matches!(
            actions.last().map(|a| &a.kind),
            Some(ActionKind::Click {
                state: PressState::Tap,
                ..
            })
        ));
    }

    #[test]
    fn live_record_points_match_final_moves() {
        let t0 = Instant::now();
        let events = vec![
            MacroRecordEvent::MouseMove {
                x: 100,
                y: 100,
                at: t0,
            },
            MacroRecordEvent::MouseMove {
                x: 102,
                y: 100,
                at: t0 + Duration::from_millis(5),
            },
            MacroRecordEvent::MouseMove {
                x: 200,
                y: 200,
                at: t0 + Duration::from_millis(10),
            },
            MacroRecordEvent::Button {
                button: RecordMouseButton::Left,
                pressed: true,
                x: 200,
                y: 200,
                at: t0 + Duration::from_millis(15),
            },
            MacroRecordEvent::Button {
                button: RecordMouseButton::Left,
                pressed: false,
                x: 200,
                y: 200,
                at: t0 + Duration::from_millis(20),
            },
        ];
        let t = RecordThresholds::from_settings(&sqyre_persist::UserSettings::default());
        let live = live_record_points(&events, &t);
        let cat = ProgramCatalog::default();
        let (_, points) = events_to_actions(&events, t0, &cat, &t);
        assert_eq!(live.len(), points.len());
        for (a, b) in live.iter().zip(points.iter()) {
            assert_eq!((a.x, a.y), (b.x, b.y));
        }
    }

    #[test]
    fn held_key_records_one_down_and_up() {
        let t0 = Instant::now();
        let events = vec![
            MacroRecordEvent::Key {
                name: "a".into(),
                pressed: true,
                at: t0,
            },
            MacroRecordEvent::Key {
                name: "a".into(),
                pressed: true,
                at: t0 + Duration::from_millis(50),
            },
            MacroRecordEvent::Key {
                name: "a".into(),
                pressed: true,
                at: t0 + Duration::from_millis(100),
            },
            MacroRecordEvent::Key {
                name: "a".into(),
                pressed: false,
                at: t0 + Duration::from_millis(400),
            },
        ];
        let cat = ProgramCatalog::default();
        let t = RecordThresholds::from_settings(&sqyre_persist::UserSettings::default());
        let (actions, _) = events_to_actions(&events, t0, &cat, &t);
        let key_states: Vec<_> = actions
            .iter()
            .filter_map(|a| match &a.kind {
                ActionKind::Key { state, .. } => Some(*state),
                _ => None,
            })
            .collect();
        assert_eq!(key_states, vec![PressState::Down, PressState::Up]);
    }

    #[test]
    fn desktop_markers_follow_recorded_desktop_points() {
        let bridge = MacroRecordBridge::new();
        let t = RecordThresholds::from_settings(&sqyre_persist::UserSettings::default());
        assert!(desktop_marker_points(&MacroRecordUi::Closed, &bridge, &t).is_empty());

        bridge.arm();
        // Same-timestamp samples collapse to the latest desktop point.
        bridge.record_desktop_pos(10, 20);
        bridge.record_desktop_pos(400, 500);
        assert_eq!(
            desktop_marker_points(&MacroRecordUi::Recording, &bridge, &t),
            vec![(400, 500)]
        );

        let review = MacroRecordUi::Review(Box::new(ReviewState {
            draft: Macro::new("Recorded", 0, Vec::new()),
            points: vec![
                TempPoint {
                    original_name: "a".into(),
                    name: "a".into(),
                    x: 1,
                    y: 2,
                    save: false,
                    link_to: None,
                },
                TempPoint {
                    original_name: "b".into(),
                    name: "b".into(),
                    x: 9,
                    y: 8,
                    save: true,
                    link_to: None,
                },
                TempPoint {
                    original_name: "c".into(),
                    name: "c".into(),
                    x: 3,
                    y: 4,
                    save: false,
                    link_to: Some("Demo~Center".into()),
                },
            ],
            status: StatusBanner::default(),
            tooltip: TooltipState::default(),
            pills_cache: HashMap::new(),
            paint_revision: 0,
        }));
        assert_eq!(
            desktop_marker_points(&review, &bridge, &t),
            vec![(9, 8), (3, 4)]
        );
    }

    fn pump(
        ui: &mut MacroRecordUi,
        hotkeys: &MacroHotkeyBridge,
        bridge: &MacroRecordBridge,
        catalog: &mut ProgramCatalog,
    ) {
        let ctx = egui::Context::default();
        let paint = ctx.clone();
        let mut icons = IconCache::new();
        let mut previews = PreviewTooltipCache::without_capture();
        let mut key_record = KeyRecordUi::default();
        let mut hotkey_record = HotkeyRecordUi::default();
        let screen_click = ScreenClickBridge::new();
        let macros = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        ctx.run_ui(input, |_| {
            let _ =
                ui.show(MacroRecordShow {
                    ctx: &paint,
                    macro_hotkeys: hotkeys,
                    bridge,
                    catalog,
                    icons: &mut icons,
                    previews: &mut previews,
                    key_record: &mut key_record,
                    hotkey_record: &mut hotkey_record,
                    screen_click: &screen_click,
                    macros: &macros,
                    thresholds: RecordThresholds::from_settings(
                        &sqyre_persist::UserSettings::default(),
                    ),
                });
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn macro_record_esc_finishes_resumes_and_omits_esc() {
        let hotkeys = MacroHotkeyBridge::new();
        let bridge = MacroRecordBridge::new();
        let mut catalog = ProgramCatalog::default();
        let mut ui = MacroRecordUi::default();
        assert!(ui.open(&hotkeys, &bridge, &mut catalog));
        assert!(hotkeys.is_suspended());
        pump(&mut ui, &hotkeys, &bridge, &mut catalog);
        assert!(hotkeys.is_suspended());
        assert!(matches!(ui, MacroRecordUi::Recording));
        assert!(!bridge.on_key("a", true));
        assert!(!bridge.on_key("a", false));
        assert!(bridge.on_key("esc", true));
        pump(&mut ui, &hotkeys, &bridge, &mut catalog);
        assert!(!hotkeys.is_suspended());
        let MacroRecordUi::Review(review) = &ui else {
            panic!("expected review after Esc");
        };
        let mut saw_a = false;
        let mut saw_esc = false;
        review.draft.root.walk(&mut |action| {
            if let ActionKind::Key { key, .. } = &action.kind {
                saw_a |= key == "a";
                saw_esc |= key == "esc";
            }
        });
        assert!(saw_a);
        assert!(!saw_esc);
    }

    #[test]
    fn macro_record_cancel_resumes_hotkeys() {
        let hotkeys = MacroHotkeyBridge::new();
        let bridge = MacroRecordBridge::new();
        let mut catalog = ProgramCatalog::default();
        let mut ui = MacroRecordUi::default();
        assert!(ui.open(&hotkeys, &bridge, &mut catalog));
        assert!(hotkeys.is_suspended());
        bridge.on_key("a", true);
        bridge.cancel();
        pump(&mut ui, &hotkeys, &bridge, &mut catalog);
        assert!(!hotkeys.is_suspended());
        assert!(matches!(ui, MacroRecordUi::Closed));
        assert!(bridge.peek_events().is_empty());
    }
}
