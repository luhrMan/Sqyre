//! The Data Editor draft: the open program or entity, and its save.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    kind, Atlas, EntityId, EntityKind, EntityName, Item, Mask, OverlayButton, Point, ProgramMeta,
    SearchArea,
};
use sqyre_persist::{Library, Op, PngImage};
use sqyre_ports::ProcessIcon;
use sqyre_ui::{Path, Segment};

use super::entities::{name_in, selection_name, DataTarget};
use super::window_picker::process_icon_png;
use super::{DataEdits, VariantId};
use crate::confirms::PendingRename;
use crate::core::Core;
use crate::draft_slot::{OpenDraft, Rebased};
use crate::name_edit::NameEdit;
use crate::view::data::{program_path, DataSelection};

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
        let kind = match self.edits() {
            DataDesired::Program(_) => EntityKind::Program,
            DataDesired::Entity(entity) => EntityKind::Of(entity.kind()),
        };
        kind.spec().noun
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

/// The icon a listed or picked window had, with the path and title that
/// bind a program to it.
pub(crate) type WindowIcon = (String, String, Option<ProcessIcon>);

/// The one form on show: what it edits, and the names typed in it. All of
/// it belongs to the loaded library.
#[derive(Default)]
pub(super) struct Form {
    draft: Option<DataDraft>,
    name: NameEdit<DataDesired>,
    /// The icon variant being renamed in its row.
    variant_name: NameEdit<VariantId>,
}

/// The form's parts as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) draft: Option<&'a mut DataDraft>,
    pub(crate) dirty: bool,
    pub(crate) name: &'a mut String,
    pub(crate) renaming: &'a mut NameEdit<VariantId>,
}

