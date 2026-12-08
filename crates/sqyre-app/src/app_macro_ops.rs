//! Hotkey bindings for SqyreApp, plus the app side (hotkey refresh, status,
//! sounds, builder drafts) of [`MacroEditor`] library and tree edits.

use crate::macro_editor::MacroEditor;
use crate::status_line::OpError;
use crate::SqyreApp;
use eframe::egui;
use sqyre_domain::{Action, Macro};
use sqyre_hotkeys::{HotkeyTrigger, MacroHotkeyBinding};
use sqyre_ui::widgets::tags::{normalize_tag_path, tag_is_under_or_eq};

/// Whether `m` should receive hotkeys under `filters`.
/// Empty = none (no Hotkeys key icons on); `""` entry = untagged; otherwise a macro
/// matches when any of its tags equals a filter or is nested under one (`filter/...`).
pub(crate) fn macro_matches_hotkey_tag(m: &Macro, filters: &[String]) -> bool {
    if filters.is_empty() {
        return false;
    }
    filters.iter().any(|filter| {
        if filter.is_empty() {
            m.tags.is_empty()
        } else {
            m.tags
                .iter()
                .any(|t| tag_is_under_or_eq(&normalize_tag_path(t), filter))
        }
    })
}

impl SqyreApp {
    /// Provide egui context so background hotkey fires can wake an idle UI frame.
    pub(crate) fn bind_hotkey_repaint(&self, ctx: egui::Context) {
        *self.hotkey.hotkey_repaint.lock() = Some(ctx);
    }

    pub(crate) fn play_ui_add_sound(&self) {
        let s = self.settings_ui.settings();
        sqyre_ui::host::play_cue(&s.sound, sqyre_ui::host::SoundCue::Add);
    }

    pub(crate) fn play_ui_delete_sound(&self) {
        let s = self.settings_ui.settings();
        sqyre_ui::host::play_cue(&s.sound, sqyre_ui::host::SoundCue::Delete);
    }

    /// Drop stale filter entries when no macro still carries that tag (or a nested path under it).
    /// Returns `true` when the filter set changed.
    pub(crate) fn sanitize_hotkey_tag_filter(&mut self) -> bool {
        let before = self.workspace.hotkey_tag_filters.len();
        self.workspace.hotkey_tag_filters.retain(|tag| {
            if tag.is_empty() {
                self.workspace.macros.iter().any(|m| m.tags.is_empty())
            } else {
                self.workspace.macros.iter().any(|m| {
                    m.tags
                        .iter()
                        .any(|t| tag_is_under_or_eq(&normalize_tag_path(t), tag))
                })
            }
        });
        self.workspace.hotkey_tag_filters.len() != before
    }

    /// Write [`Workspace::hotkey_tag_filters`] into settings when it drifted.
    pub(crate) fn persist_hotkey_tag_filter(&mut self) {
        let filter = self.workspace.hotkey_tag_filters.clone();
        if self.settings_ui.settings().runtime.hotkey_tag_filters == filter {
            return;
        }
        self.settings_ui.settings_mut().runtime.hotkey_tag_filters = filter;
        if let Err(e) = self.settings_ui.save_settings() {
            sqyre_ui::host::log::warn(format!("failed to save hotkey tag filter: {e}"));
        }
    }

    /// Set the hotkey tag selection (sorted, deduped). Persists and refreshes bindings.
    #[cfg(feature = "native-runtime")]
    pub(crate) fn set_hotkey_tag_filters(&mut self, tags: Vec<String>) {
        let mut tags: Vec<String> = tags
            .into_iter()
            .map(|t| {
                if t.is_empty() {
                    t
                } else {
                    normalize_tag_path(&t)
                }
            })
            .collect();
        tags.sort();
        tags.dedup();
        if self.workspace.hotkey_tag_filters == tags {
            return;
        }
        self.workspace.hotkey_tag_filters = tags;
        self.persist_hotkey_tag_filter();
        self.refresh_macro_hotkey_bindings();
    }

