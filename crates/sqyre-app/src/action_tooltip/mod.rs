//! In-tree action tooltip: view on hover, stick on click, pinned edit with Save/Cancel.

mod edit;
mod edit_header;
mod edit_shell;
mod geom;
pub(crate) mod help;
mod sections;
mod view;

use crate::pickers::{ActivePicker, PickerResult};
use crate::tree_chrome::{self, RowInteraction};
use eframe::egui::{self, Key, Modifiers, Order};
use sqyre_domain::{Action, ActionId, ActionKind, Macro};
use sqyre_validate::validate_action_persist;

use crate::paint_ctx::TipUiCtx;

pub use edit::apply_draft_preserving_children;
pub(crate) use edit::paint_edit_fields;
pub(crate) use edit_header::paint_action_edit_header;
use edit_shell::edit_tip_area_id;
use edit_shell::show_edit_window;
use geom::TIP_FALLBACK_ORIGIN;
#[cfg(test)]
#[allow(unused_imports)]
use geom::{tip_max_width, tip_min_w, TIP_ICON_CHROME, TIP_POINTER_ALONG, TIP_POINTER_BACK};
pub(crate) use view::{claim_view_tip_scroll, show_action_view_tip};
use view::{show_view_tip, view_tip_area_id, view_tip_pressed_outside};

/// Pinned edit payload (boxed so [`TooltipState`] stays small).
#[derive(Debug, Clone)]
pub struct TooltipEdit {
    pub action_id: ActionId,
    pub draft: Action,
    /// Snapshot at open; Save enables when `draft` differs (or provisional insert).
    baseline: Action,
    pub error: Option<String>,
    /// Screen position when edit opened (pinned, not mouse-follow).
    pub anchor: egui::Pos2,
    pub picker: ActivePicker,
    /// When true, Cancel / Escape / close removes this action from the tree
    /// (used for freshly inserted blank actions that were never saved).
    pub discard_on_cancel: bool,
    /// Extra ids removed with the provisional action (e.g. auto-paired key/click Up).
    pub discard_companions: Vec<ActionId>,
    /// Unclipped height of the fields column from the last frame.
    fields_height: f32,
    /// While true, size the window height to content (capped at screen max).
    /// Cleared after height settles, or when the user resizes. Re-enabled when
    /// the Advanced section is toggled so newly shown widgets grow the window.
    auto_fit: bool,
}

impl TooltipEdit {
    /// Provisional inserts are always saveable; otherwise require a draft change.
    fn save_enabled(&self) -> bool {
        self.discard_on_cancel || self.draft != self.baseline
    }
}

/// Tooltip lifecycle (editing flag + hover ownership).
#[derive(Debug, Clone, Default)]
pub enum TooltipState {
    #[default]
    Hidden,
    View {
        action_id: ActionId,
        /// Frozen pointer used for tip placement. `None` = follow the live pointer.
        pinned_at: Option<egui::Pos2>,
        /// Accumulated drag while pinned (applied on top of placement).
        pin_drag: egui::Vec2,
    },
    Edit(Box<TooltipEdit>),
}

impl TooltipState {
    pub fn is_editing(&self) -> bool {
        matches!(self, Self::Edit { .. })
    }

    /// True when a view tip is stuck at a frozen placement.
    pub fn is_view_pinned(&self) -> bool {
        matches!(
            self,
            Self::View {
                pinned_at: Some(_),
                ..
            }
        )
    }

    pub fn action_id(&self) -> Option<ActionId> {
        match self {
            Self::Hidden => None,
            Self::View { action_id, .. } => Some(*action_id),
            Self::Edit(edit) => Some(edit.action_id),
        }
    }

    pub fn open_view(&mut self, action_id: ActionId) {
        if self.is_editing() || self.is_view_pinned() {
            return;
        }
        *self = Self::View {
            action_id,
            pinned_at: None,
            pin_drag: egui::Vec2::ZERO,
        };
    }

    /// Pin the view tip using the pointer position that drives placement.
    pub fn pin_view(&mut self, action_id: ActionId, pointer: egui::Pos2) {
        if self.is_editing() {
            return;
        }
        *self = Self::View {
            action_id,
            pinned_at: Some(pointer),
            pin_drag: egui::Vec2::ZERO,
        };
    }

    pub fn open_edit(&mut self, action: &Action, anchor: egui::Pos2) {
        *self = Self::Edit(Box::new(TooltipEdit {
            action_id: action.id,
            draft: action.clone(),
            baseline: action.clone(),
            error: None,
            anchor,
            picker: ActivePicker::None,
            discard_on_cancel: false,
            discard_companions: Vec::new(),
            fields_height: 0.0,
            auto_fit: true,
        }));
    }

    /// Edit a freshly inserted blank action; Cancel removes it (and companions) from the tree.
    pub fn open_edit_new(
        &mut self,
        action: &Action,
        anchor: egui::Pos2,
        discard_companions: Vec<ActionId>,
    ) {
        *self = Self::Edit(Box::new(TooltipEdit {
            action_id: action.id,
            draft: action.clone(),
            baseline: action.clone(),
            error: None,
            anchor,
            picker: ActivePicker::None,
            discard_on_cancel: true,
            discard_companions,
            fields_height: 0.0,
            auto_fit: true,
        }));
    }

    /// Close the tooltip. Returns action ids that should be removed from the tree
    /// when a provisional new-action edit was cancelled.
    pub fn cancel(&mut self) -> Vec<ActionId> {
        let discard = match self {
            Self::Edit(edit) if edit.discard_on_cancel => {
                let mut ids = vec![edit.action_id];
                ids.append(&mut edit.discard_companions);
                ids
            }
            _ => Vec::new(),
        };
        *self = Self::Hidden;
        discard
    }

    pub fn dismiss_view(&mut self) {
        if matches!(self, Self::View { .. }) {
            *self = Self::Hidden;
        }
    }

