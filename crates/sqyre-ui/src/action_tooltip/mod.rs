//! In-tree action tooltip: view on hover, stick on click, pinned edit with Save/Cancel.

mod edit;
mod edit_header;
mod edit_shell;
mod geom;
mod sections;
#[cfg(test)]
mod test_harness;
mod view;

use crate::paint_ctx::CatalogPaint;
use crate::pickers::{ActivePicker, PickerResult};
use crate::tree::chrome::RowInteraction;
use egui::{self, Key, Modifiers, Order};
use sqyre_domain::{Action, ActionId, ActionKind, Macro};
use sqyre_validate::validate_action_persist;

use crate::paint_ctx::TipUiCtx;

pub(crate) use edit::apply_draft_preserving_children;
pub(crate) use edit::paint_edit_fields;
pub(crate) use edit_header::paint_action_edit_header;
use edit_shell::edit_tip_area_id;
use edit_shell::show_edit_window;
use geom::TIP_FALLBACK_ORIGIN;
pub use view::claim_view_tip_scroll;
pub(crate) use view::show_action_view_tip;
use view::{show_view_tip, view_tip_area_id, view_tip_press_dismisses};

/// Pinned edit payload (boxed so [`TooltipState`] stays small).
#[derive(Debug, Clone)]
pub struct TooltipEdit {
    pub action_id: ActionId,
    pub(crate) draft: Action,
    /// Snapshot at open; Save enables when `draft` differs (or provisional insert).
    baseline: Action,
    pub error: Option<String>,
    /// Screen position when edit opened (pinned, not mouse-follow).
    pub anchor: egui::Pos2,
    pub picker: ActivePicker,
    /// When true, Cancel / Escape / close removes this action from the tree
    /// (used for freshly inserted blank actions that were never saved).
    pub(crate) discard_on_cancel: bool,
    /// Extra ids removed with the provisional action (e.g. auto-paired key/click Up).
    pub(crate) discard_companions: Vec<ActionId>,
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
    /// True while the edit tip has a picker open (it owns the page's right panel).
    pub fn picker_open(&self) -> bool {
        matches!(self, Self::Edit(edit) if edit.picker.is_open())
    }

