//! The Data Editor draft: the open program or entity, its save, and what a
//! refused save restores.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    kind, Atlas, EntityId, Item, Mask, OverlayButton, Point, ProgramMeta, SearchArea,
};
use sqyre_persist::{Draft, Op, ProgramIconImage};

use crate::data::entities::selection_name;
use crate::data::window_picker::process_icon_png;
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::SqyreApp;

/// One Data Editor entity's wire bytes, for its draft-dirty measure
/// (a case-only rename counts, as everywhere).
fn value_wire_bytes<T: serde::Serialize>(value: &T) -> Vec<u8> {
    serde_yaml::to_string(value)
        .map(String::into_bytes)
        .unwrap_or_default()
}

/// The Data Editor's one open draft: a program's meta or one program
/// entity, edited on the right (or, for a program, the centre).
pub(crate) enum DataDraft {
    Program(Draft<ProgramMeta>),
    Item(Draft<Item>),
    Point(Draft<Point>),
    SearchArea(Draft<SearchArea>),
    Mask(Draft<Mask>),
    Atlas(Draft<Atlas>),
    OverlayButton(Box<Draft<OverlayButton>>),
}

/// What the Data Editor draft should hold right now.
#[derive(Clone, Copy)]
pub(crate) enum DataDesired {
    Program(EntityId<kind::Program>),
    Entity(DataSelection),
}

