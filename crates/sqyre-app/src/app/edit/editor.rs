//! Editing the macro library and the selected macro's tree: create,
//! duplicate, delete and rename macros; action selection, undo/redo history,
//! the process-local action clipboard, nudge and insert.
//!
//! [`MacroEditor`] borrows the workspace and tree state for one operation.
//! Library edits go through one `Library::commit` each, so a refused or
//! unsaved edit changes nothing.
//! Hotkey refresh, status text and sounds stay with `SqyreApp`, which acts on
//! what each operation returns.

use crate::app::edit::clipboard;
use crate::app::status_line::OpError;
use crate::app::workspace::Workspace;
use eframe::egui;
use sqyre_domain::{Action, ActionId, EntityKind, EntityTarget, InsertSlot, Macro};
use sqyre_persist::{ChangeReport, EntityOp, EntityValue, LiveHolders};
use sqyre_ui::tree::history::{TreeHistory, TreeHistoryError};
use sqyre_ui::tree::state::TreeState;

pub(crate) struct MacroEditor<'a> {
    pub(crate) workspace: &'a mut Workspace,
    pub(crate) tree: &'a mut TreeState,
    /// `RuntimePrefs::hotkey_tag_filters`; program and macro renames follow
    /// into it.
    pub(crate) hotkey_tag_filters: &'a mut Vec<String>,
}