    /// Validate draft (with live children) then apply. On failure keeps Edit + error.
    /// Image search may persist with no target items or search area; the macro
    /// tree shows that incompleteness via [`sqyre_validate::validate_action`].
    /// `before_mutate` runs after validation succeeds and before the tree is changed
    /// (for undo snapshots); it receives the pre-mutation root.
    pub fn try_save_validated(
        &mut self,
        root: &mut Action,
        macro_: Option<&Macro>,
        mut before_mutate: impl FnMut(&Action),
    ) -> bool {
        let Self::Edit(edit) = self else {
            return false;
        };
        let action_id = edit.action_id;
        let draft = edit.draft.clone();

        let Some(live) = root.find_by_id(action_id) else {
            edit.error = Some(format!("action {action_id} not found"));
            return false;
        };

        let mut candidate = draft;
        let preserved_then = live.children().to_vec();
        let preserved_else = live.else_children().map(|c| c.to_vec()).unwrap_or_default();
        if let Some(kids) = candidate.children_mut() {
            *kids = preserved_then;
        }
        if let Some(kids) = candidate.else_children_mut() {
            *kids = preserved_else;
        }
        candidate.id = live.id;

        if let Err(e) = validate_action_persist(&candidate, macro_) {
            edit.error = Some(e.to_string());
            return false;
        }

        before_mutate(root);

        let Some(live) = root.find_by_id_mut(action_id) else {
            edit.error = Some(format!("action {action_id} not found"));
            return false;
        };
        if let Err(e) = apply_draft_preserving_children(live, candidate) {
            edit.error = Some(e);
            return false;
        }

        *self = Self::View {
            action_id,
            pinned_at: None,
            pin_drag: egui::Vec2::ZERO,
        };
        true
    }

    /// Apply a key captured by [`KeyRecordUi`] onto a Key-action draft.
    pub fn apply_recorded_key(&mut self, recorded: String) {
        let Self::Edit(edit) = self else {
            return;
        };
        crate::recorded_action::apply_recorded_key(&mut edit.draft.kind, recorded);
    }

    /// Apply a chord from [`HotkeyRecordUi`] onto the open draft.
    /// Returns true when the draft consumed it.
    pub fn apply_recorded_chord(
        &mut self,
        recorded: Vec<String>,
        target: crate::recorded_action::ChordRecordTarget,
    ) -> bool {
        let Self::Edit(edit) = self else {
            return false;
        };
        crate::recorded_action::apply_recorded_chord(&mut edit.draft.kind, recorded, target)
    }

    /// Apply a hex color from the Find Pixel screen dropper onto the draft.
    #[cfg(feature = "native-runtime")]
    pub fn apply_recorded_color(&mut self, recorded: String) {
        let Self::Edit(edit) = self else {
            return;
        };
        crate::recorded_action::apply_recorded_color(&mut edit.draft.kind, recorded);
    }

    /// Surface a dropper/sample failure on the open edit dialog (no-op otherwise).
    #[cfg(feature = "native-runtime")]
    pub fn note_recorded_color_error(&mut self, msg: String) {
        if let Self::Edit(edit) = self {
            edit.error = Some(msg);
        }
    }

    /// Escape handling. Returns `(consumed, discard_ids)` — discard_ids is set when a
    /// provisional new-action edit is fully cancelled.
    pub fn handle_escape(&mut self) -> (bool, Vec<ActionId>) {
        match self {
            Self::Hidden => (false, Vec::new()),
            Self::Edit(edit)
                if matches!(
                    edit.picker,
                    ActivePicker::Coord {
                        cell_pick: Some(_),
                        ..
                    }
                ) =>
            {
                if let ActivePicker::Coord { cell_pick, .. } = &mut edit.picker {
                    *cell_pick = None;
                }
                (true, Vec::new())
            }
            Self::Edit(edit)
                if matches!(
                    edit.picker,
                    ActivePicker::Items { .. }
                        | ActivePicker::Coord { .. }
                        | ActivePicker::Macro { .. }
                        | ActivePicker::Window { .. }
                ) =>
            {
                edit.picker = ActivePicker::None;
                (true, Vec::new())
            }
            Self::View { .. } | Self::Edit { .. } => (true, self.cancel()),
        }
    }
}

/// Process one row's interaction against the tooltip state.
pub fn ingest_row(
    state: &mut TooltipState,
    action: &Action,
    interaction: RowInteraction,
    pointer: Option<egui::Pos2>,
) {
    let open_edit = match interaction.action {
        tree_chrome::RowAction::Edit => true,
        tree_chrome::RowAction::None => interaction.double_clicked || interaction.middle_clicked,
        tree_chrome::RowAction::Logs
        | tree_chrome::RowAction::Delete
        | tree_chrome::RowAction::AddElse
        | tree_chrome::RowAction::ToggleDisabled
        | tree_chrome::RowAction::HideElse => return,
    };

    if open_edit {
        let anchor = pointer.unwrap_or(egui::pos2(TIP_FALLBACK_ORIGIN, TIP_FALLBACK_ORIGIN));
        state.open_edit(action, anchor);
        return;
    }

    if state.is_editing() {
        return;
    }

    if state.is_view_pinned() && interaction.primary_pressed {
        // Press on any action row while stuck dismisses (other-action case
        // included). Outside presses are handled in `show`.
        state.dismiss_view();
        return;
    }

    if interaction.primary_clicked {
        let anchor = pointer.unwrap_or(egui::pos2(TIP_FALLBACK_ORIGIN, TIP_FALLBACK_ORIGIN));
        state.pin_view(action.id, anchor);
        return;
    }

    if state.is_view_pinned() {
        return;
    }

    if interaction.hovered {
        state.open_view(action.id);
    }
}

/// After all rows: if nothing hovered and we are in an unpinned View, hide.
pub fn end_hover_pass(state: &mut TooltipState, any_view_hover: bool) {
    if matches!(
        state,
        TooltipState::View {
            pinned_at: None,
            ..
        }
    ) && !any_view_hover
    {
        state.dismiss_view();
    }
}