/// Whether `draft` already edits what `desired` names.
fn draft_matches(draft: &DataDraft, desired: &DataDesired) -> bool {
    match (draft, desired) {
        (DataDraft::Program(d), DataDesired::Program(id)) => d.target().id() == *id,
        (DataDraft::Item(d), DataDesired::Entity(DataSelection::Item(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Point(d), DataDesired::Entity(DataSelection::Point(id))) => {
            d.target().id() == *id
        }
        (DataDraft::SearchArea(d), DataDesired::Entity(DataSelection::SearchArea(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Mask(d), DataDesired::Entity(DataSelection::Mask(id))) => {
            d.target().id() == *id
        }
        (DataDraft::Atlas(d), DataDesired::Entity(DataSelection::Atlas(id))) => {
            d.target().id() == *id
        }
        (DataDraft::OverlayButton(d), DataDesired::Entity(DataSelection::OverlayButton(id))) => {
            d.target().id() == *id
        }
        _ => false,
    }
}

/// Build the draft `desired` needs from `library`, with its base
/// value and the entity's name as spelled.
pub(crate) fn build_data_draft(
    library: &sqyre_persist::Library,
    desired: &DataDesired,
) -> Option<(DataDraft, DataBase, String)> {
    match *desired {
        DataDesired::Program(id) => {
            let (name, _) = library.programs().by_id(id)?;
            let draft = library.draft::<ProgramMeta>(library.target::<kind::Program>(id)?)?;
            let base = DataBase::Program(draft.value.clone());
            Some((DataDraft::Program(draft), base, name.as_str().to_string()))
        }
        DataDesired::Entity(selection) => {
            let name = selection_name(library, selection)?;
            match selection {
                DataSelection::Item(id) => {
                    let draft = library.draft::<Item>(library.target::<kind::Item>(id)?)?;
                    let base = DataBase::Item(draft.value.clone());
                    Some((DataDraft::Item(draft), base, name))
                }
                DataSelection::Point(id) => {
                    let draft = library.draft::<Point>(library.target::<kind::Point>(id)?)?;
                    let base = DataBase::Point(draft.value.clone());
                    Some((DataDraft::Point(draft), base, name))
                }
                DataSelection::SearchArea(id) => {
                    let draft =
                        library.draft::<SearchArea>(library.target::<kind::SearchArea>(id)?)?;
                    let base = DataBase::SearchArea(draft.value.clone());
                    Some((DataDraft::SearchArea(draft), base, name))
                }
                DataSelection::Mask(id) => {
                    let draft = library.draft::<Mask>(library.target::<kind::Mask>(id)?)?;
                    let base = DataBase::Mask(draft.value.clone());
                    Some((DataDraft::Mask(draft), base, name))
                }
                DataSelection::Atlas(id) => {
                    let draft = library.draft::<Atlas>(library.target::<kind::Atlas>(id)?)?;
                    let base = DataBase::Atlas(draft.value.clone());
                    Some((DataDraft::Atlas(draft), base, name))
                }
                DataSelection::OverlayButton(id) => {
                    let draft = library
                        .draft::<OverlayButton>(library.target::<kind::OverlayButton>(id)?)?;
                    let base = DataBase::OverlayButton(Box::new(draft.value.clone()));
                    Some((DataDraft::OverlayButton(Box::new(draft)), base, name))
                }
            }
        }
    }
}

/// What a `DataDraft` edits, as the library last held it.
#[derive(Clone, PartialEq)]
pub(crate) enum DataBase {
    Program(ProgramMeta),
    Item(Item),
    Point(Point),
    SearchArea(SearchArea),
    Mask(Mask),
    Atlas(Atlas),
    OverlayButton(Box<OverlayButton>),
}

impl SqyreApp {
    /// Load the YAML Builder's text for the current selection when it
    /// changed (a loaded macro's document, a broken macro as written,
    /// or a blank document to import).
    /// What the Data Editor draft should hold: the selected
    /// program's meta on the Programs tab, else the selected entity.
    pub(crate) fn desired_data(&self) -> Option<DataDesired> {
        match self.data_tab {
            DataTab::Programs => self.selected_program.map(DataDesired::Program),
            _ => self
                .selected_data
                .filter(|sel| sel.tab() == self.data_tab)
                .map(DataDesired::Entity),
        }
    }

    /// Open the draft the selection needs, rebuilding it when the
    /// selection (or tab) moved to another entity. The rename text
    /// syncs to the entity's name on every rebuild.
    pub(crate) fn ensure_data_draft(&mut self) {
        let Some(desired) = self.desired_data() else {
            self.data_draft = None;
            self.data_base = None;
            self.data_dirty = false;
            return;
        };
        if self
            .data_draft
            .as_ref()
            .is_some_and(|draft| draft_matches(draft, &desired))
        {
            return;
        }
        let library = self.core.library.handle.library().clone();
        let built = build_data_draft(&library, &desired);
        match built {
            Some((draft, base, name)) => {
                self.data_draft = Some(draft);
                self.data_base = Some(base);
                self.data_rename_text = name;
                self.recompute_data_dirty();
            }
            None => {
                self.data_draft = None;
                self.data_base = None;
                self.data_dirty = false;
                if matches!(desired, DataDesired::Entity(_)) {
                    self.selected_data = None;
                }
            }
        }
    }

    /// Whether the data draft's wire bytes differ from its base's.
    pub(crate) fn recompute_data_dirty(&mut self) {
        self.data_dirty = match (&self.data_draft, &self.data_base) {
            (Some(DataDraft::Program(d)), Some(DataBase::Program(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Item(d)), Some(DataBase::Item(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Point(d)), Some(DataBase::Point(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::SearchArea(d)), Some(DataBase::SearchArea(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Mask(d)), Some(DataBase::Mask(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::Atlas(d)), Some(DataBase::Atlas(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b)
            }
            (Some(DataDraft::OverlayButton(d)), Some(DataBase::OverlayButton(b))) => {
                value_wire_bytes(&d.value) != value_wire_bytes(b.as_ref())
            }
            _ => false,
        };
    }

    /// Save the data draft as one `Update` commit (I1), restoring the
    /// edits onto a fresh draft when the commit is refused.
    pub(crate) fn save_data(&mut self) {
        if !self.data_dirty {
            return;
        }
        let Some(draft) = self.data_draft.take() else {
            return;
        };
        let (ops, scope, edited) = match draft {
            DataDraft::Program(d) => {
                let id = d.target().id();
                let edited = DataBase::Program(d.value.clone());
                let prev_path = match &self.data_base {
                    Some(DataBase::Program(base)) => base.process_path.clone(),
                    _ => String::new(),
                };
                // The icon the picked window handed over rides
                // the binding's save in the same commit; a new
                // binding with no icon drops the stale one.
                let icon_op = self.program_icon_op(d.target(), &d.value, &prev_path);
                let mut ops = vec![Op::update(d)];
                if let Some(icon_op) = icon_op {
                    ops.push(icon_op);
                }
                (ops, program_path(id), edited)
            }
            DataDraft::Item(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Item(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Point(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Point(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::SearchArea(d) => {
                let scope = self.data_scope();
                let edited = DataBase::SearchArea(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Mask(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Mask(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::Atlas(d) => {
                let scope = self.data_scope();
                let edited = DataBase::Atlas(d.value.clone());
                (vec![Op::update(d)], scope, edited)
            }
            DataDraft::OverlayButton(d) => {
                let scope = self.data_scope();
                let edited = DataBase::OverlayButton(Box::new(d.value.clone()));
                (vec![Op::update(*d)], scope, edited)
            }
        };
        match self.commit_ops(ops, &scope) {
            true => {
                self.core.report.problems.lock().retain_not_at(&scope);
                self.data_base = None;
                // The saved value moved: file-derived state (the
                // saved process icon's gate included) re-derives
                // on the next frame.
                self.data_derived_for = None;
                self.refresh_derived();
                self.ensure_data_draft();
            }
            false => self.restore_data_draft(edited),
        }
    }

    /// The process-icon change a program save carries beside its
    /// binding (`data-editor-forms.md`): the icon a listed or
    /// picked window handed over for exactly this binding, encoded
    /// as the program's icon file; a binding changed to a path with
    /// no icon drops the stale file; an unchanged binding, or a
    /// cleared one, leaves the file alone. An icon that will not
    /// encode is noted and skipped — the binding still saves.
    fn program_icon_op(
        &self,
        target: sqyre_persist::Target<kind::Program>,
        meta: &ProgramMeta,
        prev_path: &str,
    ) -> Option<Op> {
        let path = meta.process_path.trim();
        if path.is_empty() {
            return None;
        }
        if let Some((window_path, window_title, Some(icon))) = &self.program_window_icon {
            if window_path == &meta.process_path && window_title == &meta.window_title {
                return match process_icon_png(icon) {
                    Some(png) => Some(Op::set_program_icon(
                        target,
                        Some(ProgramIconImage::png(png)),
                    )),
                    None => {
                        sqyre_ports::diag::note(
                            "could not encode a program's process icon; its binding saved without one",
                        );
                        None
                    }
                };
            }
        }
        (prev_path.trim() != path).then(|| Op::set_program_icon(target, None))
    }

    /// Put refused edits back onto a fresh draft over the unchanged
    /// library value (the action/meta drafts' pattern).
    fn restore_data_draft(&mut self, edited: DataBase) {
        let library = self.core.library.handle.library().clone();
        let restored = match edited {
            DataBase::Program(value) => self
                .selected_program
                .and_then(|id| library.target::<kind::Program>(id))
                .and_then(|target| library.draft::<ProgramMeta>(target))
                .map(|mut fresh| {
                    let base = DataBase::Program(fresh.value.clone());
                    fresh.value = value;
                    (DataDraft::Program(fresh), base)
                }),
            DataBase::Item(value) => match self.selected_data {
                Some(DataSelection::Item(id)) => library
                    .target::<kind::Item>(id)
                    .and_then(|target| library.draft::<Item>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Item(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Item(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Point(value) => match self.selected_data {
                Some(DataSelection::Point(id)) => library
                    .target::<kind::Point>(id)
                    .and_then(|target| library.draft::<Point>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Point(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Point(fresh), base)
                    }),
                _ => None,
            },
            DataBase::SearchArea(value) => match self.selected_data {
                Some(DataSelection::SearchArea(id)) => library
                    .target::<kind::SearchArea>(id)
                    .and_then(|target| library.draft::<SearchArea>(target))
                    .map(|mut fresh| {
                        let base = DataBase::SearchArea(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::SearchArea(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Mask(value) => match self.selected_data {
                Some(DataSelection::Mask(id)) => library
                    .target::<kind::Mask>(id)
                    .and_then(|target| library.draft::<Mask>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Mask(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Mask(fresh), base)
                    }),
                _ => None,
            },
            DataBase::Atlas(value) => match self.selected_data {
                Some(DataSelection::Atlas(id)) => library
                    .target::<kind::Atlas>(id)
                    .and_then(|target| library.draft::<Atlas>(target))
                    .map(|mut fresh| {
                        let base = DataBase::Atlas(fresh.value.clone());
                        fresh.value = value;
                        (DataDraft::Atlas(fresh), base)
                    }),
                _ => None,
            },
            DataBase::OverlayButton(value) => match self.selected_data {
                Some(DataSelection::OverlayButton(id)) => library
                    .target::<kind::OverlayButton>(id)
                    .and_then(|target| library.draft::<OverlayButton>(target))
                    .map(|mut fresh| {
                        let base = DataBase::OverlayButton(Box::new(fresh.value.clone()));
                        fresh.value = *value;
                        (DataDraft::OverlayButton(Box::new(fresh)), base)
                    }),
                _ => None,
            },
        };
        if let Some((draft, base)) = restored {
            self.data_draft = Some(draft);
            self.data_base = Some(base);
            self.recompute_data_dirty();
        }
    }
}
