//! Changes that ask first: deletes, renames onto a taken name, and putting
//! a backup back.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{kind, EntityId, EntityName, Macro, OverlayButton, ProgramEntityKind, TagName};
use sqyre_persist::{
    CommitError, InProgram, Library, LibraryHandle, LiveHolders, Op, Replace, RestoreMode,
    Settings, Writer,
};
use sqyre_ui::{Command, Intent, Path, Submenu};

use crate::core::SettingsStore;
use crate::data::entities::{data_target_at, selection_name, DataTarget};
use crate::data::DataEdits;
use crate::macros::{MacroEdits, Saving, YamlName};
use crate::surfaces::Surface;
use crate::unsaved::{Edits, Then};
use crate::view::data::DataSelection;
use crate::view::macros::{group_key, ListName};
use crate::view::overlays::{push_listed, replace_path, restore_path, ChoicePromptView};
use crate::view::PageKind;
use crate::SqyreApp;

/// A delete the user asked for, waiting on its confirm prompt. The ops
/// are rebuilt from the path on confirm and previewed again there.
pub(crate) struct PendingDelete {
    pub(crate) path: Path,
    pub(crate) message: String,
}

impl PendingDelete {
    /// The path and the message of its prompt.
    pub(crate) fn question(&self) -> (Path, String) {
        (self.path.clone(), self.message.clone())
    }
}

/// A rename onto a name its kind already uses, waiting for its
/// Overwrite/Clear answer (`entities.md`): enough to rebuild its
/// ops under either choice, the new name included: a commit from
/// outside the window can reset the name row under the prompt.
#[derive(Clone)]
pub(crate) enum PendingRename {
    Macro {
        id: EntityId<kind::Macro>,
        to: EntityName<kind::Macro>,
    },
    Program {
        id: EntityId<kind::Program>,
        to: EntityName<kind::Program>,
    },
    /// The last segment of tag `from` becomes `name`.
    Tag {
        from: TagName,
        name: String,
    },
    Variant {
        id: EntityId<kind::Variant>,
        to: EntityName<kind::Variant>,
    },
    Entity {
        entity: DataSelection,
        to: String,
    },
    OverlayButton {
        program: EntityId<kind::Program>,
        button: EntityId<kind::OverlayButton>,
        picked: String,
    },
    Yaml {
        source: Option<EntityName<kind::Macro>>,
        decoded_name: EntityName<kind::Macro>,
        decoded: Box<Macro>,
    },
}

impl PendingRename {
    /// Macro `id` renamed to what was `typed`, unless that is its name,
    /// spelled the same.
    pub(crate) fn of_macro(
        library: &Library,
        id: EntityId<kind::Macro>,
        typed: &str,
    ) -> Option<Self> {
        let to = EntityName::new(typed.trim());
        let (current, _) = library.macros().by_id(id)?;
        (current.as_str() != to.as_str()).then_some(Self::Macro { id, to })
    }

    /// Tag `tag` renamed to what was `typed`. A program's name is its tag's,
    /// so it is renamed with it.
    pub(crate) fn of_tag(library: &Library, tag: TagName, typed: &str) -> Self {
        let typed = typed.trim();
        let program = match tag.key().segments() {
            [name] => library.programs().id(name),
            _ => None,
        };
        match program {
            Some(id) => Self::Program {
                id,
                to: EntityName::new(typed),
            },
            None => Self::Tag {
                from: tag,
                name: typed.to_string(),
            },
        }
    }

    /// The tag that gets another name by it, and that name.
    fn tag_renamed(&self, library: &Library) -> Option<(TagName, TagName)> {
        match self {
            Self::Tag { from, name } => Some((from.clone(), from.with_last(name)?)),
            Self::Program { id, to } => {
                let (from, _) = library.programs().by_id(*id)?;
                Some((TagName::new(from.as_str()), TagName::new(to.as_str())))
            }
            Self::Macro { .. }
            | Self::Variant { .. }
            | Self::Entity { .. }
            | Self::OverlayButton { .. }
            | Self::Yaml { .. } => None,
        }
    }
}

