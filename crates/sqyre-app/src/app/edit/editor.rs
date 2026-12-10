//! Editing the macro library and the selected macro's tree: create,
//! duplicate, delete and rename macros; action selection, undo/redo history,
//! the process-local action clipboard, nudge and insert.
//!
//! [`MacroEditor`] borrows the workspace and tree state for one operation.
//! Library edits save as they go and put memory back when the save fails.
//! Hotkey refresh, status text and sounds stay with `SqyreApp`, which acts on
//! what each operation returns.

use crate::app::edit::clipboard;
use crate::app::status_line::OpError;
use crate::app::workspace::Workspace;
use eframe::egui;
use sqyre_domain::{
    Action, ActionId, EntityChange, EntityKind, EntityTarget, InsertSlot, Macro, RefHolder,
};
use sqyre_persist::PersistError;
use sqyre_ui::tree::history::{TreeHistory, TreeHistoryError};
use sqyre_ui::tree::state::TreeState;

pub(crate) struct MacroEditor<'a> {
    pub(crate) workspace: &'a mut Workspace,
    pub(crate) tree: &'a mut TreeState,
}

impl MacroEditor<'_> {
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
        self.record_tree_mutation();
        let mut anchor_slot = slot;
        let mut last_id = None;
        for new_action in new_actions {
            let id = new_action.id;
            self.workspace.library.macros_mut()[idx]
                .root
                .insert_at(parent, anchor_slot, new_action)
                .map_err(|_| OpError::new("Paste", "could not insert action"))?;
            last_id = Some(id);
            anchor_slot = InsertSlot::After(id);
        }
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
        self.record_tree_mutation();
        if self.workspace.library.macros_mut()[idx]
            .root
            .insert_at(parent, slot, action.clone())
            .is_err()
        {
            return false;
        }
        let mut companions = Vec::new();
        if let Some(release) = release {
            let release_id = release.id;
            if self.workspace.library.macros_mut()[idx]
                .root
                .insert_at(parent, InsertSlot::After(new_id), release)
                .is_ok()
            {
                companions.push(release_id);
            }
        }
        self.select_one_action(new_id);
        self.tree
            .tooltip
            .open_edit_new(&action, edit_anchor, companions);
        true
    }

    /// Apply `edit` to the macro list and save. When the save fails, the
    /// list and the macro selection go back to how they were before `edit`.
    fn save_or_restore<T>(
        &mut self,
        op: &'static str,
        edit: impl FnOnce(&mut Workspace) -> T,
    ) -> Result<T, OpError> {
        let library = self.workspace.library.clone();
        let selected = self.workspace.selected_macro;
        let out = edit(self.workspace);
        if let Err(e) = self.workspace.persist_database() {
            self.workspace.library = library;
            self.workspace.selected_macro = selected;
            return Err(OpError::new(op, e));
        }
        Ok(out)
    }

    /// Add `m` under a name no other macro uses, save, and select it.
    /// Returns the name it was saved under.
    pub(crate) fn add_macro(&mut self, op: &'static str, mut m: Macro) -> Result<String, OpError> {
        m.name = sqyre_validate::unique_name(&m.name, |n| {
            sqyre_validate::is_reserved_name(EntityKind::Macro, n)
                || self.workspace.library.macro_name_taken(n, None)
        });
        let name = m.name.clone();
        self.save_or_restore(op, |ws| {
            ws.library.macros_mut().push(m);
            ws.library
                .macros_mut()
                .sort_by(|a, b| sqyre_domain::cmp_display_name(&a.name, &b.name));
        })?;
        self.select_macro_by_name(&name);
        Ok(name)
    }

    /// Replace the broken entry `broken` with `m`, under a name no other
    /// macro or broken entry uses, save, and select it. Returns the name it
    /// was saved under.
    pub(crate) fn repair_broken_macro(
        &mut self,
        broken: &str,
        mut m: Macro,
    ) -> Result<String, OpError> {
        const OP: &str = "Apply YAML";
        if !self.workspace.library.broken().contains_key(broken) {
            return Err(OpError::new(
                OP,
                format!("{broken:?} is no longer in the library"),
            ));
        }
        sqyre_validate::validate_name(EntityKind::Macro, m.name.trim())
            .map_err(|e| OpError::new(OP, e))?;
        m.name = sqyre_validate::unique_name(m.name.trim(), |n| {
            n != broken && self.workspace.library.macro_name_taken(n, None)
        });
        let name = m.name.clone();
        self.save_or_restore(OP, |ws| {
            ws.library.broken_mut().remove(broken);
            ws.library.macros_mut().push(m);
            ws.library
                .macros_mut()
                .sort_by(|a, b| sqyre_domain::cmp_display_name(&a.name, &b.name));
        })?;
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

    /// Delete the macro called `name` and save; its undo history goes only
    /// after the save succeeds. `Ok(false)` when there is no such macro.
    pub(crate) fn delete_macro_named(&mut self, name: &str) -> Result<bool, OpError> {
        if self.workspace.library.broken().contains_key(name) {
            self.save_or_restore("Delete macro", |ws| {
                ws.library.broken_mut().remove(name);
                follow(ws, &EntityChange::Deleted(EntityTarget::Macro(name.into())));
            })?;
            return Ok(true);
        }
        let Some(pos) = self
            .workspace
            .library
            .macros()
            .iter()
            .position(|m| m.name == name)
        else {
            return Ok(false);
        };
        self.save_or_restore("Delete macro", |ws| {
            ws.library.macros_mut().remove(pos);
            follow(ws, &EntityChange::Deleted(EntityTarget::Macro(name.into())));
        })?;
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

    /// Rename the selected macro (see [`rename_in`]) and save; its undo
    /// history follows the new name only after the save succeeds.
    /// Returns the old name; `Ok(None)` when nothing changed.
    pub(crate) fn rename_selected_macro(
        &mut self,
        new_name: &str,
    ) -> Result<Option<String>, OpError> {
        const OP: &str = "Rename macro";
        let Some(idx) = self.workspace.selected_macro_index() else {
            return Ok(None);
        };
        let new_name = new_name.trim();
        let old_name = self.workspace.library.macros()[idx].name.clone();
        if old_name == new_name {
            return Ok(None);
        }
        check_macro_name(self.workspace, idx, new_name).map_err(|e| OpError::new(OP, e))?;
        self.save_or_restore(OP, |ws| rename_in(ws, idx, &old_name, new_name))?;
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
        check_macro_name(self.workspace, idx, &new_name).map_err(|e| OpError::new(OP, e))?;
        sqyre_ui::macro_page::yaml_builder::reconcile_action_uids(
            &self.workspace.library.macros()[idx].root,
            &mut incoming.root,
        );
        incoming.root.id = ActionId::root();
        incoming.init_runtime_variables();
        incoming.name = old_name.clone();
        self.record_tree_mutation();
        let saved = self.save_or_restore(OP, |ws| {
            ws.library.macros_mut()[idx] = incoming;
            if new_name != old_name {
                rename_in(ws, idx, &old_name, &new_name);
            }
        });
        if let Err(e) = saved {
            if let Some(h) = self.tree.histories.get_mut(&old_name) {
                h.pop_last_undo();
            }
            return Err(e);
        }
        if new_name == old_name {
            return Ok(None);
        }
        self.finish_rename(&old_name, &new_name);
        Ok(Some(old_name))
    }

    /// After a saved rename: move the undo history to the new name and
    /// show the renamed macro's meta.
    fn finish_rename(&mut self, old_name: &str, new_name: &str) {
        if let Some(h) = self.tree.histories.remove(old_name) {
            self.tree.histories.insert(new_name.to_string(), h);
        }
        let i = self.workspace.selected_macro;
        self.workspace
            .macro_meta
            .sync_selection(i, &self.workspace.library.macros()[i]);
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

/// `name` may be given to the macro at `idx`: a valid macro name
/// ([`sqyre_validate::validate_name`]) no other macro has.
fn check_macro_name(ws: &Workspace, idx: usize, name: &str) -> Result<(), PersistError> {
    sqyre_validate::validate_name(EntityKind::Macro, name)?;
    if ws.library.macro_name_taken(name, Some(idx)) {
        return Err(PersistError::EntityExists {
            kind: EntityKind::Macro,
            name: name.to_string(),
        });
    }
    Ok(())
}

/// Hand `change` to every reference holder in the library: each macro
/// (Run Macro) and the catalog (the overlay buttons named after a macro).
fn follow(ws: &mut Workspace, change: &EntityChange) {
    for m in ws.library.macros_mut() {
        m.follow(change);
    }
    ws.library.catalog_mut().follow(change);
}

/// Rename the macro at `idx` from `old` to `new` with what follows its
/// name: Run Macro refs in every macro and the overlay buttons named after
/// it. Re-sorts the list and keeps the macro selected.
fn rename_in(ws: &mut Workspace, idx: usize, old: &str, new: &str) {
    ws.library.macros_mut()[idx].name = new.to_string();
    follow(
        ws,
        &EntityChange::Renamed {
            target: EntityTarget::Macro(old.into()),
            new_name: new.into(),
        },
    );
    ws.library
        .macros_mut()
        .sort_by(|a, b| sqyre_domain::cmp_display_name(&a.name, &b.name));
    if let Some(i) = ws.library.macros().iter().position(|m| m.name == new) {
        ws.selected_macro = i;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{root_loop, Action, ActionType, Macro};
    use sqyre_persist::{Database, Library, ProgramCatalog};

    fn workspace(macros: Vec<Macro>) -> Workspace {
        Workspace {
            db: Database::default(),
            library: Library::new(macros, Default::default(), ProgramCatalog::default()),
            selected_macro: 0,
            load_error: None,
            platform_warning: None,
            save_error: None,
            macro_meta: Default::default(),
            hotkey_tag_filters: Vec::new(),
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
    fn nudge_moves_the_selection_and_reports_no_change_at_the_edge() {
        let wait = Action::blank(ActionType::Wait);
        let click = Action::blank(ActionType::Click);
        let click_id = click.id;
        let mut ws = workspace(vec![macro_with(vec![wait, click])]);
        let mut tree = TreeState::default();
        let mut ed = MacroEditor {
            workspace: &mut ws,
            tree: &mut tree,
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
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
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
                ed.rename_selected_macro("renamed").map(drop),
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
            assert!(ed.workspace.save_error.is_some());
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
            };
            ed.record_tree_mutation();
            assert_eq!(ed.rename_selected_macro("z").unwrap().as_deref(), Some("m"));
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
            ws.library.catalog_mut().create_program("Game").unwrap();
            ws.library
                .catalog_mut()
                .upsert_entity("Game", sqyre_persist::OverlayButtonConfig::new("m", ""))
                .unwrap();
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
            };
            ed.rename_selected_macro("z").unwrap();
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
            };
            let hub = sqyre_domain::QUICK_ACCESS_HUB_NAME;
            let name = ed
                .add_macro("Import", Macro::new(hub, 0, Vec::new()))
                .unwrap();
            assert_eq!(name, format!("{hub} 2"));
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
        ws.library.catalog_mut().create_program("Game").unwrap();
        ws.library
            .catalog_mut()
            .upsert_entity("Game", sqyre_persist::OverlayButtonConfig::new("m", ""))
            .unwrap();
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
            };
            for name in ["x", sqyre_domain::QUICK_ACCESS_HUB_NAME] {
                assert!(ed.rename_selected_macro(name).is_err(), "{name}");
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
            ws.library.broken_mut().insert(
                "b".into(),
                sqyre_persist::BrokenMacro {
                    yaml: serde_yaml::Value::Null,
                    error: "bad".into(),
                },
            );
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
            };
            assert!(ed.rename_selected_macro("b").is_err());
            let saved = ed.add_macro("Create macro", Macro::new("b", 0, Vec::new()));
            assert_eq!(saved.unwrap(), "b 2");
            assert!(ed.workspace.library.broken().contains_key("b"));
        });
    }

    fn with_broken(ws: &mut Workspace, name: &str) {
        ws.library.broken_mut().insert(
            name.into(),
            sqyre_persist::BrokenMacro {
                yaml: serde_yaml::Value::Null,
                error: "bad".into(),
            },
        );
    }

    /// Applying YAML to a broken entry replaces it with the macro and
    /// selects it; deleting a broken entry removes it.
    #[test]
    fn repair_replaces_a_broken_entry_and_delete_removes_one() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut ws = workspace(vec![macro_with(Vec::new())]);
            with_broken(&mut ws, "b");
            with_broken(&mut ws, "c");
            let mut tree = TreeState::default();
            let mut ed = MacroEditor {
                workspace: &mut ws,
                tree: &mut tree,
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

            assert!(ed.delete_macro_named("c").unwrap());
            assert!(ed.workspace.library.broken().is_empty());
            let saved = sqyre_persist::Database::load_default().unwrap();
            assert!(saved.broken.is_empty());
            assert!(saved.macros.contains_key("b") && saved.macros.contains_key("c 2"));
        });
    }
}