impl MacroEditor<'_> {
    /// Commit `ops` through the workspace, the hotkey tag filters following.
    fn commit(&mut self, ops: &[EntityOp]) -> Result<ChangeReport, sqyre_persist::PersistError> {
        self.workspace.commit(
            ops,
            LiveHolders {
                hotkey_tag_filters: self.hotkey_tag_filters,
            },
        )
    }

    pub(crate) fn selected_action_id(&self) -> Option<ActionId> {
        self.tree.selected_actions.last().copied()
    }

    pub(crate) fn set_selected_actions(&mut self, ids: Vec<ActionId>) {
        self.tree.selected_actions = ids;
    }

    pub(crate) fn clear_selected_actions(&mut self) {
        self.tree.selected_actions.clear();
    }

    pub(crate) fn select_one_action(&mut self, id: ActionId) {
        self.tree.selected_actions = vec![id];
    }

    /// Select the macro called `name` (no-op when there is none).
    pub(crate) fn select_macro_by_name(&mut self, name: &str) {
        if let Some(i) = self
            .workspace
            .library
            .macros()
            .iter()
            .position(|m| m.name == name)
        {
            self.workspace.selected_macro = i;
            self.clear_selected_actions();
            self.tree.tooltip.cancel();
            self.workspace
                .macro_meta
                .sync_selection(i, &self.workspace.library.macros()[i]);
        }
    }

    /// Undo a rejected edit's optimistic tree and history changes.
    fn restore_tree_mutation(
        &mut self,
        idx: usize,
        original_root: Action,
        history_name: String,
        history_before: Option<TreeHistory>,
    ) {
        self.workspace.library.macros_mut()[idx].root = original_root;
        match history_before {
            Some(history) => {
                self.tree.histories.insert(history_name, history);
            }
            None => {
                self.tree.histories.remove(&history_name);
            }
        }
        self.tree.invalidate_paint_cache();
    }

    /// Snapshot the selected macro onto its undo history before an edit.
    pub(crate) fn record_tree_mutation(&mut self) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let selected = self.tree.selected_actions.clone();
        let name = self.workspace.library.macros()[idx].name.clone();
        let Ok(snap) = TreeHistory::take_snapshot(&self.workspace.library.macros()[idx], selected)
        else {
            return;
        };
        self.tree
            .histories
            .entry(name)
            .or_default()
            .push_snapshot(snap);
        self.tree.invalidate_paint_cache();
    }

    /// Apply one undo (`undo`) or redo step to the selected macro in memory.
    /// `Ok(false)` when no macro is selected.
    pub(crate) fn step_history(&mut self, undo: bool) -> Result<bool, TreeHistoryError> {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(false);
        };
        let name = self.workspace.library.macros()[idx].name.clone();
        let mut selected = self.tree.selected_actions.clone();
        let mut history = self.tree.histories.remove(&name).unwrap_or_default();
        let result = if undo {
            history.undo(&mut self.workspace.library.macros_mut()[idx], &mut selected)
        } else {
            history.redo(&mut self.workspace.library.macros_mut()[idx], &mut selected)
        };
        self.tree.histories.insert(name.clone(), history);
        result?;
        // History may have restored a rename: move the history to the new key.
        let restored = self.workspace.library.macros()[idx].name.clone();
        if restored != name {
            if let Some(h) = self.tree.histories.remove(&name) {
                self.tree.histories.insert(restored.clone(), h);
            }
            self.workspace
                .library
                .macros_mut()
                .sort_by(|a, b| sqyre_domain::cmp_display_name(&a.name, &b.name));
            self.select_macro_by_name(&restored);
        }
        self.set_selected_actions(selected);
        self.tree.tooltip.cancel();
        self.tree.invalidate_paint_cache();
        Ok(true)
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.selected_history().is_some_and(|h| h.can_undo())
    }

    pub(crate) fn can_redo(&self) -> bool {
        self.selected_history().is_some_and(|h| h.can_redo())
    }

    fn selected_history(&self) -> Option<&TreeHistory> {
        let idx = self.workspace.selected_macro_index()?;
        self.tree
            .histories
            .get(&self.workspace.library.macros()[idx].name)
    }

    /// Shift selected actions one slot among siblings (`up` = Alt+Up).
    /// `true` when the tree changed.
    pub(crate) fn nudge_selection(&mut self, up: bool) -> bool {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return false;
        };
        let selected = self.tree.selected_actions.clone();
        if self.workspace.library.macros()[idx]
            .root
            .sibling_nudge_plan(&selected, up)
            .is_none()
        {
            return false;
        }
        self.record_tree_mutation();
        self.workspace.library.macros_mut()[idx]
            .root
            .nudge_siblings(&selected, up)
    }

    /// The selected non-root action, when one exists in the selected macro.
    fn selected_action(&self) -> Option<&Action> {
        let idx = self.workspace.selected_macro_index()?;
        let aid = self.selected_action_id().filter(|a| !a.is_root())?;
        self.workspace.library.macros()[idx].root.find_by_id(aid)
    }

    pub(crate) fn can_copy_selection(&self) -> bool {
        self.selected_action().is_some()
    }

    pub(crate) fn can_paste_clipboard(&self) -> bool {
        self.tree.clipboard.as_ref().is_some_and(|c| !c.is_empty())
            && !self.workspace.library.macros().is_empty()
    }

    /// Copy the selected action. `Ok(false)` when nothing is selected.
    pub(crate) fn copy_selection(&mut self, ctx: &egui::Context) -> Result<bool, OpError> {
        let Some(action) = self.selected_action() else {
            return Ok(false);
        };
        let map = sqyre_serialize::action_to_map(action).map_err(|e| OpError::new("Copy", e))?;
        // Round-trip through the same nest-depth/type-key decode gates paste
        // uses, so a corrupt map can never land in the clipboard.
        sqyre_serialize::action_from_map(&map).map_err(|e| OpError::new("Copy", e))?;
        self.tree.clipboard = Some(vec![map]);
        // egui-winit only emits Event::Paste when the OS clipboard is non-empty.
        // Action data stays process-local; this sentinel just unblocks Ctrl+V.
        ctx.copy_text(String::from("sqyre-action"));
        Ok(true)
    }

    /// Set the clipboard to a list of action maps (macro record Copy).
    /// `Ok(false)` when `maps` is empty.
    pub(crate) fn set_action_clipboard(
        &mut self,
        ctx: &egui::Context,
        maps: Vec<serde_yaml::Mapping>,
        yaml_preview: &str,
    ) -> Result<bool, OpError> {
        if maps.is_empty() {
            return Ok(false);
        }
        for map in &maps {
            sqyre_serialize::action_from_map(map).map_err(|e| OpError::new("Copy", e))?;
        }
        self.tree.clipboard = Some(maps);
        // Prefer human-readable YAML so the OS clipboard is useful; paste still
        // uses the process-local maps.
        if yaml_preview.is_empty() {
            ctx.copy_text(String::from("sqyre-action"));
        } else {
            ctx.copy_text(yaml_preview.to_string());
        }
        Ok(true)
    }

    /// Insert the clipboard below the selection and select the last pasted
    /// action. `Ok(false)` when there is no macro or nothing to paste.
    pub(crate) fn paste_clipboard(&mut self) -> Result<bool, OpError> {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(false);
        };
        let Some(clip) = self.tree.clipboard.clone().filter(|c| !c.is_empty()) else {
            return Ok(false);
        };
        let mut new_actions = Vec::with_capacity(clip.len());
        for map in &clip {
            let new_action =
                sqyre_serialize::action_from_map(map).map_err(|e| OpError::new("Paste", e))?;
            sqyre_validate::validate_action_tree_persist(
                &new_action,
                Some(&self.workspace.library.macros()[idx]),
            )
            .map_err(|e| OpError::new("Paste", e))?;
            new_actions.push(new_action);
        }
        let Some((parent, slot)) = clipboard::insert_location_below_selection(
            &self.workspace.library.macros()[idx].root,
            self.selected_action_id(),
        ) else {
            return Err(OpError::new("Paste", "no valid insert location"));
        };
        let original_root = self.workspace.library.macros()[idx].root.clone();
        let history_name = self.workspace.library.macros()[idx].name.clone();
        let history_before = self.tree.histories.get(&history_name).cloned();
        self.record_tree_mutation();
        let insertion = (|| -> Result<Option<ActionId>, OpError> {
            let mut anchor_slot = slot;
            let mut last_id = None;
            for new_action in new_actions {
                let id = new_action.id;
                self.workspace.library.macros_mut()[idx]
                    .root
                    .insert_at(parent, anchor_slot, new_action)
                    .map_err(|e| OpError::new("Paste", e))?;
                last_id = Some(id);
                anchor_slot = InsertSlot::After(id);
            }
            Ok(last_id)
        })();
        let last_id = match insertion {
            Ok(last_id) => last_id,
            Err(err) => {
                self.restore_tree_mutation(idx, original_root, history_name, history_before);
                return Err(err);
            }
        };
        if let Some(id) = last_id {
            self.select_one_action(id);
        }
        self.tree.tooltip.cancel();
        Ok(true)
    }

    /// Insert a blank action below the current selection and open a
    /// provisional edit tip: Cancel removes it again, Save persists it.
    ///
    /// Key/click actions inserted as [`sqyre_domain::PressState::Down`] also
    /// get a matching `Up` sibling right below (discarded together on Cancel).
    pub(crate) fn insert_blank_action(&mut self, action: Action, edit_anchor: egui::Pos2) -> bool {
        let new_id = action.id;
        let Some(idx) = self.workspace.selected_macro_index() else {
            return false;
        };
        let Some((parent, slot)) = clipboard::insert_location_below_selection(
            &self.workspace.library.macros()[idx].root,
            self.selected_action_id(),
        ) else {
            return false;
        };
        let release = action.matching_release();
        let original_root = self.workspace.library.macros()[idx].root.clone();
        let history_name = self.workspace.library.macros()[idx].name.clone();
        let history_before = self.tree.histories.get(&history_name).cloned();
        self.record_tree_mutation();
        if self.workspace.library.macros_mut()[idx]
            .root
            .insert_at(parent, slot, action.clone())
            .is_err()
        {
            self.restore_tree_mutation(idx, original_root, history_name, history_before);
            return false;
        }
        let mut companions = Vec::new();
        if let Some(release) = release {
            let release_id = release.id;
            if self.workspace.library.macros_mut()[idx]
                .root
                .insert_at(parent, InsertSlot::After(new_id), release)
                .is_err()
            {
                self.restore_tree_mutation(idx, original_root, history_name, history_before);
                return false;
            }
            companions.push(release_id);
        }
        self.select_one_action(new_id);
        self.tree
            .tooltip
            .open_edit_new(&action, edit_anchor, companions);
        true
    }

    /// Add `m` under its name, or the next free one ("New Macro" when it is
    /// blank), save, and select it. Returns the name it was saved under.
    pub(crate) fn add_macro(&mut self, op: &'static str, m: Macro) -> Result<String, OpError> {
        let report = self
            .commit(&[EntityOp::Create {
                kind: EntityKind::Macro,
                owner: None,
                preferred: m.name.clone(),
                value: Some(EntityValue::Macro(Box::new(m))),
            }])
            .map_err(|e| OpError::new(op, e))?;
        let name = report
            .created
            .first()
            .map(|t| t.name().to_string())
            .unwrap_or_default();
        self.select_macro_by_name(&name);
        Ok(name)
    }

    /// Replace the broken entry `broken` with `m`, under `m`'s name or the
    /// next one no other macro or broken entry uses, save, and select it.
    /// References to the entry follow its new name. Returns the name it was
    /// saved under.
    pub(crate) fn repair_broken_macro(
        &mut self,
        broken: &str,
        m: Macro,
    ) -> Result<String, OpError> {
        const OP: &str = "Apply YAML";
        let name = sqyre_validate::unique_name(m.name.trim(), |n| {
            n != broken && self.workspace.library.macro_name_taken(n, None)
        });
        let target = EntityTarget::Macro(broken.to_string());
        self.commit(&[
            EntityOp::Update {
                target: target.clone(),
                value: EntityValue::Macro(Box::new(m)),
            },
            EntityOp::Rename {
                target,
                new_name: name.clone(),
                replace: None,
            },
        ])
        .map_err(|e| OpError::new(OP, e))?;
        self.select_macro_by_name(&name);
        Ok(name)
    }

    /// Save a copy of the selected macro (without its hotkey, so the copy
    /// doesn't steal the chord) and select it. `Ok(None)` when no macro is
    /// selected.
    pub(crate) fn duplicate_selected_macro(&mut self) -> Result<Option<String>, OpError> {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(None);
        };
        let mut dup = self.workspace.library.macros()[idx].clone();
        dup.name = format!("{} copy", dup.name);
        dup.hotkey.clear();
        self.add_macro("Duplicate macro", dup).map(Some)
    }

    /// Delete the macro (or broken entry) called `name` and save; its undo
    /// history goes only after the save succeeds. `Ok(false)` when there is
    /// no such macro.
    pub(crate) fn delete_macro_named(&mut self, name: &str) -> Result<bool, OpError> {
        if !self.workspace.library.macro_name_taken(name, None) {
            return Ok(false);
        }
        let was_broken = self.workspace.library.broken().contains_key(name);
        self.commit(&[EntityOp::Delete {
            target: EntityTarget::Macro(name.to_string()),
        }])
        .map_err(|e| OpError::new("Delete macro", e))?;
        if was_broken {
            return Ok(true);
        }
        self.tree.histories.remove(name);
        self.clear_selected_actions();
        self.tree.tooltip.cancel();
        if let Some(i) = self.workspace.selected_macro_index() {
            self.workspace.selected_macro = i;
            self.workspace
                .macro_meta
                .sync_selection(i, &self.workspace.library.macros()[i]);
        } else {
            self.workspace.selected_macro = 0;
        }
        Ok(true)
    }

    /// Rename the selected macro and save: Run Macro refs and the overlay
    /// buttons named after it follow, and so does its undo history once the
    /// save succeeds. Returns the old name; `Ok(None)` when nothing changed.
    /// Rename the selected macro; a macro already holding `new_name` is
    /// replaced as `replace` says (`None` refuses the rename).
    pub(crate) fn rename_selected_macro(
        &mut self,
        new_name: &str,
        replace: Option<sqyre_persist::Replace>,
    ) -> Result<Option<String>, OpError> {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(None);
        };
        let new_name = new_name.trim();
        let old_name = self.workspace.library.macros()[idx].name.clone();
        if old_name == new_name {
            return Ok(None);
        }
        self.commit(&[EntityOp::Rename {
            target: EntityTarget::Macro(old_name.clone()),
            new_name: new_name.to_string(),
            replace,
        }])
        .map_err(|e| OpError::new("Rename macro", e))?;
        self.finish_rename(&old_name, new_name);
        Ok(Some(old_name))
    }

    /// Replace the selected macro with `incoming` (the YAML Macro Builder's
    /// Apply) and save, as one undo step. Action ids that survive keep
    /// their identity. A different name is a rename, done as
    /// [`Self::rename_selected_macro`] does it. Returns the old name when
    /// the macro was renamed.
    pub(crate) fn replace_selected_macro(
        &mut self,
        mut incoming: Macro,
    ) -> Result<Option<String>, OpError> {
        const OP: &str = "Apply YAML macro";
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(None);
        };
        let old_name = self.workspace.library.macros()[idx].name.clone();
        let new_name = incoming.name.trim().to_string();
        sqyre_ui::macro_page::yaml_builder::reconcile_action_uids(
            &self.workspace.library.macros()[idx].root,
            &mut incoming.root,
        );
        incoming.root.id = ActionId::root();
        incoming.init_runtime_variables();
        let target = EntityTarget::Macro(old_name.clone());
        let mut ops = vec![EntityOp::Update {
            target: target.clone(),
            value: EntityValue::Macro(Box::new(incoming)),
        }];
        if new_name != old_name {
            ops.push(EntityOp::Rename {
                target,
                new_name: new_name.clone(),
                replace: None,
            });
        }
        self.record_tree_mutation();
        if let Err(e) = self.commit(&ops) {
            if let Some(h) = self.tree.histories.get_mut(&old_name) {
                h.pop_last_undo();
            }
            return Err(OpError::new(OP, e));
        }
        if new_name == old_name {
            return Ok(None);
        }
        self.finish_rename(&old_name, &new_name);
        Ok(Some(old_name))
    }

    /// After a saved rename: move the undo history to the new name, keep
    /// the renamed macro selected (the list re-sorted) and show its meta.
    fn finish_rename(&mut self, old_name: &str, new_name: &str) {
        if let Some(h) = self.tree.histories.remove(old_name) {
            self.tree.histories.insert(new_name.to_string(), h);
        }
        let macros = self.workspace.library.macros();
        if let Some(i) = macros.iter().position(|m| m.name == new_name) {
            self.workspace.selected_macro = i;
            self.workspace.macro_meta.sync_selection(i, &macros[i]);
        }
    }

    /// Copy the selected action, then remove it. Returns the removed id;
    /// `Ok(None)` when nothing is selected.
    pub(crate) fn cut_selection(
        &mut self,
        ctx: &egui::Context,
    ) -> Result<Option<ActionId>, OpError> {
        if !self.copy_selection(ctx)? {
            return Ok(None);
        }
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(None);
        };
        let Some(aid) = self.selected_action_id().filter(|a| !a.is_root()) else {
            return Ok(None);
        };
        self.record_tree_mutation();
        let _ = self.workspace.library.macros_mut()[idx]
            .root
            .remove_by_id(aid);
        self.clear_selected_actions();
        self.tree.tooltip.cancel();
        Ok(Some(aid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{root_loop, Action, ActionType, Macro};
    use sqyre_persist::{Library, LibraryHandle, ProgramCatalog, Saves};

    fn workspace(macros: Vec<Macro>) -> Workspace {
        Workspace {
            library: LibraryHandle::writable(
                Library::new(macros, Default::default(), ProgramCatalog::default()),
                Saves::Never,
            ),
            selected_macro: 0,
            platform_warning: None,
            macro_meta: Default::default(),
        }
    }

    fn macro_with(children: Vec<Action>) -> Macro {
        let mut m = Macro::new("m", 0, Vec::new());
        m.root = root_loop(children);
        m
    }

    fn child_types(ws: &Workspace) -> Vec<ActionType> {
        ws.library.macros()[0]
            .root
            .children()
            .iter()
            .map(Action::action_type)
            .collect()
    }

    #[test]
    fn cut_then_paste_restores_the_action_and_undo_reverts_the_paste() {
        let wait = Action::blank(ActionType::Wait);
        let click = Action::blank(ActionType::Click);
        let wait_id = wait.id;
        let mut ws = workspace(vec![macro_with(vec![wait, click])]);
        let mut tree = TreeState::default();
        let ctx = egui::Context::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
            hotkey_tag_filters: &mut Vec::new(),
        };
        ed.select_one_action(wait_id);
        assert_eq!(ed.cut_selection(&ctx).unwrap(), Some(wait_id));
        assert!(ed.can_paste_clipboard());
        assert!(ed.paste_clipboard().unwrap());
        assert_eq!(
            child_types(ed.workspace),
            [ActionType::Click, ActionType::Wait]
        );
        assert!(ed.can_undo());
        assert!(ed.step_history(true).unwrap());
        assert_eq!(child_types(ed.workspace), [ActionType::Click]);
        assert!(ed.can_redo());
    }

    #[test]
    fn insert_rejects_misplaced_navigate_key_without_changing_tree_or_history() {
        let key = Action::blank(ActionType::NavigateKey);
        let mut ws = workspace(vec![macro_with(vec![])]);
        let original_root = ws.library.macros()[0].root.clone();
        let mut tree = TreeState::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
            hotkey_tag_filters: &mut Vec::new(),
        };

        assert!(!ed.insert_blank_action(key, egui::Pos2::ZERO));
        assert_eq!(ed.workspace.library.macros()[0].root, original_root);
        assert!(!ed.can_undo());
    }

    #[test]
    fn paste_rejects_misplaced_navigate_key_without_changing_tree_or_history() {
        let mut key = Action::blank(ActionType::NavigateKey);
        if let sqyre_domain::ActionKind::NavigateKey { chord, .. } = &mut key.kind {
            *chord = vec![sqyre_domain::Key::F1];
        }
        let key_map = sqyre_serialize::action_to_map(&key).expect("serialize key");
        let mut ws = workspace(vec![macro_with(vec![])]);
        let original_root = ws.library.macros()[0].root.clone();
        let mut tree = TreeState::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
            hotkey_tag_filters: &mut Vec::new(),
        };
        ed.tree.clipboard = Some(vec![key_map]);

        let err = ed.paste_clipboard().unwrap_err();
        assert!(
            err.to_string().contains("cannot go under"),
            "placement cause is shown: {err}"
        );
        assert_eq!(ed.workspace.library.macros()[0].root, original_root);
        assert!(!ed.can_undo());
    }

    #[test]
    fn nudge_moves_the_selection_and_reports_no_change_at_the_edge() {
        let wait = Action::blank(ActionType::Wait);
        let click = Action::blank(ActionType::Click);
        let click_id = click.id;
        let mut ws = workspace(vec![macro_with(vec![wait, click])]);
        let mut tree = TreeState::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
            hotkey_tag_filters: &mut Vec::new(),
        };
        ed.select_one_action(click_id);
        assert!(ed.nudge_selection(true));
        assert_eq!(
            child_types(ed.workspace),
            [ActionType::Click, ActionType::Wait]
        );
        assert!(!ed.nudge_selection(true));
    }

    #[test]
    fn copy_with_nothing_selected_is_a_no_op() {
        let mut ws = workspace(vec![macro_with(vec![Action::blank(ActionType::Wait)])]);
        let mut tree = TreeState::default();
        let ctx = egui::Context::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
            hotkey_tag_filters: &mut Vec::new(),
        };
        assert!(!ed.copy_selection(&ctx).unwrap());
        assert!(!ed.paste_clipboard().unwrap());
    }

    /// Every library edit puts the macro list, selection and undo history
    /// back when the save fails, and names itself in the error.
    #[test]
    #[cfg(unix)]
    fn library_edits_roll_back_when_the_save_fails() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(vec![Macro::new("a", 0, Vec::new()), macro_with(Vec::new())]);
            ws.library.writer().unwrap().set_saves(Saves::ToDataFolder);
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            ed.workspace.persist_database().expect("initial save");
            ed.select_macro_by_name("m");
            ed.record_tree_mutation();
            let set_mode = |mode| {
                std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode))
                    .unwrap();
            };
            set_mode(0o555);

            let failures = [
                ed.add_macro("Create macro", Macro::new("new", 0, Vec::new()))
                    .map(drop),
                ed.duplicate_selected_macro().map(drop),
                ed.delete_macro_named("m").map(drop),
                ed.rename_selected_macro("renamed", None).map(drop),
            ];
            set_mode(0o755);

            let ops: Vec<String> = failures
                .into_iter()
                .map(|r| r.unwrap_err().to_string())
                .collect();
            for (msg, op) in ops.iter().zip([
                "Create macro",
                "Duplicate macro",
                "Delete macro",
                "Rename macro",
            ]) {
                assert!(msg.starts_with(&format!("{op} failed:")), "{msg}");
            }
            let names: Vec<_> = ed
                .workspace
                .library
                .macros()
                .iter()
                .map(|m| m.name.as_str())
                .collect();
            assert_eq!(names, ["a", "m"]);
            assert_eq!(ed.workspace.selected_macro, 1);
            assert!(ed.can_undo(), "history stays under the old name");
            assert!(ed.workspace.library.save_error().is_some());
        });
    }

    #[test]
    fn rename_and_delete_carry_the_undo_history_with_the_macro() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(vec![macro_with(Vec::new())]);
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            ed.record_tree_mutation();
            assert_eq!(
                ed.rename_selected_macro("z", None).unwrap().as_deref(),
                Some("m")
            );
            assert!(ed.can_undo());
            assert!(!ed.tree.histories.contains_key("m"));
            assert!(ed.delete_macro_named("z").unwrap());
            assert!(ed.tree.histories.is_empty());
            assert!(ed.workspace.library.macros().is_empty());
        });
    }

    #[test]
    fn rename_and_delete_carry_the_macros_overlay_buttons() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(vec![macro_with(Vec::new())]);
            ws.commit_for_tests(&[sqyre_persist::EntityOp::create_program("Game")]);
            ws.commit_for_tests(&[sqyre_persist::EntityOp::create_in(
                "Game",
                sqyre_persist::OverlayButtonConfig::new("m", ""),
            )]);
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            ed.rename_selected_macro("z", None).unwrap();
            assert!(ed
                .workspace
                .library
                .catalog()
                .overlay_button("Game~z")
                .is_some());
            assert!(ed
                .workspace
                .library
                .catalog()
                .overlay_button("Game~m")
                .is_none());
            ed.delete_macro_named("z").unwrap();
            assert_eq!(ed.workspace.library.catalog().overlay_buttons().count(), 0);
        });
    }

    #[test]
    fn deleting_a_macro_clears_the_run_macro_actions_that_call_it() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = library_with_caller();
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            assert!(ed.delete_macro_named("m").unwrap());
            assert_eq!(run_target(ed.workspace, "x"), "", "Run Macro is cleared");
            assert_eq!(ed.workspace.library.catalog().overlay_buttons().count(), 0);
        });
    }

    #[test]
    fn added_macros_skip_the_hub_name() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(Vec::new());
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            let hub = sqyre_domain::QUICK_ACCESS_HUB_NAME;
            let name = ed
                .add_macro("Import", Macro::new(hub, 0, Vec::new()))
                .unwrap();
            assert_eq!(name, format!("{hub} 2"));
        });
    }

    #[test]
    fn a_new_macro_is_named_new_macro() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(Vec::new());
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            let mut add = || {
                ed.add_macro("Create macro", Macro::new("", 0, Vec::new()))
                    .unwrap()
            };
            assert_eq!(add(), "New Macro");
            assert_eq!(add(), "New Macro 2");
        });
    }

    /// Library of "m" (selected) and "x", whose only action runs "m"; "m"
    /// has an overlay button in "Game".
    fn library_with_caller() -> Workspace {
        let mut caller = Macro::new("x", 0, Vec::new());
        caller.root = root_loop(vec![Action::new(sqyre_domain::ActionKind::RunMacro {
            macro_name: "m".into(),
        })]);
        let mut ws = workspace(vec![macro_with(Vec::new()), caller]);
        ws.commit_for_tests(&[sqyre_persist::EntityOp::create_program("Game")]);
        ws.commit_for_tests(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::OverlayButtonConfig::new("m", ""),
        )]);
        ws
    }

    fn run_target(ws: &Workspace, name: &str) -> String {
        let m = ws.library.macros().iter().find(|m| m.name == name).unwrap();
        match &m.root.children()[0].kind {
            sqyre_domain::ActionKind::RunMacro { macro_name } => macro_name.clone(),
            other => panic!("not Run Macro: {other:?}"),
        }
    }

    #[test]
    fn yaml_apply_renames_like_the_name_field() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = library_with_caller();
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            let mut incoming = macro_with(Vec::new());
            incoming.name = "z".into();
            assert_eq!(
                ed.replace_selected_macro(incoming).unwrap().as_deref(),
                Some("m")
            );
            assert_eq!(run_target(ed.workspace, "x"), "z", "Run Macro refs follow");
            assert!(ed
                .workspace
                .library
                .catalog()
                .overlay_button("Game~z")
                .is_some());
            assert_eq!(
                ed.workspace.library.macros()[ed.workspace.selected_macro].name,
                "z"
            );
            assert!(
                ed.can_undo(),
                "the apply is one undo step under the new name"
            );
        });
    }

    #[test]
    fn rename_and_yaml_apply_reject_a_taken_or_reserved_name() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = library_with_caller();
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            for name in ["x", sqyre_domain::QUICK_ACCESS_HUB_NAME] {
                assert!(ed.rename_selected_macro(name, None).is_err(), "{name}");
                let mut incoming = macro_with(Vec::new());
                incoming.name = name.into();
                assert!(ed.replace_selected_macro(incoming).is_err(), "{name}");
            }
            assert_eq!(run_target(ed.workspace, "x"), "m");
            assert!(!ed.can_undo(), "a rejected apply leaves no undo step");
        });
    }

    /// A broken entry's name is taken: a new macro takes the next free
    /// name, and saving keeps the broken entry.
    #[test]
    fn broken_entry_names_are_taken() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(vec![macro_with(Vec::new())]);
            with_broken(&mut ws, "b");
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            assert!(ed.rename_selected_macro("b", None).is_err());
            let saved = ed.add_macro("Create macro", Macro::new("b", 0, Vec::new()));
            assert_eq!(saved.unwrap(), "b 2");
            assert!(ed.workspace.library.broken().contains_key("b"));
        });
    }

    /// Add a broken entry `name`; the library then saves to the data folder
    /// (callers run under a temporary one).
    fn with_broken(ws: &mut Workspace, name: &str) {
        let mut broken = ws.library.broken().clone();
        broken.insert(
            name.into(),
            sqyre_persist::BrokenEntry {
                key: serde_yaml::Value::String(name.into()),
                yaml: serde_yaml::Value::Null,
                error: "bad".into(),
            },
        );
        ws.library = LibraryHandle::writable(
            sqyre_persist::Library::new(
                ws.library.macros().to_vec(),
                broken,
                ws.library.catalog().clone(),
            ),
            Saves::ToDataFolder,
        );
    }

    /// Applying YAML to a broken entry replaces it with the macro and
    /// selects it; deleting a broken entry removes it.
    #[test]
    fn repair_replaces_a_broken_entry_and_delete_removes_one() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut caller = Macro::new("x", 0, Vec::new());
            caller.root = root_loop(vec![Action::new(sqyre_domain::ActionKind::RunMacro {
                macro_name: "b2".into(),
            })]);
            let mut ws = workspace(vec![macro_with(Vec::new()), caller]);
            with_broken(&mut ws, "b");
            with_broken(&mut ws, "c");
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
                hotkey_tag_filters: &mut Vec::new(),
            };
            let saved = ed.repair_broken_macro("b", Macro::new("b", 0, Vec::new()));
            assert_eq!(saved.unwrap(), "b");
            assert!(!ed.workspace.library.broken().contains_key("b"));
            let idx = ed.workspace.selected_macro_index().unwrap();
            assert_eq!(ed.workspace.library.macros()[idx].name, "b");
            // A repair may not take another entry's name.
            with_broken(ed.workspace, "b2");
            let saved = ed.repair_broken_macro("b2", Macro::new("c", 0, Vec::new()));
            assert_eq!(saved.unwrap(), "c 2");
            assert_eq!(run_target(ed.workspace, "x"), "c 2", "callers follow");

            assert!(ed.delete_macro_named("c").unwrap());
            assert!(ed.workspace.library.broken().is_empty());
            let saved = Library::load_default().unwrap();
            assert!(saved.broken().is_empty());
            let names: Vec<_> = saved.macros().iter().map(|m| m.name.as_str()).collect();
            assert!(names.contains(&"b") && names.contains(&"c 2"), "{names:?}");
        });
    }
}