    /// Paint the edit tip's open picker into the right panel and apply a Save
    /// onto the draft.
    pub fn paint_picker(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        macros: &[(String, Vec<String>)],
        compact_program_headers: bool,
    ) {
        if let Self::Edit(edit) = self {
            let result = crate::pickers::paint_picker_panel(
                ui,
                &mut edit.picker,
                paint,
                macros,
                compact_program_headers,
            );
            apply_picker_result(&mut edit.draft, result);
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(self, Self::Edit { .. })
    }

    /// True when a view tip is stuck at a frozen placement.
    pub(crate) fn is_view_pinned(&self) -> bool {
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

    pub(crate) fn open_view(&mut self, action_id: ActionId) {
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
    pub(crate) fn pin_view(&mut self, action_id: ActionId, pointer: egui::Pos2) {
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

    pub(crate) fn dismiss_view(&mut self) {
        if matches!(self, Self::View { .. }) {
            *self = Self::Hidden;
        }
    }

    /// Validate draft (with live children) then apply. On failure keeps Edit + error.
    /// Image search may persist with no target items or search area; the macro
    /// tree shows that incompleteness via [`sqyre_validate::validate_action`].
    /// `before_mutate` runs after validation succeeds and before the tree is changed
    /// (for undo snapshots); it receives the pre-mutation root.
    pub(crate) fn try_save_validated(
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
            edit.error = Some(e.to_string());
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
        crate::record::target::apply_recorded_key(&mut edit.draft.kind, recorded);
    }

    /// Apply a chord from [`HotkeyRecordUi`] onto the open draft.
    /// Returns true when the draft consumed it.
    pub fn apply_recorded_chord(
        &mut self,
        recorded: Vec<String>,
        target: crate::record::target::ChordRecordTarget,
    ) -> bool {
        let Self::Edit(edit) = self else {
            return false;
        };
        crate::record::target::apply_recorded_chord(&mut edit.draft.kind, recorded, target)
    }

    /// Apply a hex color from the Find Pixel screen dropper onto the draft.
    pub fn apply_recorded_color(&mut self, recorded: String) {
        let Self::Edit(edit) = self else {
            return;
        };
        crate::record::target::apply_recorded_color(&mut edit.draft.kind, recorded);
    }

    /// Surface a dropper/sample failure on the open edit dialog (no-op otherwise).
    pub fn note_recorded_color_error(&mut self, msg: String) {
        if let Self::Edit(edit) = self {
            edit.error = Some(msg);
        }
    }

    /// Escape handling. Returns `(consumed, discard_ids)` — discard_ids is set when a
    /// provisional new-action edit is fully cancelled.
    pub(crate) fn handle_escape(&mut self) -> (bool, Vec<ActionId>) {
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
pub(crate) fn ingest_row(
    state: &mut TooltipState,
    action: &Action,
    interaction: RowInteraction,
    pointer: Option<egui::Pos2>,
) {
    let open_edit = match interaction.action {
        crate::tree::chrome::RowAction::Edit => true,
        crate::tree::chrome::RowAction::None => {
            interaction.double_clicked || interaction.middle_clicked
        }
        crate::tree::chrome::RowAction::Logs
        | crate::tree::chrome::RowAction::Delete
        | crate::tree::chrome::RowAction::AddElse
        | crate::tree::chrome::RowAction::ToggleDisabled
        | crate::tree::chrome::RowAction::HideElse => return,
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
pub(crate) fn end_hover_pass(state: &mut TooltipState, any_view_hover: bool) {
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
                || crate::layout::focus_nav::is_top_layer(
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
                if armed && view_tip_press_dismisses(ctx, tip_id) {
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
    use super::test_harness::{EditTipHost, TipHarness, ViewTipHost};
    use super::*;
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
        use crate::record::target::{ChordRecordTarget, NavChordSlot};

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
        use crate::record::target::ChordRecordTarget;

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

    #[test]
    fn pinned_view_click_outside_dismisses() {
        let action = wait_action(40);
        let pin_at = egui::pos2(280.0, 160.0);
        let mut host = ViewTipHost::pinned(&action, pin_at);

        // Pin-frame press must not dismiss (arm after the first pinned frame).
        let outside = egui::pos2(8.0, 8.0);
        host.frame(TipHarness::pointer(outside, true));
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
        host.frame(TipHarness::pointer(outside, false));
        assert!(
            host.is_pinned(),
            "a release outside must not dismiss the tip"
        );
        host.frame(TipHarness::pointer(outside, true));
        assert!(!host.is_pinned(), "a later press outside dismisses the tip");
        assert!(matches!(host.harness.state, TooltipState::Hidden));
    }

    #[test]
    fn pinned_view_right_click_dismisses() {
        let action = wait_action(40);
        let pin_at = egui::pos2(280.0, 160.0);
        let mut host = ViewTipHost::pinned(&action, pin_at);

        // Pin-frame press must not dismiss (arm after the first pinned frame).
        let outside = egui::pos2(8.0, 8.0);
        host.frame(TipHarness::pointer_button(
            outside,
            egui::PointerButton::Secondary,
            true,
        ));
        assert!(
            host.is_pinned(),
            "a right press on the pin frame must not dismiss"
        );

        host.frame(Vec::new());
        let tip = host.tip_rect();
        assert!(
            !tip.contains(outside),
            "test press {outside:?} landed inside the tip {tip:?}"
        );
        // Release alone must not dismiss — only the press does.
        host.frame(TipHarness::pointer_button(
            outside,
            egui::PointerButton::Secondary,
            false,
        ));
        assert!(
            host.is_pinned(),
            "a right release outside must not dismiss the tip"
        );
        host.frame(TipHarness::pointer_button(
            outside,
            egui::PointerButton::Secondary,
            true,
        ));
        assert!(
            !host.is_pinned(),
            "a later right press outside dismisses the tip"
        );
        assert!(matches!(host.harness.state, TooltipState::Hidden));
    }

    #[test]
    fn pinned_view_right_click_inside_dismisses() {
        let action = wait_action(40);
        let pin_at = egui::pos2(280.0, 160.0);
        let mut host = ViewTipHost::pinned(&action, pin_at);
        host.frame(Vec::new());
        host.frame(Vec::new());
        let inside = host.tip_rect().center();
        assert!(host.tip_rect().contains(inside));
        // Left press inside would drag; right-click press dismisses.
        host.frame(TipHarness::pointer_button(
            inside,
            egui::PointerButton::Secondary,
            true,
        ));
        assert!(!host.is_pinned(), "a right press inside dismisses the tip");
        assert!(matches!(host.harness.state, TooltipState::Hidden));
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

        host.harness
            .state
            .open_edit(&action, egui::pos2(280.0, 160.0));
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
    fn edit_tip_click_outside_ignored_while_a_picker_is_open() {
        let action = wait_action(40);
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), false);
        if let TooltipState::Edit(edit) = &mut host.harness.state {
            edit.picker = ActivePicker::Macro {
                search: String::new(),
                value: String::new(),
                scroll_to_selection: false,
            };
        }
        host.frame(Vec::new());
        host.frame(Vec::new());
        // The picker paints in the page's right panel, outside the tip.
        host.click(egui::pos2(8.0, 8.0));
        assert!(
            host.editing(),
            "a click in the picker panel leaves the editor open"
        );
        assert!(host.harness.state.picker_open());
    }

    #[test]
    fn edit_tip_click_outside_ignored_while_recording_a_key() {
        let action = wait_action(40);
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), false);
        let hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        host.harness.key_record.open(&hotkeys);
        host.frame(Vec::new());
        host.frame(Vec::new());
        host.click(egui::pos2(8.0, 8.0));
        assert!(
            host.editing(),
            "an outside click while a key is being recorded leaves the editor open"
        );
    }
}