/// The rename-onto prompt showing (its question and reference
/// lines, built from both answers' previews at request time).
pub(crate) struct PendingReplace {
    pub(crate) path: Path,
    pub(crate) message: String,
    pub(crate) lines: Vec<String>,
    pub(crate) rename: PendingRename,
}

impl SqyreApp {
    /// Save `edits` of the Macros page, asking first where a rename would.
    pub(crate) fn save_macro_edits(&mut self, edits: MacroEdits) {
        match self.macros.save_edits(&mut self.core, edits) {
            Saving::Done => {}
            Saving::Name => self.save_macro_name(),
            Saving::Yaml => self.save_yaml(false),
        }
    }

    /// Save `edits` of the Data Editor.
    pub(crate) fn save_data_edits(&mut self, edits: DataEdits) {
        match edits {
            DataEdits::Form => self.data.save_form(&mut self.core),
            DataEdits::Name | DataEdits::VariantName => {
                if let Some(target) = self.data.named_by(edits) {
                    self.save_name(target);
                }
            }
        }
    }

    /// Save the YAML Builder's text. Unless `overwrite`, a macro that
    /// changed under the text asks first.
    pub(crate) fn save_yaml(&mut self, overwrite: bool) {
        let Some(yaml) = self.macros.read_yaml(&self.core) else {
            return;
        };
        let again = Then::Do(Intent::Run(yaml.scope.clone(), Command::Save));
        if self.ask_before_yaml(again) {
            return;
        }
        if !overwrite && yaml.stale {
            self.opening(Surface::StaleYaml, None);
            self.macros.ask_which_yaml();
            return;
        }
        match yaml.name {
            YamlName::Free => {
                self.commit_rename(&yaml.rename, &yaml.scope);
            }
            YamlName::Taken => self.request_replace(yaml.rename, yaml.scope),
            YamlName::Refused(problem) => {
                self.core.report.report(problem);
            }
        }
    }

    /// Undo the last change, commanded at `path`.
    pub(crate) fn undo(&mut self, path: &Path) {
        if !self.ask_before_step(path, Command::Undo, Writer::after_undo) {
            self.core.undo();
        }
    }

    /// Redo what was undone last, commanded at `path`.
    pub(crate) fn redo(&mut self, path: &Path) {
        if !self.ask_before_step(path, Command::Redo, Writer::after_redo) {
            self.core.redo();
        }
    }

    /// Ask about the unsaved edits that the library `after` the step has no
    /// place for.
    fn ask_before_step(
        &mut self,
        path: &Path,
        command: Command,
        after: impl FnOnce(&Writer) -> Option<Library>,
    ) -> bool {
        let after = match &self.core.library.handle {
            LibraryHandle::Writable(writer) => after(writer),
            LibraryHandle::ReadOnly { .. } => None,
        };
        let again = Then::Do(Intent::Run(path.clone(), command));
        after.is_some_and(|after| self.ask_before_losing(&after, again))
    }

    /// Rename macro `id`: its list row becomes a field for the name to be
    /// typed in. The macro being renamed is the selected one, so unsaved
    /// edits of another are asked about first.
    pub(crate) fn rename_macro(&mut self, id: EntityId<kind::Macro>) {
        self.macros.select_macro(&self.core, id);
        // The row stays where Rename was picked on it.
        if !self.lists_macro(Some(id)) {
            self.open_submenu(Submenu::List);
            self.macros.reveal(&self.core.library, id);
        }
        self.sync_forms();
        let again = Intent::Run(Path::macro_(id), Command::Rename);
        if !self.after_question(Then::Do(again.clone())) {
            self.open_list_name(ListName::Macro(id), again);
        }
    }

    /// Rename the tag whose header asked for it at `path`: the header
    /// becomes a field for the name to be typed in.
    pub(crate) fn rename_tag(&mut self, path: &Path) {
        if let Some(tag) = self.macros.asked_tag() {
            self.open_list_name(ListName::Tag(tag), Intent::Edited(path.clone()));
        }
    }