    /// Toggle membership of a tag in the multiselect filter.
    /// Selecting a parent covers descendants for matching; redundant child entries are dropped.
    /// If an ancestor is already selected, the click is a no-op (deselect the parent to pick leaves).
    pub(crate) fn toggle_hotkey_tag_filter(&mut self, tag: String) {
        let tag = if tag.is_empty() {
            tag
        } else {
            normalize_tag_path(&tag)
        };
        if let Some(i) = self
            .workspace
            .hotkey_tag_filters
            .iter()
            .position(|t| t == &tag)
        {
            self.workspace.hotkey_tag_filters.remove(i);
        } else if !tag.is_empty()
            && self
                .workspace
                .hotkey_tag_filters
                .iter()
                .any(|f| !f.is_empty() && tag_is_under_or_eq(&tag, f) && f != &tag)
        {
            // Covered by an ancestor selection — pick leaves only after clearing the parent.
            return;
        } else {
            // Drop filters nested under the newly selected path (now redundant).
            if !tag.is_empty() {
                self.workspace
                    .hotkey_tag_filters
                    .retain(|t| t.is_empty() || !tag_is_under_or_eq(t, &tag));
            }
            self.workspace.hotkey_tag_filters.push(tag);
            self.workspace.hotkey_tag_filters.sort();
            self.workspace.hotkey_tag_filters.dedup();
        }
        self.persist_hotkey_tag_filter();
        self.refresh_macro_hotkey_bindings();
    }

    pub(crate) fn refresh_macro_hotkey_bindings(&mut self) {
        if self.sanitize_hotkey_tag_filter() {
            self.persist_hotkey_tag_filter();
        }
        let filters = self.workspace.hotkey_tag_filters.as_slice();
        let bindings = self
            .workspace
            .macros
            .iter()
            .filter(|m| !m.hotkey.is_empty())
            .filter(|m| macro_matches_hotkey_tag(m, filters))
            .filter(|m| sqyre_validate::validate_macro(m).is_ok())
            .map(|m| {
                MacroHotkeyBinding::new(
                    m.name.clone(),
                    m.hotkey.clone(),
                    HotkeyTrigger::parse(&m.hotkey_trigger),
                )
            })
            .collect();
        self.run_session.macro_hotkeys.set_bindings(bindings);
    }

    /// Surface a failed `persist_database` to the toolbar status line.
    ///
    /// [`Workspace::persist_database`] already sets [`Workspace::save_error`] (macro-list banner);
    /// this also pushes the same failure into the always-visible run status.
    pub(crate) fn report_persist_failure(
        &self,
        op: &'static str,
        err: &sqyre_persist::PersistError,
    ) {
        sqyre_ui::host::log::warn(format_args!("{op}: {err}"));
        self.run_session
            .state
            .status
            .set_err(&OpError::new(op, err));
    }

    pub(crate) fn persist_macro_at(&mut self, idx: usize) -> bool {
        if idx >= self.workspace.macros.len() {
            return false;
        }
        match self.workspace.persist_database() {
            Ok(()) => {
                self.refresh_macro_hotkey_bindings();
                true
            }
            Err(e) => {
                self.report_persist_failure("Save macro", &e);
                false
            }
        }
    }

    /// Save the selected macro's name so the next launch reopens it.
    pub(crate) fn persist_selected_macro(&mut self) {
        let Some(name) = self
            .workspace
            .macros
            .get(self.workspace.selected_macro)
            .map(|m| m.name.as_str())
        else {
            return;
        };
        if self.settings_ui.settings().runtime.last_selected_macro == name {
            return;
        }
        self.settings_ui.settings_mut().runtime.last_selected_macro = name.to_string();
        let _ = self.settings_ui.save_settings();
    }

    pub(crate) fn create_macro(&mut self) {
        let mut m = Macro::new("new macro", 0, vec![]);
        {
            let s = self.settings_ui.settings();
            m.keyboard_delay = s.runtime.default_keyboard_delay_ms;
            m.mouse_delay = s.runtime.default_mouse_delay_ms;
            m.hotkey_trigger = s.runtime.default_hotkey_trigger.clone();
        }
        let result = self.editor().add_macro("Create macro", m);
        if self.finish_library_edit(result).is_some() {
            self.play_ui_add_sound();
        }
    }

    /// App side of a library edit: refresh hotkeys on success, report the
    /// failure otherwise.
    fn finish_library_edit<T>(&mut self, result: Result<T, OpError>) -> Option<T> {
        match result {
            Ok(out) => {
                self.refresh_macro_hotkey_bindings();
                Some(out)
            }
            Err(e) => {
                sqyre_ui::host::log::warn(&e);
                self.run_session.state.status.set_err(&e);
                None
            }
        }
    }

    /// Insert a decoded macro from the AI Macro Builder (name already uniquified).
    pub(crate) fn import_macro_from_prompt_builder(&mut self, macro_: Macro) {
        // add_macro re-uniquifies in case the library changed since validate.
        let result = self.editor().add_macro("Import AI macro", macro_);
        let Some(name) = self.finish_library_edit(result) else {
            return;
        };
        self.play_ui_add_sound();
        self.run_session
            .state
            .status
            .set_ok(format_args!("Imported macro \"{name}\"."));
        self.macro_prompt_builder
            .status
            .set_ok(format!("Imported \"{name}\"."));
    }

