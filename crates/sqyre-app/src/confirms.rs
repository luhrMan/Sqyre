//! Changes that ask first: deletes, and renames onto a taken name.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{kind, EntityId, EntityName, Macro, OverlayButton, ProgramEntityKind};
use sqyre_persist::{InProgram, LiveHolders, Op, Replace};
use sqyre_ui::{Path, Segment};

use crate::data::entities::{data_target_at, selection_name, DataTarget};
use crate::surfaces::Surface;
use crate::unsaved::{Edits, Then};
use crate::view::data::DataSelection;
use crate::view::overlays::{push_listed, replace_path};
use crate::SqyreApp;

/// A delete the user asked for, waiting on its confirm prompt. The ops
/// are rebuilt from the path on confirm and previewed again there.
pub(crate) struct PendingDelete {
    pub(crate) path: Path,
    pub(crate) message: String,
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
    Variant {
        id: EntityId<kind::Variant>,
        to: EntityName<kind::Variant>,
    },
    Entity {
        target: DataTarget,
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

/// The rename-onto prompt showing (its question and reference
/// lines, built from both answers' previews at request time).
pub(crate) struct PendingReplace {
    pub(crate) path: Path,
    pub(crate) message: String,
    pub(crate) lines: Vec<String>,
    pub(crate) rename: PendingRename,
}

impl SqyreApp {
    pub(crate) fn rename_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let new_name = EntityName::<kind::Macro>::new(self.macro_name.text.trim().to_string());
        let library = self.core.library.handle.library();
        let Some((current, _)) = library.macros().by_id(id) else {
            return;
        };
        if current.as_str() == new_name.as_str() {
            return;
        }
        let pending = PendingRename::Macro { id, to: new_name };
        let scope = Path::macro_(id);
        self.commit_rename(&pending, &scope);
    }

    /// The delete `path` asks for, with its prompt's first line:
    /// a loaded or broken macro or program, a program entity, or an
    /// icon variant. `None` when the path names none of them.
    pub(crate) fn delete_ops_for(&self, path: &Path) -> Option<(Vec<Op>, String)> {
        if path
            .segments()
            .iter()
            .any(|s| matches!(s, Segment::Action(_)))
        {
            return self.delete_actions_ops(path);
        }
        let (op, message) = self.delete_op_for(path)?;
        Some((vec![op], message))
    }

    /// Deleting the actions `path` stands for.
    fn delete_actions_ops(&self, path: &Path) -> Option<(Vec<Op>, String)> {
        let library = self.core.library.handle.library();
        let actions = self.actions_at(path);
        let message = match actions[..] {
            [] => return None,
            [action] => format!("Delete action {}?", action.display_name()),
            _ => format!("Delete {} actions?", actions.len()),
        };
        let targets = actions.iter().map(|a| library.target::<kind::Action>(a.id));
        let ops: Option<Vec<Op>> = targets.map(|t| Some(Op::delete(t?))).collect();
        Some((ops?, message))
    }

    fn delete_op_for(&self, path: &Path) -> Option<(Op, String)> {
        let has_field = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
        };
        let library = self.core.library.handle.library();
        if has_field("broken-program") {
            let name = self.selected_broken_program.clone()?;
            return Some((
                Op::delete_broken_program(name.clone()),
                format!("Delete program {}?", name.as_str()),
            ));
        }
        if has_field("broken") {
            let name = self.selected_broken.clone()?;
            return Some((
                Op::delete_broken_macro(name.clone()),
                format!("Delete macro {}?", name.as_str()),
            ));
        }
        if has_field("mask-image-remove") {
            let (Some(_program), Some(DataSelection::Mask(id))) =
                (self.selected_program, self.selected_data)
            else {
                return None;
            };
            let name = selection_name(library, DataSelection::Mask(id))?;
            let target = library.target::<kind::Mask>(id)?;
            return Some((
                Op::set_mask_image(target, None),
                format!(
                    "Remove the mask image for “{name}”? Searches fall back to the shape settings."
                ),
            ));
        }
        if let Some(target) = data_target_at(path) {
            return match target {
                DataTarget::Program(id) => {
                    let (name, _) = library.programs().by_id(id)?;
                    let target = library.target::<kind::Program>(id)?;
                    Some((
                        Op::delete(target),
                        format!("Delete program {}?", name.as_str()),
                    ))
                }
                DataTarget::Item(_, id) => {
                    let name = selection_name(library, DataSelection::Item(id))?;
                    let target = library.target::<kind::Item>(id)?;
                    Some((Op::delete(target), format!("Delete item {name}?")))
                }
                DataTarget::Point(_, id) => {
                    let name = selection_name(library, DataSelection::Point(id))?;
                    let target = library.target::<kind::Point>(id)?;
                    Some((Op::delete(target), format!("Delete point {name}?")))
                }
                DataTarget::SearchArea(_, id) => {
                    let name = selection_name(library, DataSelection::SearchArea(id))?;
                    let target = library.target::<kind::SearchArea>(id)?;
                    Some((Op::delete(target), format!("Delete search area {name}?")))
                }
                DataTarget::Mask(_, id) => {
                    let name = selection_name(library, DataSelection::Mask(id))?;
                    let target = library.target::<kind::Mask>(id)?;
                    Some((Op::delete(target), format!("Delete mask {name}?")))
                }
                DataTarget::Atlas(_, id) => {
                    let name = selection_name(library, DataSelection::Atlas(id))?;
                    let target = library.target::<kind::Atlas>(id)?;
                    Some((Op::delete(target), format!("Delete atlas {name}?")))
                }
                DataTarget::OverlayButton(_, id) => {
                    let name = selection_name(library, DataSelection::OverlayButton(id))?;
                    let target = library.target::<kind::OverlayButton>(id)?;
                    Some((Op::delete(target), format!("Delete overlay button {name}?")))
                }
                DataTarget::Variant(_, item, id) => {
                    let (name, ()) = library.variants(item)?.by_id(id)?;
                    let target = library.target::<kind::Variant>(id)?;
                    Some((
                        Op::delete(target),
                        format!("Delete icon variant {}?", name.as_str()),
                    ))
                }
            };
        }
        if let Some(variable_id) = path.segments().iter().find_map(|segment| match segment {
            Segment::Variable(id) => Some(*id),
            _ => None,
        }) {
            let target = library.target::<kind::Variable>(variable_id)?;
            let name = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .and_then(|(_, macro_)| macro_.variable_decls.by_id(variable_id))
                .map(|(name, _)| name.as_str().to_string())
                .unwrap_or_else(|| "variable".to_string());
            return Some((Op::delete(target), format!("Delete variable {name}?")));
        }
        let macro_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Macro(id) => Some(*id),
            _ => None,
        })?;
        let (name, _) = library.macros().by_id(macro_id)?;
        let target = library.target::<kind::Macro>(macro_id)?;
        Some((
            Op::delete(target),
            format!("Delete macro {}?", name.as_str()),
        ))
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

    /// The prompt's confirm: rebuild the delete's op from the pending
    /// path and commit it as one step (re-previewed inside the commit).
    pub(crate) fn confirm_delete(&mut self, path: &Path) {
        if self.refused_by_run(path.clone(), "delete") {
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
            PendingRename::Variant { id, to } => Some(vec![Op::rename(
                library.target::<kind::Variant>(*id)?,
                to.clone(),
                replace,
            )]),
            PendingRename::Entity { target, to } => {
                let selection = target.selection()?;
                if selection_name(library, selection).as_deref() == Some(to.as_str()) {
                    return None;
                }
                let op = match target {
                    DataTarget::Item(_, id) => Op::rename(
                        library.target::<kind::Item>(*id)?,
                        EntityName::new(to.clone()),
                        replace,
                    ),
                    DataTarget::Point(_, id) => Op::rename(
                        library.target::<kind::Point>(*id)?,
                        EntityName::new(to.clone()),
                        replace,
                    ),
                    DataTarget::SearchArea(_, id) => Op::rename(
                        library.target::<kind::SearchArea>(*id)?,
                        EntityName::new(to.clone()),
                        replace,
                    ),
                    DataTarget::Mask(_, id) => Op::rename(
                        library.target::<kind::Mask>(*id)?,
                        EntityName::new(to.clone()),
                        replace,
                    ),
                    DataTarget::Atlas(_, id) => Op::rename(
                        library.target::<kind::Atlas>(*id)?,
                        EntityName::new(to.clone()),
                        replace,
                    ),
                    _ => return None,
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
                Err(sqyre_persist::CommitError::Taken(_))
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
        lost.retain(|edits| *edits != Edits::Yaml);
        let again = Then::Rename {
            pending: pending.clone(),
            replace,
            scope: scope.clone(),
        };
        if self.ask_first(lost, again) || !self.core.commit(ops, scope) {
            return false;
        }
        self.after_rename(pending);
        true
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
        let kind = match pending {
            PendingRename::Macro { .. } | PendingRename::Yaml { .. } => EntityKind::Macro,
            PendingRename::Program { .. } => EntityKind::Program,
            PendingRename::Variant { .. } => EntityKind::Variant,
            PendingRename::Entity { target, .. } => target.kind(),
            PendingRename::OverlayButton { .. } => EntityKind::Of(ProgramEntityKind::OverlayButton),
        };
        let new_name = match pending {
            PendingRename::Macro { to, .. } => to.as_str().to_string(),
            PendingRename::Program { to, .. } => to.as_str().to_string(),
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
        Some((
            format!(
                "{} “{}” already exists. Overwrite replaces it and keeps the references \
                 that still fit; Clear replaces it and clears every reference to it.",
                kind.spec().title,
                new_name
            ),
            lines,
        ))
    }

    /// The replace prompt's answer: rebuild the rename under
    /// the choice and commit it as one step.
    pub(crate) fn confirm_replace(&mut self, choice: Replace) {
        if self.refused_by_run(replace_path(), "rename") {
            return;
        }
        let Some(pending) = self.pending_replace.take() else {
            return;
        };
        self.land_rename(&pending.rename, Some(choice), &pending.path);
    }

    /// What a landed rename leaves behind it: a variant's inline
    /// editor closes, an overlay button's pick selects the new
    /// button, a YAML apply selects the decoded macro.
    fn after_rename(&mut self, pending: &PendingRename) {
        match pending {
            PendingRename::Variant { .. } => {
                self.variant_name.close();
            }
            PendingRename::OverlayButton {
                program, picked, ..
            } => {
                let key = sqyre_domain::NameKey::of(picked);
                let library = self.core.library.handle.library().clone();
                if let Some((_, program_value)) = library.programs().by_id(*program) {
                    if let Some(new_id) = program_value.overlay_buttons.id(&key) {
                        self.selected_data = Some(DataSelection::OverlayButton(new_id));
                    }
                }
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
                    self.select_macro(id);
                }
                self.close_yaml();
            }
            _ => {}
        }
    }
}