    /// Make the list row of `of` a name field, as `again` does. A name half
    /// typed for another row is asked about first.
    fn open_list_name(&mut self, of: ListName, again: Intent) {
        let name = Edits::Macro(MacroEdits::Name);
        let other = self.macros.renamed().is_some_and(|now| now != of);
        if other && self.is_unsaved(name) && self.ask_first(vec![name], Then::Do(again)) {
            return;
        }
        let library = self.core.library.handle.library();
        self.macros.open_name(library, of);
    }

    /// Give what is being renamed in the list the name typed in its row, or
    /// close the field when that is its name.
    fn save_macro_name(&mut self) {
        let library = self.core.library.handle.library();
        match self.macros.renaming(library) {
            Some(pending) => {
                let scope = if let PendingRename::Macro { id, .. } = &pending {
                    Path::macro_(*id)
                } else {
                    Path::root()
                };
                self.commit_rename(&pending, &scope);
            }
            None => self.macros.close_name(),
        }
    }

    /// Enter was pressed in the field of the name of what `path` names, on
    /// `page`.
    pub(crate) fn save_entered_name(&mut self, page: PageKind, path: &Path) {
        match (page, data_target_at(path)) {
            (PageKind::Macros, _) => self.save_macro_edits(MacroEdits::Name),
            (PageKind::Data, Some(DataTarget::Variant(_, _, _))) => {
                self.save_data_edits(DataEdits::VariantName);
            }
            (PageKind::Data, _) => self.save_data_edits(DataEdits::Name),
            (PageKind::Settings, _) => {}
        }
    }

    /// Give the overlay button on show to the macro picked for it, whose
    /// name it takes.
    pub(crate) fn rename_button(&mut self) {
        let library = self.core.library.handle.library();
        if let Some((rename, scope)) = self.data.take_button_pick(library) {
            self.commit_rename(&rename, &scope);
        }
    }

    /// Rename `target`: its form shows, and the field of its name takes the
    /// keyboard for one to be typed. Unsaved edits of another are asked
    /// about first.
    pub(crate) fn rename_data(&mut self, target: DataTarget) {
        self.close_submenu();
        self.select_data(&target.path());
        self.data.select_form_of(&self.core, target);
        self.sync_forms();
        let again = Intent::Run(target.path(), Command::Rename);
        if !self.after_question(Then::Do(again)) {
            self.data.ask_name(target);
        }
    }

    /// Give `target` the name typed for it, one commit (every reference and
    /// file follows in persist).
    fn save_name(&mut self, target: DataTarget) {
        let library = self.core.library.handle.library();
        if let Some(pending) = self.data.renaming(library, target) {
            self.commit_rename(&pending, &target.path());
        }
    }

    /// The delete `path` asks for, with its prompt's first line:
    /// a loaded or broken macro or program, a program entity, or an
    /// icon variant. `None` when the path names none of them.
    pub(crate) fn delete_ops_for(&self, path: &Path) -> Option<(Vec<Op>, String)> {
        if path.action_id().is_some() {
            let library = self.core.library.handle.library();
            return self.macros.delete_actions(library, path);
        }
        let (op, message) = self.delete_op_for(path)?;
        Some((vec![op], message))
    }

    /// Copy the actions at `path`, then delete them without asking: the
    /// clipboard has them, and undo brings them back.
    pub(crate) fn cut_actions(&mut self, path: &Path) {
        let Some((ops, _)) = self.delete_ops_for(path) else {
            return;
        };
        let lost = self.lost_to(ops.clone());
        let cut = Intent::Run(path.clone(), Command::Cut);
        if !self.ask_first(lost, Then::Do(cut)) && self.macros.copy(&self.core, path) {
            self.core.commit(ops, path);
        }
    }

    fn delete_op_for(&self, path: &Path) -> Option<(Op, String)> {
        let library = self.core.library.handle.library();
        let data = self.data.delete_op(library, path);
        data.or_else(|| self.macros.delete_op(library, path))
    }