    /// Replace the selected macro from the YAML Macro Builder (transactional).
    pub(crate) fn apply_macro_from_yaml_builder(&mut self, mut incoming: Macro) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let old_name = self.workspace.macros[idx].name.clone();
        let new_name = incoming.name.trim().to_string();
        if new_name.is_empty() {
            self.run_session
                .state
                .status
                .set_err(&OpError::new("Apply", "macro name is empty."));
            return;
        }
        // Reject collisions with other macros.
        if self
            .workspace
            .macros
            .iter()
            .enumerate()
            .any(|(i, m)| i != idx && m.name == new_name)
        {
            self.run_session.state.status.set_err(&OpError::new(
                "Apply",
                format_args!("a macro named \"{new_name}\" already exists."),
            ));
            self.macro_yaml_builder.status.set_err(format!(
                "Name \"{new_name}\" is already used — rename in YAML first."
            ));
            return;
        }

        // Snapshot for undo before mutate.
        self.editor().record_tree_mutation();

        let old = self.workspace.macros[idx].clone();
        sqyre_ui::macro_page::yaml_builder::reconcile_action_uids(&old.root, &mut incoming.root);
        // Keep root id stable.
        incoming.root.id = sqyre_domain::ActionId::root();
        incoming.init_runtime_variables();

        let backup = old;
        self.workspace.macros[idx] = incoming;

        if new_name != old_name {
            if let Some(h) = self.tree.histories.remove(&old_name) {
                self.tree.histories.insert(new_name.clone(), h);
            }
            self.macro_yaml_builder
                .on_macro_renamed(&old_name, &new_name);
            self.workspace
                .macros
                .sort_by(|a, b| sqyre_ui::macro_page::meta::cmp_display_name(&a.name, &b.name));
        }

        if let Err(e) = self.workspace.persist_database() {
            // Roll back.
            if let Some(i) = self
                .workspace
                .macros
                .iter()
                .position(|m| m.name == new_name || m.name == old_name)
            {
                self.workspace.macros[i] = backup;
            }
            if new_name != old_name {
                if let Some(h) = self.tree.histories.remove(&new_name) {
                    self.tree.histories.insert(old_name.clone(), h);
                }
            }
            // Drop the undo entry we just pushed for the failed apply.
            if let Some(h) = self.tree.histories.get_mut(&old_name) {
                h.pop_last_undo();
            }
            self.report_persist_failure("Apply YAML macro", &e);
            return;
        }

