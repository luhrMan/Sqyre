//! Hotkey bindings for SqyreApp, plus the app side (hotkey refresh, status,
//! sounds, builder drafts) of [`MacroEditor`] library and tree edits.

pub(crate) mod clipboard;
pub(crate) mod editor;

use crate::app::edit::editor::MacroEditor;
use crate::app::status_line::OpError;
use crate::app::SqyreApp;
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

    /// The hotkey tag filters, kept in settings: when set, macros matching
    /// any of these tags (empty string = untagged) have hotkeys enabled;
    /// empty = hotkeys off.
    pub(crate) fn hotkey_tag_filters(&self) -> &[String] {
        &self.settings_ui.settings().runtime.hotkey_tag_filters
    }

    /// Drop stale filter entries when no macro still carries that tag (or a nested path under it).
    /// Returns `true` when the filter set changed.
    pub(crate) fn sanitize_hotkey_tag_filter(&mut self) -> bool {
        let macros = self.workspace.library.macros();
        let filters = &mut self.settings_ui.settings_mut().runtime.hotkey_tag_filters;
        let before = filters.len();
        filters.retain(|tag| {
            if tag.is_empty() {
                macros.iter().any(|m| m.tags.is_empty())
            } else {
                macros.iter().any(|m| {
                    m.tags
                        .iter()
                        .any(|t| tag_is_under_or_eq(&normalize_tag_path(t), tag))
                })
            }
        });
        filters.len() != before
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
        if self.hotkey_tag_filters() == tags {
            return;
        }
        self.settings_ui.settings_mut().runtime.hotkey_tag_filters = tags;
        self.settings_ui.save_or_warn("hotkey tag filter");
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
        let filters = &mut self.settings_ui.settings_mut().runtime.hotkey_tag_filters;
        if let Some(i) = filters.iter().position(|t| t == &tag) {
            filters.remove(i);
        } else if !tag.is_empty()
            && filters
                .iter()
                .any(|f| !f.is_empty() && tag_is_under_or_eq(&tag, f) && f != &tag)
        {
            // Covered by an ancestor selection — pick leaves only after clearing the parent.
            return;
        } else {
            // Drop filters nested under the newly selected path (now redundant).
            if !tag.is_empty() {
                filters.retain(|t| t.is_empty() || !tag_is_under_or_eq(t, &tag));
            }
            filters.push(tag);
            filters.sort();
            filters.dedup();
        }
        self.settings_ui.save_or_warn("hotkey tag filter");
        self.refresh_macro_hotkey_bindings();
    }

    pub(crate) fn refresh_macro_hotkey_bindings(&mut self) {
        if self.sanitize_hotkey_tag_filter() {
            self.settings_ui.save_or_warn("hotkey tag filter");
        }
        let filters = self.hotkey_tag_filters();
        let bindings = self
            .workspace
            .library
            .macros()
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
    /// The library handle already keeps the failure (macro-list banner);
    /// this also pushes it into the always-visible run status.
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
        if idx >= self.workspace.library.macros().len() {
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
            .library
            .macros()
            .get(self.workspace.selected_macro)
            .map(|m| m.name.as_str())
        else {
            return;
        };
        if self.settings_ui.settings().runtime.last_selected_macro == name {
            return;
        }
        self.settings_ui.settings_mut().runtime.last_selected_macro = name.to_string();
        self.settings_ui.save_or_warn("last selected macro");
    }

    pub(crate) fn create_macro(&mut self) {
        // A blank name is "New Macro", counted past taken names.
        let mut m = Macro::new("", 0, vec![]);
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
                self.observe_changes();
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

    /// Replace the selected macro from the YAML Macro Builder: one save and
    /// one undo step; a new name renames like the name field does.
    pub(crate) fn apply_macro_from_yaml_builder(&mut self, incoming: Macro) {
        let result = self.editor().replace_selected_macro(incoming);
        if let Err(e) = &result {
            self.macro_yaml_builder.status.set_err(e.to_string());
        }
        if self.finish_library_edit(result).is_none() {
            return;
        }
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let name = self.workspace.library.macros()[idx].name.clone();
        self.tree.tooltip.cancel();
        self.tree.invalidate_paint_cache();
        // Filter selection to surviving ids.
        let root = &self.workspace.library.macros()[idx].root;
        self.tree
            .selected_actions
            .retain(|id| root.find_by_id(*id).is_some() || root.id == *id);
        self.macro_yaml_builder
            .on_applied(&self.workspace.library.macros()[idx]);
        self.run_session
            .state
            .status
            .set_ok(format_args!("Applied YAML to \"{name}\"."));
    }

    /// Open the broken entry `name` in the YAML Macro Builder.
    pub(crate) fn open_broken_macro(&mut self, name: &str) {
        if self
            .run_session
            .state
            .running
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            self.run_session.state.status.set_err(&OpError::new(
                "Open YAML Macro Builder",
                "a macro is running.",
            ));
            return;
        }
        let Some(entry) = self.workspace.library.broken().get(name) else {
            return;
        };
        self.macro_yaml_builder.start_broken(name, entry);
        crate::shell::macro_page::set_center(self, crate::shell::MacroCenter::YamlBuilder);
    }

    /// Replace the broken entry `broken` with the macro the YAML Macro
    /// Builder applied.
    pub(crate) fn repair_broken_macro_from_yaml_builder(&mut self, broken: &str, macro_: Macro) {
        let result = self.editor().repair_broken_macro(broken, macro_);
        if let Err(e) = &result {
            self.macro_yaml_builder.status.set_err(e.to_string());
        }
        let Some(name) = self.finish_library_edit(result) else {
            return;
        };
        if let Some(idx) = self.workspace.selected_macro_index() {
            self.macro_yaml_builder
                .on_applied(&self.workspace.library.macros()[idx]);
        }
        self.tree.invalidate_paint_cache();
        self.run_session
            .state
            .status
            .set_ok(format_args!("Applied YAML to \"{name}\"."));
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
        self.play_ui_delete_sound();
    }

    /// Rename the selected macro and rewrite Run Macro / overlay button
    /// refs; onto a name another macro holds, ask Overwrite, Clear or
    /// Cancel first.
    pub(crate) fn rename_selected_macro(&mut self, new_name: String) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let new_name = new_name.trim().to_string();
        let old_name = self.workspace.library.macros()[idx].name.clone();
        if new_name != old_name
            && self
                .workspace
                .library
                .macro_name_taken(&new_name, Some(idx))
        {
            let replace = sqyre_ui::layout::ReplaceConfirm::new(
                &self.workspace.library,
                sqyre_domain::EntityTarget::Macro(old_name),
                new_name,
                &[],
            );
            self.macro_list.ask_replace(replace);
            return;
        }
        let result = self.editor().rename_selected_macro(&new_name, None);
        self.finish_library_edit(result);
    }

    /// The answer to [`Self::rename_selected_macro`]'s prompt.
    pub(crate) fn rename_selected_macro_onto(
        &mut self,
        new_name: &str,
        replace: sqyre_persist::Replace,
    ) {
        let result = self.editor().rename_selected_macro(new_name, Some(replace));
        self.finish_library_edit(result);
    }

    /// Commit `ops` to the library, the hotkey tag filters in settings
    /// following; [`Self::observe_changes`] saves them when they changed.
    pub(crate) fn commit_library(
        &mut self,
        ops: &[sqyre_persist::EntityOp],
    ) -> Result<sqyre_persist::ChangeReport, sqyre_persist::PersistError> {
        self.workspace.commit(
            ops,
            sqyre_persist::LiveHolders {
                hotkey_tag_filters: &mut self.settings_ui.settings_mut().runtime.hotkey_tag_filters,
            },
        )
    }

    /// Hand the library's changes since the last call to every view that
    /// follows them; leave the YAML Builder when its macro was deleted. When
    /// a change rewrote the hotkey tag filters, save settings and rebind.
    pub(crate) fn observe_changes(&mut self) {
        use sqyre_ui::change_observer::{ChangeObserver, SearchTemplates};
        let reports = self.workspace.library.take_reports();
        if reports.iter().any(|r| r.live_changed) {
            self.settings_ui.save_or_warn("hotkey tag filter");
            self.refresh_macro_hotkey_bindings();
        }
        let catalog = sqyre_persist::CatalogView::from(self.workspace.library.catalog());
        for report in &reports {
            let observers: [&mut dyn ChangeObserver; 5] = [
                &mut self.assets.preview_tooltips,
                &mut self.assets.icon_cache,
                &mut SearchTemplates,
                &mut self.macro_yaml_builder,
                &mut self.data_editor,
            ];
            for observer in observers {
                observer.observe(report, catalog);
            }
        }
        if self.macro_yaml_builder.take_lost_bound()
            && self.shell.macro_center == crate::shell::MacroCenter::YamlBuilder
        {
            self.shell.macro_center = crate::shell::MacroCenter::MacroTree;
        }
    }

    pub(crate) fn apply_hotkey_to_selected(
        &mut self,
        chord: Vec<sqyre_domain::Key>,
        trigger: Option<HotkeyTrigger>,
    ) {
        let Some(idx) = self.workspace.selected_macro_index() else {
            return;
        };
        let trigger = trigger.unwrap_or_else(|| {
            HotkeyTrigger::parse(&self.workspace.library.macros()[idx].hotkey_trigger)
        });
        let binding = MacroHotkeyBinding::new(
            self.workspace.library.macros()[idx].name.clone(),
            chord,
            trigger,
        );
        self.workspace.library.macros_mut()[idx].hotkey = binding.chord;
        self.workspace.library.macros_mut()[idx].hotkey_trigger = trigger.as_str().to_string();
        self.persist_macro_at(idx);
    }

    /// Tree editing on the selected macro (selection, history, clipboard).
    pub(crate) fn editor(&mut self) -> MacroEditor<'_> {
        MacroEditor {
            workspace: &mut self.workspace,
            tree: &mut self.tree,
            hotkey_tag_filters: &mut self.settings_ui.settings_mut().runtime.hotkey_tag_filters,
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
    use crate::app::SqyreApp;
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
            app.workspace
                .library
                .writer()
                .unwrap()
                .set_saves(sqyre_persist::Saves::ToDataFolder);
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

    /// The YAML Builder follows a rename of its macro and is left when the
    /// macro is deleted.
    #[test]
    fn the_yaml_builder_follows_its_macro_through_rename_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut app = SqyreApp::for_tests();
            app.open_yaml_builder_for_tests();
            app.rename_selected_macro("Renamed".into());
            assert_eq!(
                app.macro_yaml_builder.bound_name(),
                Some("Renamed"),
                "the builder follows the rename"
            );
            app.delete_macro_named("Renamed");
            assert_eq!(app.shell.macro_center, crate::shell::MacroCenter::MacroTree);
        });
    }

    /// Renaming a macro onto another macro's name asks first and changes
    /// nothing until answered; Overwrite then leaves one macro of that name.
    #[test]
    fn a_macro_renamed_onto_a_taken_name_asks_then_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut app = SqyreApp::for_tests();
            app.create_macro();
            app.create_macro();
            let names: Vec<String> = app
                .workspace
                .library
                .macros()
                .iter()
                .map(|m| m.name.clone())
                .collect();
            let (taken, renamed) = (names[0].clone(), names[1].clone());
            app.select_macro_by_name(&renamed);
            app.rename_selected_macro(taken.clone());
            let pending = app.macro_list.pending_replace().expect("the prompt opens");
            assert_eq!(pending.new_name, taken);
            assert_eq!(
                app.workspace.library.macros().len(),
                names.len(),
                "nothing changes before the answer"
            );
            app.rename_selected_macro_onto(&taken, sqyre_persist::Replace::Overwrite);
            let after: Vec<&str> = app
                .workspace
                .library
                .macros()
                .iter()
                .map(|m| m.name.as_str())
                .collect();
            assert_eq!(after.len(), names.len() - 1);
            assert!(after.contains(&taken.as_str()));
            assert!(!after.contains(&renamed.as_str()));
        });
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
            let before = app.workspace.library.macros().len();
            let names_before: Vec<_> = app
                .workspace
                .library
                .macros()
                .iter()
                .map(|m| m.name.clone())
                .collect();
            app.create_macro();
            assert_eq!(app.workspace.library.macros().len(), before);
            assert_eq!(
                app.workspace
                    .library
                    .macros()
                    .iter()
                    .map(|m| m.name.clone())
                    .collect::<Vec<_>>(),
                names_before
            );
            assert!(app.workspace.library.save_error().is_some());
            assert!(
                status_text(app).starts_with("Create macro failed:"),
                "status={}",
                status_text(app)
            );
        });
    }
}