    /// Ask first (a destructive command): preview the delete, remember
    /// it, and let the confirm prompt show its message. Nothing commits
    /// here.
    pub(crate) fn request_delete(&mut self, path: &Path) {
        let Some((ops, first_line)) = self.delete_ops_for(path) else {
            return;
        };
        let Some(writer) = self.core.library.handle.writer() else {
            self.core.report.error(
                Path::root(),
                "the library did not load, so nothing was saved".to_string(),
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.core.library.live_filters,
        };
        match writer.preview(ops, &live) {
            Ok(checked) => {
                let report = checked.report().clone();
                let after = checked.library().clone();
                let mut lines: Vec<String> =
                    report.edits().iter().map(|edit| edit.to_string()).collect();
                // A macro's overlay buttons go with it and are
                // listed too (`entities.md`).
                for change in report.changes() {
                    if let sqyre_domain::EntityChange::Deleted(
                        sqyre_domain::EntityTarget::OverlayButton(target),
                    ) = change
                    {
                        lines.push(format!(
                            "program “{}” — overlay button “{}”",
                            target.program.as_str(),
                            target.name.as_str()
                        ));
                    }
                }
                let lost = self.unsaved_gone_in(&after);
                let mut text = first_line;
                push_listed(&mut text, &lines);
                if let Some(line) = self.lost_line(&lost) {
                    text.push_str(&format!("\n{line}"));
                }
                self.opening(Surface::DeletePrompt, None);
                self.pending_delete = Some(PendingDelete {
                    path: path.clone(),
                    message: text,
                });
            }
            Err(error) => self.core.report.error(path.clone(), error.to_string()),
        }
    }

    /// The prompt that asks which way to go ahead, while one waits.
    pub(crate) fn choice_prompt(&self) -> Option<ChoicePromptView> {
        if let Some(pending) = &self.pending_replace {
            Some(if matches!(pending.rename, PendingRename::Tag { .. }) {
                ChoicePromptView::merge_tags(&pending.message)
            } else {
                ChoicePromptView::replace(&pending.message, &pending.lines)
            })
        } else if let Some(archive) = self.backup.opened() {
            Some(ChoicePromptView::restore(archive))
        } else if self.macros.asks_which_yaml() {
            Some(ChoicePromptView::stale_yaml())
        } else {
            self.unsaved_prompt().map(ChoicePromptView::unsaved)
        }
    }

    /// Whether the prompt on show asks to delete what is at `path`.
    pub(crate) fn asks_to_delete(&self, path: &Path) -> bool {
        let pending = self.pending_delete.as_ref();
        pending.is_some_and(|pending| pending.path == *path)
    }

    /// The prompt's confirm: rebuild the delete's op from the pending
    /// path and commit it as one step (re-previewed inside the commit).
    pub(crate) fn confirm_delete(&mut self, path: &Path) {
        if self
            .gate()
            .refuses(&self.core.report, path.clone(), "delete")
        {
            return;
        }
        let Some(pending) = self.pending_delete.take() else {
            return;
        };
        if pending.path != *path {
            self.pending_delete = Some(pending);
            return;
        }
        let Some((ops, _)) = self.delete_ops_for(path) else {
            return;
        };
        self.core.commit(ops, path);
    }

    /// The ops a pending rename commits under `replace` (`None`
    /// asks persist and is refused on a taken name): a plain
    /// rename for most; an overlay button's pick is delete +
    /// create (its kind has no rename op), deleting the picked
    /// macro's existing button under either answer; a YAML
    /// apply onto a taken name renames first, then replaces the
    /// document under the new name.
    fn pending_rename_ops(
        &self,
        pending: &PendingRename,
        replace: Option<Replace>,
    ) -> Option<Vec<Op>> {
        let library = self.core.library.handle.library();
        match pending {
            PendingRename::Macro { id, to } => Some(vec![Op::rename(
                library.target::<kind::Macro>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Program { id, to } => Some(vec![Op::rename(
                library.target::<kind::Program>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Tag { from, name } => {
                Some(vec![Op::rename_tag(from.clone(), name, replace.is_some())])
            }
            PendingRename::Variant { id, to } => Some(vec![Op::rename(
                library.target::<kind::Variant>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Entity { entity, to } => {
                if selection_name(library, *entity).as_deref() == Some(to.as_str()) {
                    return None;
                }
                let name = to.as_str();
                let op = match *entity {
                    DataSelection::Item(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    DataSelection::Point(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    DataSelection::SearchArea(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    DataSelection::MousePath(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    DataSelection::Mask(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    DataSelection::Atlas(id) => {
                        Op::rename(library.target(id)?, name.into(), replace)
                    }
                    // Its kind has no rename op: `PendingRename::OverlayButton`.
                    DataSelection::OverlayButton(_) => return None,
                };
                Some(vec![op])
            }
            PendingRename::OverlayButton {
                program,
                button,
                picked,
            } => {
                let (_, program_value) = library.programs().by_id(*program)?;
                let (_, value) = program_value.overlay_buttons.by_id(*button)?;
                let value = value.clone();
                let current = program_value.overlay_buttons.by_id(*button)?.0.clone();
                if current.key() == &sqyre_domain::NameKey::of(picked) {
                    return None;
                }
                let program_target = library.target::<kind::Program>(*program)?;
                let old_target = library.target::<kind::OverlayButton>(*button)?;
                let mut ops = vec![Op::delete(old_target)];
                if replace.is_some() {
                    if let Some(existing) = program_value
                        .overlay_buttons
                        .id(&sqyre_domain::NameKey::of(picked))
                    {
                        if existing != *button {
                            ops.push(Op::delete(library.target::<kind::OverlayButton>(existing)?));
                        }
                    }
                }
                ops.push(Op::create::<OverlayButton>(
                    InProgram {
                        program: program_target,
                        at: (),
                        name: EntityName::new(picked.clone()),
                    },
                    value,
                ));
                Some(ops)
            }
            PendingRename::Yaml {
                source,
                decoded_name,
                decoded,
            } => match replace {
                None => Some(vec![Op::replace_macro_document(
                    source.clone(),
                    decoded_name.clone(),
                    (**decoded).clone(),
                )]),
                Some(choice) => {
                    let src_id = library.macros().id(source.as_ref()?.key())?;
                    let src_target = library.target::<kind::Macro>(src_id)?;
                    Some(vec![
                        Op::rename(src_target, decoded_name.clone(), Some(choice)),
                        Op::replace_macro_document(
                            Some(decoded_name.clone()),
                            decoded_name.clone(),
                            (**decoded).clone(),
                        ),
                    ])
                }
            },
        }
    }

    /// Commit a rename, asking first when its name is taken
    /// (`entities.md`): preview catches the refusal and the
    /// Overwrite/Clear prompt opens instead of an error report.
    pub(crate) fn commit_rename(&mut self, pending: &PendingRename, scope: &Path) -> bool {
        let Some(ops) = self.pending_rename_ops(pending, None) else {
            return false;
        };
        let taken = {
            let Some(writer) = self.core.library.handle.writer() else {
                self.core.report.error(
                    Path::root(),
                    "the library did not load, so nothing was saved".to_string(),
                );
                return false;
            };
            let live = LiveHolders {
                hotkey_tag_filters: &mut self.core.library.live_filters,
            };
            matches!(
                writer.preview(ops.clone(), &live),
                Err(CommitError::Taken(_) | CommitError::TagTaken(_))
            )
        };
        if taken {
            self.request_replace(pending.clone(), scope.clone());
            return false;
        }
        self.commit_rename_ops(ops, pending, None, scope)
    }

    /// Commit `pending` as answered by `replace`, asking first about the
    /// unsaved edits it would take with it.
    pub(crate) fn land_rename(
        &mut self,
        pending: &PendingRename,
        replace: Option<Replace>,
        scope: &Path,
    ) {
        if let Some(ops) = self.pending_rename_ops(pending, replace) {
            self.commit_rename_ops(ops, pending, replace, scope);
        }
    }

    fn commit_rename_ops(
        &mut self,
        ops: Vec<Op>,
        pending: &PendingRename,
        replace: Option<Replace>,
        scope: &Path,
    ) -> bool {
        let mut lost = self.lost_to(ops.clone());
        // The YAML is what is being saved.
        lost.retain(|edits| *edits != Edits::Macro(MacroEdits::Yaml));
        let library = self.core.library.handle.library();
        let tag = pending.tag_renamed(library);
        // So is the name typed for the tag, which is gone under its old one.
        let typed = tag.as_ref().map(|(from, _)| ListName::Tag(from.clone()));
        let typed = typed.filter(|of| self.macros.renamed().as_ref() == Some(of));
        if typed.is_some() {
            lost.retain(|edits| *edits != Edits::Macro(MacroEdits::Name));
        }
        let again = Then::Rename {
            pending: pending.clone(),
            replace,
            scope: scope.clone(),
        };
        if self.ask_first(lost, again) || !self.core.commit(ops, scope) {
            return false;
        }
        if typed.is_some() {
            self.macros.close_name();
        }
        if let Some((from, to)) = tag {
            self.follow_tag_submenu(&from, &to);
        }
        self.after_rename(pending);
        true
    }

    /// Keep the submenu of the group of tag `from` open once that is `to`.
    fn follow_tag_submenu(&mut self, from: &TagName, to: &TagName) {
        let from = Submenu::Group(group_key(from.key().segments()));
        if self.submenu == Some(from) {
            let outermost = to.key().segments().get(..1).unwrap_or_default();
            self.submenu = Some(Submenu::Group(group_key(outermost)));
        }
    }

    /// The unsaved edits of what `ops` would remove.
    pub(crate) fn lost_to(&mut self, ops: Vec<Op>) -> Vec<Edits> {
        let Some(writer) = self.core.library.handle.writer() else {
            return Vec::new();
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.core.library.live_filters,
        };
        let after = writer.preview(ops, &live);
        match after.map(|checked| checked.library().clone()) {
            Ok(after) => self.unsaved_gone_in(&after),
            // Refused, so nothing is lost; the commit says why.
            Err(_) => Vec::new(),
        }
    }

    /// Open the rename-onto prompt: its question and the
    /// references Clear clears, marked where Overwrite clears
    /// them too, from both answers' previews (`entities.md`).
    pub(crate) fn request_replace(&mut self, pending: PendingRename, scope: Path) {
        let Some((message, lines)) = self.replace_prompt_text(&pending) else {
            return;
        };
        self.opening(Surface::ReplacePrompt, None);
        self.pending_replace = Some(PendingReplace {
            path: scope,
            message,
            lines,
            rename: pending,
        });
    }

    /// The references `ops` would clear, one line each
    /// (`entities.md` prompt lines).
    fn cleared_lines(&mut self, ops: Vec<Op>) -> Option<Vec<String>> {
        let writer = self.core.library.handle.writer()?;
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.core.library.live_filters,
        };
        let checked = writer.preview(ops, &live).ok()?;
        Some(
            checked
                .report()
                .edits()
                .iter()
                .filter(|edit| edit.cleared)
                .map(|edit| edit.to_string())
                .collect(),
        )
    }

    fn replace_prompt_text(&mut self, pending: &PendingRename) -> Option<(String, Vec<String>)> {
        use sqyre_domain::EntityKind;
        let title = |kind: EntityKind| kind.spec().title;
        let title = match pending {
            PendingRename::Tag { .. } => "Tag",
            PendingRename::Macro { .. } | PendingRename::Yaml { .. } => title(EntityKind::Macro),
            PendingRename::Program { .. } => title(EntityKind::Program),
            PendingRename::Variant { .. } => title(EntityKind::Variant),
            PendingRename::Entity { entity, .. } => title(EntityKind::Of(entity.kind())),
            PendingRename::OverlayButton { .. } => {
                title(EntityKind::Of(ProgramEntityKind::OverlayButton))
            }
        };
        let new_name = match pending {
            PendingRename::Macro { to, .. } => to.as_str().to_string(),
            PendingRename::Program { to, .. } => to.as_str().to_string(),
            PendingRename::Tag { from, name } => from.with_last(name)?.as_str().to_string(),
            PendingRename::Variant { to, .. } => to.as_str().to_string(),
            PendingRename::Entity { to, .. } => to.clone(),
            PendingRename::OverlayButton { picked, .. } => picked.clone(),
            PendingRename::Yaml { decoded_name, .. } => decoded_name.as_str().to_string(),
        };
        let ow_ops = self.pending_rename_ops(pending, Some(Replace::Overwrite))?;
        let overwrite_cleared: HashSet<String> = self.cleared_lines(ow_ops)?.into_iter().collect();
        let cl_ops = self.pending_rename_ops(pending, Some(Replace::Clear))?;
        let lines: Vec<String> = self
            .cleared_lines(cl_ops)?
            .into_iter()
            .map(|line| {
                if overwrite_cleared.contains(&line) {
                    format!("{line} (Overwrite clears it too)")
                } else {
                    line
                }
            })
            .collect();
        Some((format!("{title} “{new_name}” already exists."), lines))
    }

    /// The replace prompt's answer: rebuild the rename under
    /// the choice and commit it as one step.
    pub(crate) fn confirm_replace(&mut self, choice: Replace) {
        if self
            .gate()
            .refuses(&self.core.report, replace_path(), "rename")
        {
            return;
        }
        let Some(pending) = self.pending_replace.take() else {
            return;
        };
        self.land_rename(&pending.rename, Some(choice), &pending.path);
    }

    /// The restore prompt's answer. The library and settings are then
    /// read again, as at startup.
    pub(crate) fn restore_backup(&mut self, mode: RestoreMode) {
        let refused = self
            .gate()
            .refuses(&self.core.report, restore_path(), "restore a backup");
        if refused {
            return;
        }
        // The restore keeps some of them, and none may land on top of it.
        self.core.settings.file().write_now();
        if !self.backup.restore(&self.core.report, mode) {
            return;
        }
        let data_dir = &self.core.library.data_dir;
        match Settings::load(data_dir) {
            Ok(settings) => {
                let store = SettingsStore::new(settings, data_dir, false);
                self.adopt_settings(store);
            }
            Err(error) => self
                .core
                .report
                .error(Path::root(), format!("Settings did not load: {error}")),
        }
        self.reload_library();
    }

    /// What a landed rename leaves behind it: a macro's inline editor
    /// closes, an overlay button's pick selects the new
    /// button, a YAML apply selects the decoded macro.
    fn after_rename(&mut self, pending: &PendingRename) {
        match pending {
            PendingRename::Macro { .. } => self.macros.close_name(),
            PendingRename::OverlayButton {
                program, picked, ..
            } => {
                let key = sqyre_domain::NameKey::of(picked);
                let library = self.core.library.handle.library();
                self.data.select_button(library, *program, &key);
            }
            PendingRename::Yaml { decoded_name, .. } => {
                if let Some(id) = self
                    .core
                    .library
                    .handle
                    .library()
                    .macros()
                    .id(decoded_name.key())
                {
                    self.macros.select_macro(&self.core, id);
                }
                self.macros.drop_edits(&self.core.report, MacroEdits::Yaml);
            }
            PendingRename::Program { .. }
            | PendingRename::Tag { .. }
            | PendingRename::Entity { .. }
            | PendingRename::Variant { .. } => {}
        }
        self.settle_title();
    }

    /// Make the title's name of what `path` names a field. A name half typed
    /// for another one is asked about first.
    pub(crate) fn rename_in_title(&mut self, path: &Path) {
        let at = path.without_fields();
        let Some(of) = self.titled().into_iter().find(|of| of.path() == at) else {
            return;
        };
        let again = Then::Do(Intent::Edited(path.clone()));
        if self.title.of() != Some(of)
            && self.title.is_dirty()
            && self.ask_first(vec![Edits::Title], again)
        {
            return;
        }
        if let Some(name) = of.name(self.core.library.handle.library()) {
            self.title.follow(of, &name);
            self.title.ask();
        }
    }

    /// Give what the title's field names the name typed in it.
    pub(crate) fn save_title(&mut self) {
        let Some(of) = self.title.of() else {
            return;
        };
        let library = self.core.library.handle.library();
        match of.renaming(library, &self.title.text) {
            Some(pending) => {
                self.commit_rename(&pending, &of.path());
            }
            None => self.title.close(),
        }
    }

    /// Close the title's field once its name is the one typed.
    pub(crate) fn settle_title(&mut self) {
        let library = self.core.library.handle.library();
        let name = self.title.of().and_then(|of| of.name(library));
        if name.is_some_and(|name| name == self.title.text.trim()) {
            self.title.close();
        }
    }
}