/// View tips float at tooltip order; the edit window (or its picker) must be on top.
fn tip_owns_escape(state: &TooltipState, ctx: &egui::Context) -> bool {
    match state {
        TooltipState::Hidden => false,
        TooltipState::View { .. } => true,
        TooltipState::Edit(edit) => {
            !matches!(edit.picker, ActivePicker::None)
                || crate::focus_nav::is_top_layer(
                    ctx,
                    egui::LayerId::new(Order::Middle, edit_tip_area_id(edit.action_id)),
                )
        }
    }
}

/// Returns action ids that should be removed when a provisional new-action
/// edit was cancelled without saving.
pub fn show(
    state: &mut TooltipState,
    ctx: &egui::Context,
    macro_: &mut Macro,
    macros: &[(String, Vec<String>)],
    ui: &mut TipUiCtx<'_>,
    mut before_mutate: impl FnMut(&Action),
) -> Vec<ActionId> {
    let TipUiCtx {
        paint,
        theme,
        bridges,
        ..
    } = ui;
    if !bridges.key_record.is_open()
        && !bridges.hotkey_record.is_open()
        && !bridges.screen_click.is_armed()
        && tip_owns_escape(state, ctx)
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        let (consumed, discard) = state.handle_escape();
        if consumed {
            return discard;
        }
    }

    match state {
        TooltipState::Hidden => Vec::new(),
        TooltipState::View {
            action_id,
            pinned_at,
            pin_drag,
        } => {
            let action_id = *action_id;
            let pinned_at = *pinned_at;
            let pin_drag = *pin_drag;
            let Some(action) = macro_.root.find_by_id(action_id) else {
                *state = TooltipState::Hidden;
                return Vec::new();
            };
            let tip_id = view_tip_area_id(action_id);
            let drag = show_view_tip(ctx, tip_id, action, paint, *theme, pinned_at, pin_drag);
            if let TooltipState::View {
                pinned_at: Some(_),
                pin_drag,
                ..
            } = state
            {
                *pin_drag += drag;
            }
            if pinned_at.is_some() {
                // Hover already painted this Area id, so "visible last frame" is
                // true on the pin click — arm dismiss only after a pinned frame.
                let arm_key = egui::Id::new("action_view_tip_pin_arm_pass");
                let pass = ctx.cumulative_pass_nr();
                let armed = ctx
                    .data(|d| d.get_temp::<u64>(arm_key))
                    .is_some_and(|prev| prev + 1 == pass);
                if armed && view_tip_pressed_outside(ctx, tip_id) {
                    state.dismiss_view();
                } else if matches!(
                    state,
                    TooltipState::View {
                        pinned_at: Some(_),
                        ..
                    }
                ) {
                    ctx.data_mut(|d| d.insert_temp(arm_key, pass));
                }
            }
            Vec::new()
        }
        TooltipState::Edit { .. } => {
            show_edit_window(state, ctx, macro_, macros, ui, &mut before_mutate)
        }
    }
}

/// True when the user is dragging any window edge/corner resize handle.