        self.refresh_macro_hotkey_bindings();
        self.select_macro_by_name(&new_name);
        self.tree.tooltip.cancel();
        self.tree.invalidate_paint_cache();
        // Filter selection to surviving ids.
        let root = &self.workspace.macros[self.workspace.selected_macro].root;
        self.tree
            .selected_actions
            .retain(|id| root.find_by_id(*id).is_some() || root.id == *id);
        if let Some(m) = self.workspace.macros.get(self.workspace.selected_macro) {
            self.macro_yaml_builder.on_applied(m);
        }
        self.run_session
            .state
            .status
            .set_ok(format_args!("Applied YAML to \"{new_name}\"."));
    }

    /// Insert a decoded macro from the YAML Macro Builder (name already uniquified).
    pub(crate) fn import_macro_from_yaml_builder(&mut self, macro_: Macro) {
        let result = self.editor().add_macro("Import YAML macro", macro_);
        let Some(name) = self.finish_library_edit(result) else {
            return;
        };
        self.play_ui_add_sound();
        self.run_session
            .state
            .status
            .set_ok(format_args!("Imported macro \"{name}\"."));
        self.macro_yaml_builder.on_imported(&name);
    }

    pub(crate) fn duplicate_selected_macro(&mut self) {
        let result = self.editor().duplicate_selected_macro();
        if let Some(Some(_)) = self.finish_library_edit(result) {
            self.play_ui_add_sound();
        }
    }

    pub(crate) fn delete_macro_named(&mut self, name: &str) {
        let result = self.editor().delete_macro_named(name);
        if self.finish_library_edit(result) != Some(true) {
            return;
        }
        if self.macro_yaml_builder.on_macro_deleted(name)
            && self.shell.macro_center == crate::app_shell::MacroCenter::YamlBuilder
        {
            self.shell.macro_center = crate::app_shell::MacroCenter::MacroTree;
        }
        self.play_ui_delete_sound();
    }

    /// Rename the selected macro and rewrite Run Macro / overlay button refs.
    pub(crate) fn rename_selected_macro(&mut self, new_name: String) {
        let result = self.editor().rename_selected_macro(&new_name);
        let Some(Some(old_name)) = self.finish_library_edit(result) else {
            return;
        };
        self.macro_yaml_builder
            .on_macro_renamed(&old_name, &new_name);
        if self
            .settings_ui
            .settings_mut()
            .rename_overlay_macro(&old_name, &new_name)
        {
            self.data_editor
                .rename_overlay_form_macro(&old_name, &new_name);
            if let Err(e) = self.settings_ui.save_settings() {
                sqyre_ui::host::log::warn(format_args!("rename macro overlay refs: {e}"));
                self.run_session
                    .state
                    .status
                    .set_err(&OpError::new("Save overlay settings", &e));
            }
        }
    }

    pub(crate) fn apply_hotkey_to_selected(
        &mut self,
        chord: Vec<String>,
        trigger: Option<HotkeyTrigger>,
    ) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let trigger = trigger
            .unwrap_or_else(|| HotkeyTrigger::parse(&self.workspace.macros[idx].hotkey_trigger));
        let binding =
            MacroHotkeyBinding::new(self.workspace.macros[idx].name.clone(), chord, trigger);
        self.workspace.macros[idx].hotkey = binding.chord;
        self.workspace.macros[idx].hotkey_trigger = trigger.as_str().to_string();
        self.persist_macro_at(idx);
    }

    /// Tree editing on the selected macro (selection, history, clipboard).
    pub(crate) fn editor(&mut self) -> MacroEditor<'_> {
        MacroEditor {
            workspace: &mut self.workspace,
            tree: &mut self.tree,
        }
    }

    pub(crate) fn select_macro_by_name(&mut self, name: &str) {
        self.editor().select_macro_by_name(name);
    }

    /// Persist the selected macro after an editor change.
    fn persist_selected_edit(&mut self) {
        if let Some(idx) = self.workspace.selected_macro_index() {
            self.persist_macro_at(idx);
        }
    }

    pub(crate) fn undo_tree(&mut self) {
        self.apply_tree_history(true);
    }

    pub(crate) fn redo_tree(&mut self) {
        self.apply_tree_history(false);
    }

    /// Apply an undo (`undo`) or redo step and persist it; when the save
    /// fails, step back the other way so memory matches disk.
    fn apply_tree_history(&mut self, undo: bool) {
        let label = if undo { "Undo" } else { "Redo" };
        match self.editor().step_history(undo) {
            Ok(false) => {}
            Ok(true) => {
                if let Err(e) = self.workspace.persist_database() {
                    let _ = self.editor().step_history(!undo);
                    self.report_persist_failure(label, &e);
                    return;
                }
                self.refresh_macro_hotkey_bindings();
            }
            Err(e) => {
                sqyre_ui::host::log::warn(format_args!("{}: {e}", label.to_lowercase()));
                self.run_session
                    .state
                    .status
                    .set_err(&OpError::new(label, &e));
            }
        }
    }

    /// Shift selected actions one slot among siblings (`up` = Alt+Up).
    pub(crate) fn nudge_selection(&mut self, up: bool) -> bool {
        if !self.editor().nudge_selection(up) {
            return false;
        }
        self.persist_selected_edit();
        true
    }

    pub(crate) fn copy_selection(&mut self, ctx: &egui::Context) -> bool {
        match self.editor().copy_selection(ctx) {
            Ok(copied) => copied,
            Err(e) => {
                self.run_session.state.status.set_err(&e);
                false
            }
        }
    }

    /// Set the process-local clipboard to a list of action maps (macro record Copy).
    pub(crate) fn set_action_clipboard(
        &mut self,
        ctx: &egui::Context,
        maps: Vec<serde_yaml::Mapping>,
        yaml_preview: &str,
    ) -> bool {
        match self.editor().set_action_clipboard(ctx, maps, yaml_preview) {
            Ok(set) => set,
            Err(e) => {
                self.run_session.state.status.set_err(&e);
                false
            }
        }
    }

    pub(crate) fn paste_clipboard(&mut self) -> bool {
        match self.editor().paste_clipboard() {
            Ok(false) => false,
            Ok(true) => {
                self.persist_selected_edit();
                self.play_ui_add_sound();
                true
            }
            Err(e) => {
                self.run_session.state.status.set_err(&e);
                false
            }
        }
    }

    /// Insert a blank action below the selection with a provisional edit tip
    /// (not persisted until Save; see [`MacroEditor::insert_blank_action`]).
    pub(crate) fn insert_blank_action(&mut self, action: Action, edit_anchor: egui::Pos2) -> bool {
        if !self.editor().insert_blank_action(action, edit_anchor) {
            return false;
        }
        self.play_ui_add_sound();
        true
    }

    pub(crate) fn cut_selection(&mut self, ctx: &egui::Context) -> bool {
        let removed = match self.editor().cut_selection(ctx) {
            Ok(Some(id)) => id,
            Ok(None) => return false,
            Err(e) => {
                self.run_session.state.status.set_err(&e);
                return false;
            }
        };
        if self.run_session.logs_window == Some(removed) {
            self.run_session.logs_window = None;
            self.run_session.logs_state.clear();
        }
        self.persist_selected_edit();
        self.play_ui_delete_sound();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::macro_matches_hotkey_tag;
    #[cfg(unix)]
    use crate::SqyreApp;
    use sqyre_domain::Macro;
    #[cfg(unix)]
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn m(tags: &[&str]) -> Macro {
        let mut macro_ = Macro::new("m", 0, Vec::new());
        macro_.tags = tags.iter().map(|s| (*s).to_string()).collect();
        macro_
    }

    /// Make `path` unwritable so subsequent `db.yaml` atomic writes fail.
    #[cfg(unix)]
    fn make_unwritable(path: &std::path::Path) {
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o555);
        fs::set_permissions(path, perms).unwrap();
    }

    #[cfg(unix)]
    fn make_writable(path: &std::path::Path) {
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }

    #[cfg(unix)]
    fn with_unwritable_db_dir(f: impl FnOnce(&mut SqyreApp)) {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut app = SqyreApp::for_tests();
            app.workspace.persist_database().expect("initial save");
            make_unwritable(dir.path());
            f(&mut app);
            make_writable(dir.path());
        });
    }

    #[cfg(unix)]
    fn status_text(app: &SqyreApp) -> String {
        app.run_session.state.status.text()
    }

    #[test]
    fn hotkey_tag_filter_matches() {
        let tagged = m(&["combat", "farm"]);
        let bare = m(&[]);
        assert!(!macro_matches_hotkey_tag(&tagged, &[]));
        assert!(!macro_matches_hotkey_tag(&bare, &[]));
        assert!(macro_matches_hotkey_tag(&tagged, &["combat".into()]));
        assert!(!macro_matches_hotkey_tag(&tagged, &["other".into()]));
        assert!(!macro_matches_hotkey_tag(&bare, &["combat".into()]));
        assert!(macro_matches_hotkey_tag(&bare, &["".into()]));
        assert!(!macro_matches_hotkey_tag(&tagged, &["".into()]));
        assert!(macro_matches_hotkey_tag(
            &tagged,
            &["other".into(), "farm".into()]
        ));
        assert!(macro_matches_hotkey_tag(
            &bare,
            &["combat".into(), "".into()]
        ));
    }

    #[test]
    fn hotkey_tag_filter_includes_nested_descendants() {
        let nested = m(&["combat/pve"]);
        assert!(macro_matches_hotkey_tag(&nested, &["combat".into()]));
        assert!(macro_matches_hotkey_tag(&nested, &["combat/pve".into()]));
        assert!(!macro_matches_hotkey_tag(&nested, &["combat/pvp".into()]));
        assert!(!macro_matches_hotkey_tag(
            &m(&["combatant"]),
            &["combat".into()]
        ));
        assert!(!macro_matches_hotkey_tag(
            &m(&["combat"]),
            &["combat/pve".into()]
        ));
    }

    #[test]
    #[cfg(unix)]
    fn create_macro_rolls_back_and_surfaces_persist_failure() {
        with_unwritable_db_dir(|app| {
            let before = app.workspace.macros.len();
            let names_before: Vec<_> = app
                .workspace
                .macros
                .iter()
                .map(|m| m.name.clone())
                .collect();
            app.create_macro();
            assert_eq!(app.workspace.macros.len(), before);
            assert_eq!(
                app.workspace
                    .macros
                    .iter()
                    .map(|m| m.name.clone())
                    .collect::<Vec<_>>(),
                names_before
            );
            assert!(app.workspace.save_error.is_some());
            assert!(
                status_text(app).starts_with("Create macro failed:"),
                "status={}",
                status_text(app)
            );
        });
    }
}