impl Form {
    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self, core: &Core) {
        self.close(core);
        *self = Self::default();
    }

    /// Edit `wanted`, dropping what was edited until now. Whether that is
    /// another form than before.
    pub(super) fn follow(&mut self, core: &Core, wanted: Option<DataDesired>) -> bool {
        if wanted.is_some() && self.edits() == wanted {
            return false;
        }
        self.close(core);
        let library = core.library.handle.library();
        self.draft = wanted.and_then(|wanted| DataDraft::open(library, wanted));
        wanted.is_some()
    }

    /// Drop the draft, and the problems of its edits.
    pub(super) fn close(&mut self, core: &Core) {
        let Some(draft) = self.draft.take().filter(DataDraft::is_dirty) else {
            return;
        };
        let scope = match draft.edits() {
            DataDesired::Program(id) => Some(program_path(id)),
            // The selection may have moved on, so ask the library.
            DataDesired::Entity(entity) => core
                .library
                .handle
                .library()
                .programs()
                .entries()
                .find(|(_, _, program)| name_in(program, entity).is_some())
                .map(|(program, _, _)| entity.path(program)),
        };
        if let Some(scope) = scope {
            core.report.forget(&scope);
        }
    }

    /// Follow a library change under the draft: `scope` says when it
    /// changed under edits.
    pub(super) fn rebase(&mut self, core: &Core, scope: Path) {
        let library = core.library.handle.library();
        match self.draft.as_mut().map(|draft| draft.rebase(library)) {
            Some(Rebased::Moved) => {
                let noun = self.draft.as_ref().map_or("", DataDraft::noun);
                core.report.problems.lock().warning(
                    scope,
                    format!(
                        "This {noun} changed elsewhere; your edits still apply on top of the new version"
                    ),
                );
            }
            Some(Rebased::Gone) => self.draft = None,
            Some(Rebased::Same) | None => {}
        }
    }

    /// What it edits, as the form has it.
    pub(super) fn draft(&self) -> Option<&DataDraft> {
        self.draft.as_ref()
    }

    pub(super) fn edits(&self) -> Option<DataDesired> {
        self.draft.as_ref().map(DataDraft::edits)
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(DataDraft::is_dirty)
    }

    /// A field changed. An overlay button newly shown when an image is
    /// found looks for it as often as `core`'s settings say.
    pub(super) fn edited(&mut self, core: &Core, path: &Path) {
        if let (Some(Segment::Field("show_when_found")), Some(DataDraft::OverlayButton(open))) =
            (path.segments().last(), &mut self.draft)
        {
            if let Some(gate) = &mut open.draft.value.show_when_found {
                gate.interval = core.settings.value.overlay.gate_interval();
            }
        }
        self.measure();
    }

    /// Change the program whose form shows.
    pub(super) fn edit_program(&mut self, change: impl FnOnce(&mut ProgramMeta)) {
        if let Some(DataDraft::Program(open)) = &mut self.draft {
            change(&mut open.draft.value);
        }
        self.measure();
    }

    fn measure(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.measure();
        }
    }

    /// Save the draft as one commit (I1), at `scope`; a refused one leaves
    /// it as it is. Whether it landed. A program takes the icon of the
    /// window it was bound to with it.
    pub(super) fn save(
        &mut self,
        core: &mut Core,
        scope: Path,
        window: Option<&WindowIcon>,
    ) -> bool {
        let Some(draft) = self.draft.as_ref().filter(|draft| draft.is_dirty()) else {
            return false;
        };
        let mut ops = vec![draft.update()];
        if let DataDraft::Program(open) = draft {
            // The icon the picked window handed over rides
            // the binding's save in the same commit; a new
            // binding with no icon drops the stale one.
            ops.extend(program_icon_op(open, window));
        }
        let landed = core.commit(ops, &scope);
        if landed {
            core.report.forget(&scope);
            self.draft = None;
        }
        landed
    }

    /// Keep the names on what the form edits: `wanted`, and the icon
    /// variant `renamed` when its row still shows.
    pub(super) fn sync_names(
        &mut self,
        library: &Library,
        wanted: Option<DataDesired>,
        renamed: Option<DataTarget>,
    ) {
        match wanted.and_then(|of| Some((of, of.name(library)?))) {
            Some((of, name)) => self.name.follow(of, &name),
            None => self.name.close(),
        }
        let name = renamed.and_then(|target| target.name(library));
        match self.variant_name.of().zip(name) {
            Some((id, name)) => self.variant_name.follow(id, &name),
            None => self.variant_name.close(),
        }
    }

    /// Whose name the name field types.
    pub(super) fn named(&self) -> Option<DataDesired> {
        self.name.of()
    }

    /// The icon variant whose row types its name.
    pub(super) fn named_variant(&self) -> Option<VariantId> {
        self.variant_name.of()
    }

    /// Type a name for the icon variant `id`, from the one it has.
    pub(super) fn name_variant(&mut self, id: VariantId, name: &str) {
        self.variant_name.follow(id, name);
    }

    pub(super) fn close_variant_name(&mut self) {
        self.variant_name.close();
    }

    /// The rename of `target` to the name typed, unless that is its name.
    pub(super) fn renaming(&self, library: &Library, target: DataTarget) -> Option<PendingRename> {
        match target {
            DataTarget::Variant(_, item, id) => {
                let (current, ()) = library.variants(item)?.by_id(id)?;
                let to = EntityName::new(self.variant_name.text.trim());
                (current != &to).then_some(PendingRename::Variant { id, to })
            }
            DataTarget::Program(id) => {
                let (current, _) = library.programs().by_id(id)?;
                let to = EntityName::new(self.name.text.trim());
                (current != &to).then_some(PendingRename::Program { id, to })
            }
            // It has its macro's name, which its form picks.
            DataTarget::Entity(_, DataSelection::OverlayButton(_)) => None,
            DataTarget::Entity(_, entity) => {
                let to = self.name.text.trim();
                let current = selection_name(library, entity)?;
                let to = (current != to).then(|| to.to_string())?;
                Some(PendingRename::Entity { entity, to })
            }
        }
    }

    pub(super) fn is_unsaved(&self, edits: DataEdits) -> bool {
        match edits {
            DataEdits::Form => self.is_dirty(),
            DataEdits::Name => self.name.is_dirty(),
            DataEdits::VariantName => self.variant_name.is_dirty(),
        }
    }

    /// Whether `library` no longer holds what `edits` are of.
    pub(super) fn edits_gone_in(&self, edits: DataEdits, library: &Library) -> bool {
        let gone = |of: DataDesired| of.name(library).is_none();
        match edits {
            DataEdits::Form => self.edits().is_some_and(gone),
            DataEdits::Name => self.name.of().is_some_and(gone),
            DataEdits::VariantName => {
                let of = self.variant_name.of();
                of.is_some_and(|id| library.target::<kind::Variant>(id).is_none())
            }
        }
    }

    pub(super) fn drop_edits(&mut self, core: &Core, edits: DataEdits) {
        match edits {
            DataEdits::Form => self.close(core),
            DataEdits::Name => self.name.revert(),
            DataEdits::VariantName => self.variant_name.close(),
        }
    }

    /// `edits` in words, as a question names them.
    pub(super) fn describe_edits(&self, edits: DataEdits, library: &Library) -> String {
        match edits {
            DataEdits::Form => self.draft.as_ref().map_or(String::new(), |draft| {
                let name = draft.edits().name(library).unwrap_or_default();
                format!("{} “{name}”", draft.noun())
            }),
            DataEdits::Name => {
                let name = self.name.of().and_then(|of| of.name(library));
                format!("the name of “{}”", name.unwrap_or_default())
            }
            DataEdits::VariantName => {
                format!("the name of icon variant “{}”", self.variant_name.saved)
            }
        }
    }

    pub(super) fn view(&mut self) -> Shown<'_> {
        Shown {
            dirty: self.is_dirty(),
            draft: self.draft.as_mut(),
            name: &mut self.name.text,
            renaming: &mut self.variant_name,
        }
    }
}

/// The process-icon change a program save carries beside its
/// binding (`data-editor-forms.md`): the icon a listed or
/// picked window handed over for exactly this binding, encoded
/// as the program's icon file; a binding changed to a path with
/// no icon drops the stale file; an unchanged binding, or a
/// cleared one, leaves the file alone. An icon that will not
/// encode is noted and skipped — the binding still saves.
fn program_icon_op(open: &OpenDraft<ProgramMeta>, window: Option<&WindowIcon>) -> Option<Op> {
    let (target, meta) = (open.draft.target(), &open.draft.value);
    let path = meta.process_path.trim();
    if path.is_empty() {
        return None;
    }
    if let Some((window_path, window_title, Some(icon))) = window {
        if window_path == &meta.process_path && window_title == &meta.window_title {
            return match process_icon_png(icon) {
                Some(png) => Some(Op::set_program_icon(target, Some(PngImage::png(png)))),
                None => {
                    sqyre_ports::diag::note(
                        "could not encode a program's process icon; its binding saved without one",
                    );
                    None
                }
            };
        }
    }
    (open.base().process_path.trim() != path).then(|| Op::set_program_icon(target, None))
}