pub(crate) fn apply_picker_result(draft: &mut Action, result: PickerResult) {
    match result {
        PickerResult::None => {}
        PickerResult::Items {
            targets,
            target_tags,
        } => {
            if let ActionKind::ImageSearch(d) = &mut draft.kind {
                d.targets = targets;
                if let Some(next_tags) = target_tags {
                    d.target_tags = next_tags;
                }
            }
        }
        PickerResult::Point(coord) => {
            if let ActionKind::Move { point, .. } = &mut draft.kind {
                *point = coord;
            }
        }
        PickerResult::SearchArea(coord) => match &mut draft.kind {
            ActionKind::ImageSearch(d) => d.search_area = coord,
            ActionKind::Ocr(d) => d.search_area = coord,
            ActionKind::FindPixel(d) => d.search_area = coord,
            ActionKind::ForEachCell { cells, .. } => *cells = coord,
            _ => {}
        },
        PickerResult::MacroName(name) => {
            if let ActionKind::RunMacro { macro_name } = &mut draft.kind {
                *macro_name = name;
            }
        }
        PickerResult::Window {
            process_path,
            window_title,
        } => {
            if let ActionKind::FocusWindow {
                process_path: path,
                window_title: title,
                ..
            } = &mut draft.kind
            {
                *path = process_path;
                *title = window_title;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint_ctx::{CatalogPaint, RecordBridges, VarTheme};
    use sqyre_domain::{root_loop, ActionKind, CoordinateRef, PressState, ScalarValue};

    fn wait_action(time: i64) -> Action {
        Action::new(ActionKind::timed_wait(ScalarValue::Int(time)))
    }

    #[test]
    fn middle_click_opens_edit_from_view() {
        let child = wait_action(100);
        let id = child.id;
        let mut state = TooltipState::Hidden;
        state.open_view(id);
        ingest_row(
            &mut state,
            &child,
            RowInteraction {
                middle_clicked: true,
                pointer_in_row: true,
                ..RowInteraction::default()
            },
            Some(egui::pos2(12.0, 8.0)),
        );
        match &state {
            TooltipState::Edit(edit) => {
                assert_eq!(edit.action_id, id);
                assert_eq!(edit.anchor, egui::pos2(12.0, 8.0));
            }
            other => panic!("expected Edit, got {other:?}"),
        }
    }

    #[test]
    fn view_to_edit_to_save_applies_draft() {
        let child = wait_action(100);
        let id = child.id;
        let mut root = root_loop(vec![child]);

        let mut state = TooltipState::Hidden;
        state.open_view(id);
        assert!(matches!(state, TooltipState::View { .. }));

        let live = root.find_by_id(id).unwrap().clone();
        state.open_edit(&live, egui::pos2(0.0, 0.0));
        if let TooltipState::Edit(edit) = &mut state {
            edit.draft.kind = ActionKind::timed_wait(ScalarValue::Int(250));
        }
        assert!(state.try_save_validated(&mut root, None, |_| {}));
        assert!(
            matches!(state, TooltipState::View { action_id, pinned_at: None, .. } if action_id == id)
        );
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::Wait { time, .. } => assert_eq!(*time, ScalarValue::Int(250)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn cancel_discards_draft() {
        let child = wait_action(100);
        let id = child.id;
        let root = root_loop(vec![child]);
        let live = root.find_by_id(id).unwrap().clone();
        let mut state = TooltipState::Hidden;
        state.open_edit(&live, egui::pos2(0.0, 0.0));
        if let TooltipState::Edit(edit) = &mut state {
            edit.draft.kind = ActionKind::timed_wait(ScalarValue::Int(999));
        }
        assert_eq!(state.cancel(), Vec::<ActionId>::new());
        assert!(matches!(state, TooltipState::Hidden));
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::Wait { time, .. } => assert_eq!(*time, ScalarValue::Int(100)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn cancel_provisional_new_returns_discard_id() {
        let child = wait_action(100);
        let id = child.id;
        let mut state = TooltipState::Hidden;
        state.open_edit_new(&child, egui::pos2(0.0, 0.0), Vec::new());
        assert_eq!(state.cancel(), vec![id]);
        assert!(matches!(state, TooltipState::Hidden));
    }

    #[test]
    fn validate_failure_keeps_edit() {
        let child = Action::new(ActionKind::Key {
            key: "a".into(),
            state: PressState::Down,
        });
        let id = child.id;
        let mut root = root_loop(vec![child]);
        let live = root.find_by_id(id).unwrap().clone();
        let mut state = TooltipState::Hidden;
        state.open_edit(&live, egui::pos2(0.0, 0.0));
        if let TooltipState::Edit(edit) = &mut state {
            edit.draft.kind = ActionKind::Key {
                key: String::new(),
                state: PressState::Down,
            };
        }
        assert!(!state.try_save_validated(&mut root, None, |_| {}));
        assert!(matches!(
            state,
            TooltipState::Edit(edit) if edit.error.is_some()
        ));
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::Key { key, .. } => assert_eq!(key, "a"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn image_search_saves_without_targets() {
        let child = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                targets: vec!["Game~Item".into()],
                search_area: Default::default(),
                tolerance: 0.95,
                blur: 5,
                ..Default::default()
            },
        )));
        let id = child.id;
        let mut root = root_loop(vec![child]);
        let live = root.find_by_id(id).unwrap().clone();
        let mut state = TooltipState::Hidden;
        state.open_edit(&live, egui::pos2(0.0, 0.0));
        if let TooltipState::Edit(edit) = &mut state {
            if let ActionKind::ImageSearch(d) = &mut edit.draft.kind {
                d.targets.clear();
            }
        }
        assert!(state.try_save_validated(&mut root, None, |_| {}));
        assert!(
            matches!(state, TooltipState::View { action_id, pinned_at: None, .. } if action_id == id)
        );
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::ImageSearch(d) => assert!(d.targets.is_empty()),
            other => panic!("unexpected {other:?}"),
        }
        assert!(sqyre_validate::validate_action(root.find_by_id(id).unwrap(), None).is_err());
    }

    #[test]
    fn apply_recorded_key_updates_key_draft() {
        let child = Action::new(ActionKind::Key {
            key: String::new(),
            state: PressState::Down,
        });
        let mut state = TooltipState::Hidden;
        state.open_edit(&child, egui::pos2(0.0, 0.0));
        state.apply_recorded_key("f5".into());
        match &state {
            TooltipState::Edit(edit) => match &edit.draft.kind {
                ActionKind::Key { key, .. } => assert_eq!(key, "f5"),
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("expected Edit, got {other:?}"),
        }
    }

    #[test]
    fn apply_recorded_chord_updates_nav_select_slot() {
        use crate::recorded_action::{ChordRecordTarget, NavChordSlot};

        let child = Action::new(ActionKind::NavigateSelect(Box::default()));
        let mut state = TooltipState::Hidden;
        state.open_edit(&child, egui::pos2(0.0, 0.0));
        assert!(state.apply_recorded_chord(
            vec!["up".into()],
            ChordRecordTarget::NavSelect(NavChordSlot::Up),
        ));
        match &state {
            TooltipState::Edit(edit) => match &edit.draft.kind {
                ActionKind::NavigateSelect(data) => {
                    assert_eq!(data.chords.up, ["up".to_string()]);
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("expected Edit, got {other:?}"),
        }
    }

    #[test]
    fn apply_recorded_chord_updates_nav_key() {
        use crate::recorded_action::ChordRecordTarget;

        let child = Action::new(ActionKind::NavigateKey {
            name: "branch".into(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        });
        let mut state = TooltipState::Hidden;
        state.open_edit(&child, egui::pos2(0.0, 0.0));
        assert!(state.apply_recorded_chord(vec!["f2".into()], ChordRecordTarget::Inferred));
        match &state {
            TooltipState::Edit(edit) => match &edit.draft.kind {
                ActionKind::NavigateKey { chord, .. } => {
                    assert_eq!(chord, &["f2".to_string()]);
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("expected Edit, got {other:?}"),
        }
    }

    #[test]
    #[cfg(feature = "native-runtime")]
    fn apply_recorded_color_updates_find_pixel_draft() {
        let child = Action::new(ActionKind::FindPixel(Box::new(
            sqyre_domain::FindPixelData {
                target_color: "ffffff".into(),
                ..Default::default()
            },
        )));
        let mut state = TooltipState::Hidden;
        state.open_edit(&child, egui::pos2(0.0, 0.0));
        state.apply_recorded_color("ab12cd".into());
        match &state {
            TooltipState::Edit(edit) => match &edit.draft.kind {
                ActionKind::FindPixel(d) => {
                    assert_eq!(d.target_color, "ab12cd")
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("expected Edit, got {other:?}"),
        }
    }

    #[test]
    fn apply_preserves_subactions() {
        let inner_id = ActionId::new();
        let branch_id = ActionId::new();
        let mut wait = wait_action(1);
        wait.id = inner_id;
        let mut root = root_loop(vec![Action {
            id: branch_id,
            disabled: false,
            else_enabled: None,
            kind: ActionKind::Loop {
                name: "outer".into(),
                count: ScalarValue::Int(2),
                subactions: vec![wait],
            },
        }]);

        let mut draft = root.find_by_id(branch_id).unwrap().clone();
        draft.kind = ActionKind::Loop {
            name: "renamed".into(),
            count: ScalarValue::Int(5),
            subactions: vec![],
        };
        let live = root.find_by_id_mut(branch_id).unwrap();
        apply_draft_preserving_children(live, draft).unwrap();
        match &root.find_by_id(branch_id).unwrap().kind {
            ActionKind::Loop {
                name,
                count,
                subactions,
            } => {
                assert_eq!(name, "renamed");
                assert_eq!(*count, ScalarValue::Int(5));
                assert_eq!(subactions.len(), 1);
                assert_eq!(subactions[0].id, inner_id);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn image_search_targets_round_trip_via_apply() {
        let id = ActionId::new();
        let mut root = root_loop(vec![Action {
            id,
            disabled: false,
            else_enabled: None,
            kind: ActionKind::ImageSearch(Box::new(sqyre_domain::ImageSearchData {
                name: "find".into(),
                targets: vec!["P~A".into()],
                search_area: CoordinateRef("P~Box".into()),
                tolerance: 0.9,
                ..Default::default()
            })),
        }]);
        let mut draft = root.find_by_id(id).unwrap().clone();
        if let ActionKind::ImageSearch(d) = &mut draft.kind {
            d.targets = vec!["P~B".into(), "P~C".into()];
        }
        apply_draft_preserving_children(root.find_by_id_mut(id).unwrap(), draft).unwrap();
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::ImageSearch(d) => {
                assert_eq!(
                    d.targets.as_slice(),
                    ["P~B".to_string(), "P~C".to_string()].as_slice()
                );
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn escape_dismisses_view_and_edit() {
        let mut state = TooltipState::View {
            action_id: ActionId::new(),
            pinned_at: Some(egui::pos2(10.0, 10.0)),
            pin_drag: egui::Vec2::ZERO,
        };
        assert_eq!(state.handle_escape(), (true, Vec::new()));
        assert!(matches!(state, TooltipState::Hidden));

        let draft = wait_action(1);
        state.open_edit(&draft, egui::pos2(0.0, 0.0));
        assert_eq!(state.handle_escape(), (true, Vec::new()));
        assert!(matches!(state, TooltipState::Hidden));

        let draft = wait_action(2);
        let id = draft.id;
        state.open_edit_new(&draft, egui::pos2(0.0, 0.0), Vec::new());
        assert_eq!(state.handle_escape(), (true, vec![id]));
        assert!(matches!(state, TooltipState::Hidden));
    }

    #[test]
    fn tip_max_width_scales_with_viewport() {
        let floor = crate::widgets::FLOATER_MIN_COMPACT[0];
        // Narrow viewport: still at least the floater floor.
        assert_eq!(tip_max_width(300.0), floor);
        // Otherwise half the constrain width.
        assert!((tip_max_width(1200.0) - 600.0).abs() < 0.5);
        assert!((tip_max_width(4000.0) - 2000.0).abs() < 0.5);
    }

    #[test]
    fn tip_geometry_uses_shared_tokens() {
        assert_eq!(tip_min_w(), crate::widgets::FLOATER_MIN_COMPACT[0]);
        assert_eq!(
            TIP_POINTER_ALONG,
            crate::theme::SPACE_12 + crate::theme::SPACE_2
        );
        assert_eq!(TIP_POINTER_BACK, crate::theme::SPACE_8);
        assert_eq!(TIP_FALLBACK_ORIGIN, crate::theme::SPACE_8 * 5.0);
        assert_eq!(TIP_ICON_CHROME, crate::theme::SPACE_12 * 3.0);
    }

    /// The fields scroll's floating V-bar must sit on the window's right edge.
    /// Anything narrower (content edge, un-expanded bound) leaves a dead strip.
    #[test]
    fn edit_tip_scrollbar_stays_at_window_edge() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);

        let mut macro_ = crate::docs_fixture::demo_macro();
        let image_search = macro_
            .root
            .children()
            .iter()
            .find(|a| matches!(a.kind, ActionKind::ImageSearch(_)))
            .cloned()
            .expect("demo macro has an image search action");
        let mut state = TooltipState::Hidden;
        state.open_edit(&image_search, egui::pos2(80.0, 60.0));

        let catalog = sqyre_persist::ProgramCatalog::default();
        let mut icons = crate::icon_cache::IconCache::new();
        let mut previews = crate::preview_tooltip::PreviewTooltipCache::new();
        let mut key_record = crate::key_record::KeyRecordUi::default();
        let mut hotkey_record = crate::hotkey_record::HotkeyRecordUi::default();
        let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        let screen_click = sqyre_hotkeys::ScreenClickBridge::new();
        let known_vars = sqyre_domain::collect_known_variable_names(&macro_);
        let macros = vec![(macro_.name.clone(), macro_.tags.clone())];

        let mut gap = f32::NAN;
        let mut bar_seen = false;
        for frame in 0..12 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(640.0, 360.0),
                )),
                time: Some(frame as f64 * 0.1),
                predicted_dt: 0.1,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let mut tip = TipUiCtx {
                    paint: CatalogPaint {
                        catalog: sqyre_persist::CatalogView::from(&catalog),
                        icons: &mut icons,
                        previews: &mut previews,
                    },
                    theme: VarTheme {
                        known_vars: &known_vars,
                        is_dark: true,
                    },
                    bridges: RecordBridges {
                        key_record: &mut key_record,
                        hotkey_record: &mut hotkey_record,
                        macro_hotkeys: &macro_hotkeys,
                        screen_click: &screen_click,
                    },
                    compact_program_headers: false,
                    pending_scale: None,
                };
                let _ = show(&mut state, ui.ctx(), &mut macro_, &macros, &mut tip, |_| {});
            });
            let win = ctx.memory(|m| m.area_rect(edit_tip_area_id(image_search.id)));
            // The floating V-bar (background + handle) paints as tall thin
            // rects; the theme leaves their fills transparent, so match on
            // shape alone and take the rightmost one inside the window.
            if let Some(win) = win {
                let bar_right = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Rect(r)
                            if r.rect.width() <= 12.0
                                && r.rect.height() > 120.0
                                && r.rect.min.x >= win.left() =>
                        {
                            Some(r.rect.max.x)
                        }
                        _ => None,
                    })
                    .fold(f32::NEG_INFINITY, f32::max);
                if bar_right.is_finite() {
                    bar_seen = true;
                    gap = win.right() - bar_right;
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(bar_seen, "fields scroll never showed a vertical bar");
        assert!(gap >= 0.0, "scrollbar past fill edge (gap={gap:.1})");
        // Trailing pad + stroke; much larger means leftover chrome padding.
        let max_gap = 1.0 + f32::from(crate::theme::SCROLL_HOST_TRAILING) + 1.0;
        assert!(
            gap <= max_gap,
            "scrollbar floats {gap:.1}pt left of the window edge (max {max_gap})"
        );
    }

    #[test]
    fn move_field_apply() {
        let id = ActionId::new();
        let mut root = root_loop(vec![Action {
            id,
            disabled: false,
            else_enabled: None,
            kind: ActionKind::Move {
                point: CoordinateRef("P~A".into()),
                smooth: false,
                smooth_low: 0.05,
                smooth_high: 0.2,
                smooth_delay_ms: 1,
            },
        }]);
        let mut draft = root.find_by_id(id).unwrap().clone();
        if let ActionKind::Move { point, smooth, .. } = &mut draft.kind {
            point.0 = "P~B".into();
            *smooth = true;
        }
        apply_draft_preserving_children(root.find_by_id_mut(id).unwrap(), draft).unwrap();
        match &root.find_by_id(id).unwrap().kind {
            ActionKind::Move { point, smooth, .. } => {
                assert_eq!(point.0, "P~B");
                assert!(*smooth);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn primary_click_pins_view_at_pointer() {
        let child = wait_action(100);
        let id = child.id;
        let mut state = TooltipState::Hidden;
        state.open_view(id);
        let pointer = egui::pos2(42.0, 17.0);
        ingest_row(
            &mut state,
            &child,
            RowInteraction {
                primary_clicked: true,
                pointer_in_row: true,
                hovered: true,
                ..RowInteraction::default()
            },
            Some(pointer),
        );
        match &state {
            TooltipState::View {
                action_id,
                pinned_at: Some(at),
                pin_drag,
            } => {
                assert_eq!(*pin_drag, egui::Vec2::ZERO);
                assert_eq!(*action_id, id);
                assert_eq!(*at, pointer);
            }
            other => panic!("expected pinned View, got {other:?}"),
        }
    }

    #[test]
    fn pinned_view_survives_hover_leave() {
        let id = ActionId::new();
        let mut state = TooltipState::View {
            action_id: id,
            pinned_at: Some(egui::pos2(8.0, 8.0)),
            pin_drag: egui::Vec2::ZERO,
        };
        end_hover_pass(&mut state, false);
        assert!(matches!(
            state,
            TooltipState::View {
                pinned_at: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn pinned_view_ignores_hover_on_other_action() {
        let pinned = wait_action(1);
        let other = wait_action(2);
        let pinned_id = pinned.id;
        let mut state = TooltipState::View {
            action_id: pinned_id,
            pinned_at: Some(egui::pos2(8.0, 8.0)),
            pin_drag: egui::Vec2::ZERO,
        };
        ingest_row(
            &mut state,
            &other,
            RowInteraction {
                hovered: true,
                pointer_in_row: true,
                ..RowInteraction::default()
            },
            Some(egui::pos2(100.0, 100.0)),
        );
        match &state {
            TooltipState::View {
                action_id,
                pinned_at: Some(_),
                ..
            } => assert_eq!(*action_id, pinned_id),
            other => panic!("expected pinned View unchanged, got {other:?}"),
        }
    }

    #[test]
    fn click_other_action_dismisses_pinned() {
        let pinned = wait_action(1);
        let other = wait_action(2);
        let mut state = TooltipState::View {
            action_id: pinned.id,
            pinned_at: Some(egui::pos2(8.0, 8.0)),
            pin_drag: egui::Vec2::ZERO,
        };
        ingest_row(
            &mut state,
            &other,
            RowInteraction {
                primary_pressed: true,
                pointer_in_row: true,
                hovered: true,
                ..RowInteraction::default()
            },
            Some(egui::pos2(100.0, 100.0)),
        );
        assert!(matches!(state, TooltipState::Hidden));
    }

    /// Hosts a pinned view tip across frames for outside-click dismiss.
    struct ViewTipHost {
        ctx: egui::Context,
        state: TooltipState,
        macro_: sqyre_domain::Macro,
        catalog: sqyre_persist::ProgramCatalog,
        icons: crate::icon_cache::IconCache,
        previews: crate::preview_tooltip::PreviewTooltipCache,
        key_record: crate::key_record::KeyRecordUi,
        hotkey_record: crate::hotkey_record::HotkeyRecordUi,
        macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
        screen_click: sqyre_hotkeys::ScreenClickBridge,
        known_vars: sqyre_domain::KnownVariableNames,
        macros: Vec<(String, Vec<String>)>,
        time: f64,
        action_id: ActionId,
    }

    impl ViewTipHost {
        fn pinned(action: &Action, at: egui::Pos2) -> Self {
            let macro_ = sqyre_domain::Macro {
                name: "m".into(),
                root: root_loop(vec![action.clone()]),
                global_delay: 0,
                keyboard_delay: 25,
                mouse_delay: 25,
                hotkey: Vec::new(),
                hotkey_trigger: String::new(),
                tags: Vec::new(),
                variable_decls: Vec::new(),
                variables: Default::default(),
            };
            let known_vars = sqyre_domain::collect_known_variable_names(&macro_);
            let macros = vec![(macro_.name.clone(), macro_.tags.clone())];
            let mut state = TooltipState::Hidden;
            state.pin_view(action.id, at);
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            Self {
                ctx,
                state,
                macro_,
                catalog: sqyre_persist::ProgramCatalog::default(),
                icons: crate::icon_cache::IconCache::new(),
                previews: crate::preview_tooltip::PreviewTooltipCache::new(),
                key_record: crate::key_record::KeyRecordUi::default(),
                hotkey_record: crate::hotkey_record::HotkeyRecordUi::default(),
                macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge::new(),
                screen_click: sqyre_hotkeys::ScreenClickBridge::new(),
                known_vars,
                macros,
                time: 0.0,
                action_id: action.id,
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.1;
            let ctx = self.ctx.clone();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                time: Some(self.time),
                predicted_dt: 0.1,
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let mut tip = TipUiCtx {
                    paint: CatalogPaint {
                        catalog: sqyre_persist::CatalogView::from(&self.catalog),
                        icons: &mut self.icons,
                        previews: &mut self.previews,
                    },
                    theme: VarTheme {
                        known_vars: &self.known_vars,
                        is_dark: true,
                    },
                    bridges: RecordBridges {
                        key_record: &mut self.key_record,
                        hotkey_record: &mut self.hotkey_record,
                        macro_hotkeys: &self.macro_hotkeys,
                        screen_click: &self.screen_click,
                    },
                    compact_program_headers: false,
                    pending_scale: None,
                };
                let _ = show(
                    &mut self.state,
                    ui.ctx(),
                    &mut self.macro_,
                    &self.macros,
                    &mut tip,
                    |_| {},
                );
            });
            out.drop_without_applying_deltas();
        }

        fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }

        fn tip_rect(&self) -> egui::Rect {
            self.ctx
                .memory(|m| m.area_rect(view_tip_area_id(self.action_id)))
                .expect("pinned view tip area")
        }

        fn is_pinned(&self) -> bool {
            self.state.is_view_pinned()
        }

        fn pin_drag(&self) -> egui::Vec2 {
            match &self.state {
                TooltipState::View { pin_drag, .. } => *pin_drag,
                _ => egui::Vec2::ZERO,
            }
        }
    }

    #[test]
    fn pinned_view_drag_moves_tip() {
        let action = wait_action(40);
        let pin_at = egui::pos2(280.0, 160.0);
        let mut host = ViewTipHost::pinned(&action, pin_at);
        host.frame(Vec::new());
        host.frame(Vec::new());
        let start = host.tip_rect();
        let from = start.center();
        let to = from + egui::vec2(40.0, 25.0);
        host.frame(ViewTipHost::pointer(from, true));
        host.frame(vec![
            egui::Event::PointerMoved(to),
            egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        host.frame(ViewTipHost::pointer(to, false));
        let drag = host.pin_drag();
        assert!(
            drag.length() > 1.0,
            "dragging the pinned tip should accumulate pin_drag, got {drag:?}"
        );
        let after = host.tip_rect();
        assert!(
            (after.min - start.min).length() > 1.0,
            "tip rect should move with drag: {start:?} -> {after:?}"
        );
        assert!(host.is_pinned(), "drag must not dismiss the tip");
    }

    #[test]
    fn pinned_view_click_outside_dismisses() {
        let action = wait_action(40);
        let pin_at = egui::pos2(280.0, 160.0);
        let mut host = ViewTipHost::pinned(&action, pin_at);

        // Pin-frame press must not dismiss (arm after the first pinned frame).
        let outside = egui::pos2(8.0, 8.0);
        host.frame(ViewTipHost::pointer(outside, true));
        assert!(
            host.is_pinned(),
            "a press on the pin frame must not dismiss"
        );

        host.frame(Vec::new());
        let tip = host.tip_rect();
        assert!(
            !tip.contains(outside),
            "test press {outside:?} landed inside the tip {tip:?}"
        );
        // Release alone must not dismiss — only the press does.
        host.frame(ViewTipHost::pointer(outside, false));
        assert!(
            host.is_pinned(),
            "a release outside must not dismiss the tip"
        );
        host.frame(ViewTipHost::pointer(outside, true));
        assert!(!host.is_pinned(), "a later press outside dismisses the tip");
        assert!(matches!(host.state, TooltipState::Hidden));
    }

    /// Hosts one edit tooltip across frames so pointer events can dismiss it.
    struct EditTipHost {
        ctx: egui::Context,
        state: TooltipState,
        macro_: sqyre_domain::Macro,
        catalog: sqyre_persist::ProgramCatalog,
        icons: crate::icon_cache::IconCache,
        previews: crate::preview_tooltip::PreviewTooltipCache,
        key_record: crate::key_record::KeyRecordUi,
        hotkey_record: crate::hotkey_record::HotkeyRecordUi,
        macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
        screen_click: sqyre_hotkeys::ScreenClickBridge,
        known_vars: sqyre_domain::KnownVariableNames,
        macros: Vec<(String, Vec<String>)>,
        time: f64,
        discarded: Vec<ActionId>,
        /// Foreground shield at the origin, covering clicks that must not dismiss.
        shield: bool,
    }

    impl EditTipHost {
        fn open(action: &Action, anchor: egui::Pos2, provisional: bool) -> Self {
            let macro_ = sqyre_domain::Macro {
                name: "m".into(),
                root: root_loop(vec![action.clone()]),
                global_delay: 0,
                keyboard_delay: 25,
                mouse_delay: 25,
                hotkey: Vec::new(),
                hotkey_trigger: String::new(),
                tags: Vec::new(),
                variable_decls: Vec::new(),
                variables: Default::default(),
            };
            let known_vars = sqyre_domain::collect_known_variable_names(&macro_);
            let macros = vec![(macro_.name.clone(), macro_.tags.clone())];
            let mut state = TooltipState::Hidden;
            if provisional {
                state.open_edit_new(action, anchor, Vec::new());
            } else {
                state.open_edit(action, anchor);
            }
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            Self {
                ctx,
                state,
                macro_,
                catalog: sqyre_persist::ProgramCatalog::default(),
                icons: crate::icon_cache::IconCache::new(),
                previews: crate::preview_tooltip::PreviewTooltipCache::new(),
                key_record: crate::key_record::KeyRecordUi::default(),
                hotkey_record: crate::hotkey_record::HotkeyRecordUi::default(),
                macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge::new(),
                screen_click: sqyre_hotkeys::ScreenClickBridge::new(),
                known_vars,
                macros,
                time: 0.0,
                discarded: Vec::new(),
                shield: false,
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.1;
            let ctx = self.ctx.clone();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                time: Some(self.time),
                predicted_dt: 0.1,
                events,
                ..Default::default()
            };
            let shield = self.shield;
            let out = ctx.run_ui(input, |ui| {
                if shield {
                    egui::Area::new(egui::Id::new("edit_tip_test_shield"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(egui::Pos2::ZERO)
                        .interactable(true)
                        .show(ui.ctx(), |ui| {
                            ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click());
                        });
                }
                let mut tip = TipUiCtx {
                    paint: CatalogPaint {
                        catalog: sqyre_persist::CatalogView::from(&self.catalog),
                        icons: &mut self.icons,
                        previews: &mut self.previews,
                    },
                    theme: VarTheme {
                        known_vars: &self.known_vars,
                        is_dark: true,
                    },
                    bridges: RecordBridges {
                        key_record: &mut self.key_record,
                        hotkey_record: &mut self.hotkey_record,
                        macro_hotkeys: &self.macro_hotkeys,
                        screen_click: &self.screen_click,
                    },
                    compact_program_headers: false,
                    pending_scale: None,
                };
                self.discarded = show(
                    &mut self.state,
                    ui.ctx(),
                    &mut self.macro_,
                    &self.macros,
                    &mut tip,
                    |_| {},
                );
            });
            out.drop_without_applying_deltas();
        }

        fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }

        /// Press and release in one frame — the shape of the click that opens the editor.
        fn click_same_frame(&mut self, pos: egui::Pos2) {
            let mut events = Self::pointer(pos, true);
            events.extend(Self::pointer(pos, false));
            self.frame(events);
        }

        fn click(&mut self, pos: egui::Pos2) {
            self.frame(Self::pointer(pos, true));
            self.frame(Self::pointer(pos, false));
        }

        fn editing(&self) -> bool {
            self.state.is_editing()
        }

        fn window_rect(&self) -> egui::Rect {
            let id = self.state.action_id().expect("edit open");
            self.ctx
                .memory(|m| m.area_rect(edit_tip_area_id(id)))
                .expect("edit window rect")
        }

        fn close_button_center(&self) -> egui::Pos2 {
            let id = self.state.action_id().expect("edit open");
            let layer = egui::LayerId::new(egui::Order::Middle, edit_tip_area_id(id));
            let win = self.window_rect();
            // Header band: the Close icon is the rightmost roughly-square button.
            // Resize grips are thin strips and sit outside this filter.
            let header_bottom = win.top() + 64.0;
            self.ctx
                .viewport(|v| {
                    v.prev_pass
                        .widgets
                        .get_layer(layer)
                        .filter(|w| {
                            let size = w.rect.size();
                            w.sense.senses_click()
                                && w.enabled
                                && w.rect.center().y <= header_bottom
                                && size.x >= 12.0
                                && size.y >= 12.0
                                && (size.x - size.y).abs() < 16.0
                        })
                        .max_by(|a, b| a.rect.right().total_cmp(&b.rect.right()))
                        .map(|w| w.rect.center())
                })
                .expect("close button in the edit header")
        }
    }

    #[test]
    fn edit_tip_close_button_discards_provisional_edit() {
        let action = wait_action(40);
        let id = action.id;
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), true);
        host.frame(Vec::new());
        host.frame(Vec::new());
        let at = host.close_button_center();
        assert!(
            host.window_rect().contains(at),
            "close button sits inside the edit window"
        );
        host.click(at);
        assert!(!host.editing(), "Close dismisses the editor");
        assert_eq!(host.discarded, vec![id]);
    }

    #[test]
    fn edit_tip_click_outside_closes_after_it_is_open() {
        let action = wait_action(40);
        let id = action.id;
        let outside = egui::pos2(8.0, 8.0);
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), true);

        // The opening click arrives on the first frame the window is shown.
        host.click_same_frame(outside);
        assert!(
            host.editing(),
            "the click that opens the editor must not close it"
        );

        host.frame(Vec::new());
        let win = host.window_rect();
        assert!(
            !win.contains(outside),
            "test click {outside:?} landed inside the window {win:?}"
        );
        // Same press+release shape as the opening click, now that the window
        // was on screen last frame.
        host.click_same_frame(outside);
        assert!(!host.editing(), "a later click outside closes the editor");
        assert_eq!(host.discarded, vec![id]);

        host.state.open_edit(&action, egui::pos2(280.0, 160.0));
        host.frame(Vec::new());
        host.frame(Vec::new());
        let inside = host.window_rect().center();
        host.click(inside);
        assert!(host.editing(), "a click inside the editor leaves it open");
    }

    #[test]
    fn edit_tip_click_on_foreground_popup_stays_open() {
        let action = wait_action(40);
        let mut host = EditTipHost::open(&action, egui::pos2(400.0, 240.0), false);
        host.shield = true;
        host.frame(Vec::new());
        host.frame(Vec::new());
        let on_popup = egui::pos2(16.0, 16.0);
        let win = host.window_rect();
        assert!(
            !win.contains(on_popup),
            "popup click {on_popup:?} should be outside the editor {win:?}"
        );
        host.click(on_popup);
        assert!(
            host.editing(),
            "a click on a popup above the editor does not close it"
        );

        let outside = egui::pos2(120.0, 16.0);
        assert!(!host.window_rect().contains(outside));
        host.click(outside);
        assert!(
            !host.editing(),
            "a click outside both surfaces still closes"
        );
    }

    #[test]
    fn edit_tip_click_outside_ignored_while_recording_a_key() {
        let action = wait_action(40);
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), false);
        let hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        host.key_record.open(&hotkeys);
        host.frame(Vec::new());
        host.frame(Vec::new());
        host.click(egui::pos2(8.0, 8.0));
        assert!(
            host.editing(),
            "an outside click while a key is being recorded leaves the editor open"
        );
    }
}
