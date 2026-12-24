//! The Data Editor draft: the open program or entity, and its save.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    kind, Atlas, EntityId, Item, Mask, OverlayButton, Point, ProgramMeta, SearchArea,
};
use sqyre_persist::{Library, Op, ProgramIconImage};

use crate::data::entities::selection_name;
use crate::data::window_picker::process_icon_png;
use crate::draft_slot::{OpenDraft, Rebased};
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::SqyreApp;

/// The Data Editor's one open draft: a program's meta or one program
/// entity, edited on the right (or, for a program, the centre).
pub(crate) enum DataDraft {
    Program(OpenDraft<ProgramMeta>),
    Item(OpenDraft<Item>),
    Point(OpenDraft<Point>),
    SearchArea(OpenDraft<SearchArea>),
    Mask(OpenDraft<Mask>),
    Atlas(OpenDraft<Atlas>),
    OverlayButton(Box<OpenDraft<OverlayButton>>),
}

/// The one expression for whichever kind of draft is open.
macro_rules! each {
    ($draft:expr, $open:ident => $do:expr) => {
        match $draft {
            DataDraft::Program($open) => $do,
            DataDraft::Item($open) => $do,
            DataDraft::Point($open) => $do,
            DataDraft::SearchArea($open) => $do,
            DataDraft::Mask($open) => $do,
            DataDraft::Atlas($open) => $do,
            DataDraft::OverlayButton($open) => $do,
        }
    };
}

impl DataDraft {
    /// Edit what `desired` names, when `library` holds it.
    fn open(library: &Library, desired: DataDesired) -> Option<Self> {
        Some(match desired {
            DataDesired::Program(id) => Self::Program(OpenDraft::new(library, id)?),
            DataDesired::Entity(selection) => match selection {
                DataSelection::Item(id) => Self::Item(OpenDraft::new(library, id)?),
                DataSelection::Point(id) => Self::Point(OpenDraft::new(library, id)?),
                DataSelection::SearchArea(id) => Self::SearchArea(OpenDraft::new(library, id)?),
                DataSelection::Mask(id) => Self::Mask(OpenDraft::new(library, id)?),
                DataSelection::Atlas(id) => Self::Atlas(OpenDraft::new(library, id)?),
                DataSelection::OverlayButton(id) => {
                    Self::OverlayButton(Box::new(OpenDraft::new(library, id)?))
                }
            },
        })
    }

    /// What it edits.
    pub(crate) fn edits(&self) -> DataDesired {
        DataDesired::Entity(match self {
            Self::Program(open) => return DataDesired::Program(open.id()),
            Self::Item(open) => DataSelection::Item(open.id()),
            Self::Point(open) => DataSelection::Point(open.id()),
            Self::SearchArea(open) => DataSelection::SearchArea(open.id()),
            Self::Mask(open) => DataSelection::Mask(open.id()),
            Self::Atlas(open) => DataSelection::Atlas(open.id()),
            Self::OverlayButton(open) => DataSelection::OverlayButton(open.id()),
        })
    }

    /// Its kind, as a message names it.
    pub(crate) fn noun(&self) -> &'static str {
        match self {
            Self::Program(_) => "program",
            Self::Item(_) => "item",
            Self::Point(_) => "point",
            Self::SearchArea(_) => "search area",
            Self::Mask(_) => "mask",
            Self::Atlas(_) => "atlas",
            Self::OverlayButton(_) => "overlay button",
        }
    }

    /// Whether it holds edits to save.
    pub(crate) fn is_dirty(&self) -> bool {
        each!(self, open => open.is_dirty())
    }

    /// Remeasure `is_dirty` after an edit.
    pub(crate) fn measure(&mut self) {
        each!(self, open => open.measure())
    }

    /// Follow a library change under the draft.
    pub(crate) fn rebase(&mut self, library: &Library) -> Rebased {
        each!(self, open => open.rebase(library))
    }

    /// The op that saves it.
    fn update(&self) -> Op {
        each!(self, open => Op::update(open.draft.clone()))
    }
}

/// What the Data Editor draft should hold right now.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum DataDesired {
    Program(EntityId<kind::Program>),
    Entity(DataSelection),
}

impl DataDesired {
    /// Its name as spelled, when `library` holds it.
    pub(crate) fn name(self, library: &Library) -> Option<String> {
        match self {
            Self::Program(id) => {
                let (name, _) = library.programs().by_id(id)?;
                Some(name.as_str().to_string())
            }
            Self::Entity(selection) => selection_name(library, selection),
        }
    }
}

impl SqyreApp {
    /// What the Data Editor draft should hold: the selected
    /// program's meta on the Programs tab, else the selected entity.
    pub(crate) fn desired_data(&self) -> Option<DataDesired> {
        match self.data_tab {
            DataTab::Programs => self.selected_program.map(DataDesired::Program),
            tab if tab.is_tool() => None,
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
            return;
        };
        if self
            .data_draft
            .as_ref()
            .is_some_and(|draft| draft.edits() == desired)
        {
            return;
        }
        let library = self.core.library.handle.library();
        self.data_draft = DataDraft::open(library, desired);
        match desired.name(library) {
            Some(name) if self.data_draft.is_some() => self.data_rename_text = name,
            _ => {
                if matches!(desired, DataDesired::Entity(_)) {
                    self.selected_data = None;
                }
            }
        }
    }

    /// Whether the Data Editor's form holds edits to save.
    pub(crate) fn data_dirty(&self) -> bool {
        self.data_draft.as_ref().is_some_and(DataDraft::is_dirty)
    }

    /// Remeasure `data_dirty` after an edit.
    pub(crate) fn measure_data(&mut self) {
        if let Some(draft) = &mut self.data_draft {
            draft.measure();
        }
    }

    /// Save the data draft as one commit (I1); a refused one leaves it
    /// as it is.
    pub(crate) fn save_data(&mut self) {
        let Some(draft) = self.data_draft.as_ref().filter(|draft| draft.is_dirty()) else {
            return;
        };
        let mut ops = vec![draft.update()];
        let scope = match draft {
            DataDraft::Program(open) => {
                // The icon the picked window handed over rides
                // the binding's save in the same commit; a new
                // binding with no icon drops the stale one.
                ops.extend(self.program_icon_op(
                    open.draft.target(),
                    &open.draft.value,
                    &open.base().process_path,
                ));
                program_path(open.id())
            }
            _ => self.data_scope(),
        };
        if self.core.commit(ops, &scope) {
            self.core.report.problems.lock().retain_not_at(&scope);
            self.data_draft = None;
            // The saved value moved: file-derived state (the
            // saved process icon's gate included) re-derives
            // on the next frame.
            self.data_derived_for = None;
            self.ensure_data_draft();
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
}
