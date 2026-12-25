//! The Data Editor: which program and which of its entities are selected,
//! and the parts that show them.

pub(crate) mod draft;
pub(crate) mod entities;
pub(crate) mod images;
pub(crate) mod lists;
pub(crate) mod tools;
pub(crate) mod window_picker;

use sqyre_domain::{kind, Coordinates, EntityId, EntityName, Resolution};
use sqyre_persist::{Library, Op, UiSettings};
use sqyre_ui::{Command, Path, Segment};

use crate::core::{Core, LibraryData};
use crate::gate::Gate;
use crate::view::data::{program_path, DataSelection, DataTab};
use entities::{data_target_at, name_in, DataTarget};
use lists::{active_bucket, Lists};

type ProgramId = EntityId<kind::Program>;
type VariantId = EntityId<kind::Variant>;

/// The Data Editor. Its parts are told what is selected.
pub(crate) struct DataPage {
    tab: DataTab,
    selection: Selection,
    lists: Lists,
}

/// What is selected on the page. It belongs to the loaded library; a
/// reload starts it anew.
#[derive(Clone, Debug, Default, PartialEq)]
struct Selection {
    program: Option<ProgramId>,
    /// A program that does not load, by its typed name.
    broken: Option<EntityName<kind::Program>>,
    entity: Option<DataSelection>,
    /// The icon variant of the selected item that is shown.
    variant: Option<VariantId>,
}

/// What the page shows, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    tab: DataTab,
    selection: Selection,
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) tab: DataTab,
    pub(crate) lists: lists::Shown<'a>,
    /// The selected program that does not load: its name and why.
    pub(crate) broken: Option<(String, String)>,
    pub(crate) selected_path: Option<Path>,
    pub(crate) program_selected: bool,
    pub(crate) selected_variant: Option<VariantId>,
}

impl DataPage {
    pub(crate) fn new(ui: &UiSettings) -> Self {
        Self {
            tab: DataTab::Programs,
            selection: Selection::default(),
            lists: Lists::new(ui),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self) {
        self.selection = Selection::default();
        self.lists.reload();
    }

    /// Take the item list's order from other settings.
    pub(crate) fn follow_settings(&mut self, ui: &UiSettings) {
        self.lists.follow_settings(ui);
    }

    /// Follow a library change: a selected program that is gone gives way
    /// to the first one, and an entity its program no longer holds is not
    /// selected any more. Whether either was gone.
    pub(crate) fn follow_selection(&mut self, library: &Library) -> bool {
        let Selection {
            program,
            broken,
            entity,
            ..
        } = &mut self.selection;
        broken.take_if(|name| !library.broken_programs().iter().any(|b| b.name() == name));
        let programs = library.programs();
        let held = program.and_then(|id| programs.by_id(id));
        if broken.is_none() && held.is_none() {
            *program = programs.entries().next().map(|(id, _, _)| id);
            *entity = None;
            return true;
        }
        let gone = entity
            .take_if(|entity| held.is_some_and(|(_, program)| name_in(program, *entity).is_none()));
        gone.is_some()
    }

    /// List the programs and the tab's entities again.
    pub(crate) fn rebuild_lists(&mut self, core: &Core) {
        self.rebuild_programs(core);
        self.rebuild_entities(core);
    }

    /// List the programs again: with a library change, another selection or
    /// tab, or other settings.
    pub(crate) fn rebuild_programs(&mut self, core: &Core) {
        self.lists
            .rebuild_programs(core, self.tab, self.selection.program);
    }

    fn rebuild_entities(&mut self, core: &Core) {
        self.lists
            .rebuild_entities(core, self.tab, self.selection.program);
    }

    /// Mark the lists with the problems at their rows.
    pub(crate) fn mark_problems(&mut self, core: &Core) {
        self.lists.mark_problems(core);
    }

    pub(crate) fn tab(&self) -> DataTab {
        self.tab
    }

    /// The selected program, when one that loads is.
    pub(crate) fn program(&self) -> Option<ProgramId> {
        self.selection.program
    }

    /// The selected entity.
    pub(crate) fn entity(&self) -> Option<DataSelection> {
        self.selection.entity
    }

    /// The icon variant that is shown of the selected item.
    pub(crate) fn variant(&self) -> Option<DataTarget> {
        let Some(DataSelection::Item(item)) = self.selection.entity else {
            return None;
        };
        let (program, variant) = self.selection.program.zip(self.selection.variant)?;
        Some(DataTarget::Variant(program, item, variant))
    }

    /// The entity under the pointer in the tab's list.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn hovered(&self) -> Option<DataSelection> {
        self.lists.hovered()
    }

    /// Where the form on show is commanded and reported at.
    pub(crate) fn scope(&self) -> Path {
        match (self.selection.program, self.selection.entity) {
            (Some(program), Some(entity)) => entity.path(program),
            (Some(program), None) => program_path(program),
            (None, _) => Path::root(),
        }
    }

    /// The recording of the selected program's places that the page lists
    /// and edits.
    pub(crate) fn recording<'a>(
        &self,
        data: &'a LibraryData,
    ) -> Option<(Resolution, &'a Coordinates)> {
        let library = data.handle.library();
        let (_, program) = library.programs().by_id(self.selection.program?)?;
        let bucket = active_bucket(program, data.primary)?;
        Some((bucket, program.coordinates.get(&bucket)?))
    }

    /// Select the program, entity or icon variant `path` names. Whether it
    /// names one.
    pub(crate) fn select(&mut self, core: &Core, path: &Path) -> bool {
        let last = path.segments().last().copied();
        if let Some(entity) = last.and_then(DataSelection::at) {
            if let Some(program) = path.program_id().or(self.selection.program) {
                self.select_entity(core, program, entity);
            }
            return true;
        }
        match last {
            Some(Segment::Variant(_)) => {
                if let Some(DataTarget::Variant(program, item, variant)) = data_target_at(path) {
                    let item = DataSelection::Item(item);
                    self.selection = Selection {
                        program: Some(program),
                        broken: None,
                        entity: Some(item),
                        variant: Some(variant),
                    };
                    self.go_to_tab_of(item);
                }
                true
            }
            Some(Segment::Program(id)) => {
                if self.selection.program != Some(id) || self.selection.broken.is_some() {
                    self.select_program(id);
                    self.rebuild_lists(core);
                }
                true
            }
            _ => false,
        }
    }

    fn select_program(&mut self, id: ProgramId) {
        self.selection = Selection {
            program: Some(id),
            ..Selection::default()
        };
    }

    fn select_entity(&mut self, core: &Core, program: ProgramId, entity: DataSelection) {
        let selection = &mut self.selection;
        let changed = selection.entity != Some(entity) || selection.program != Some(program);
        selection.program = Some(program);
        selection.broken = None;
        selection.entity = Some(entity);
        self.go_to_tab_of(entity);
        if changed {
            self.selection.variant = None;
            self.rebuild_lists(core);
        }
    }

    /// Go to the tab of `entity`, unless the one on show lists it too.
    fn go_to_tab_of(&mut self, entity: DataSelection) {
        if !self.tab.lists(entity) {
            self.tab = entity.tab();
        }
    }

    /// Select the program in the list's row `index`, when it is one that
    /// does not load: the Programs tab says why.
    pub(crate) fn select_broken(&mut self, index: usize) {
        if let Some(name) = self.lists.broken_at(index) {
            self.selection = Selection {
                broken: Some(name),
                ..Selection::default()
            };
            self.tab = DataTab::Programs;
            self.lists.clear_entities();
        }
    }

    /// Show `tab`, with what is selected if it lists that.
    pub(crate) fn show_tab(&mut self, core: &Core, tab: DataTab) {
        self.tab = tab;
        if self.selection.entity.is_some_and(|held| !tab.lists(held)) {
            self.selection.entity = None;
            self.selection.variant = None;
        }
        self.rebuild_lists(core);
    }

    /// Go to `tab` to make an entity there: the lists follow what is made.
    pub(crate) fn go_to_tab(&mut self, tab: DataTab) {
        self.tab = tab;
    }

    /// Select what a commit just made; the lists follow with the refresh.
    fn select_new(&mut self, made: DataTarget) {
        match made {
            DataTarget::Program(id) => self.select_program(id),
            DataTarget::Entity(_, entity) => {
                self.selection.entity = Some(entity);
                self.selection.variant = None;
                self.tab = entity.tab();
            }
            DataTarget::Variant(_, _, id) => self.selection.variant = Some(id),
        }
    }

    /// Select the overlay button of the macro `named`, which a commit just
    /// put in place of the selected one.
    pub(crate) fn select_button(
        &mut self,
        library: &Library,
        program: ProgramId,
        named: &sqyre_domain::NameKey,
    ) {
        let program = library.programs().by_id(program);
        let button = program.and_then(|(_, program)| program.overlay_buttons.id(named));
        if let Some(button) = button {
            self.selection.entity = Some(DataSelection::OverlayButton(button));
        }
    }

    /// Make a program and select it.
    pub(crate) fn new_program(&mut self, core: &mut Core) {
        if let Some(made) = entities::new_program(core) {
            self.select_new(made);
        }
    }

    /// Make an entity of the tab's kind in the selected program and select
    /// it. `path` is where it was asked for.
    pub(crate) fn new_entity(&mut self, core: &mut Core, path: &Path) {
        let Some(program) = self.selection.program else {
            core.report.error(path.clone(), "Select a program first");
            return;
        };
        let kind = self.tab.entity_kind();
        let made = kind.and_then(|kind| entities::new_entity(core, path, program, kind));
        if let Some(made) = made {
            self.select_new(made);
        }
    }

    /// Copy `target`, beside it, and select the copy.
    pub(crate) fn duplicate(&mut self, core: &mut Core, target: DataTarget) {
        if let Some(made) = entities::duplicate(core, target) {
            self.select_new(made);
        }
    }

    /// Whether `command` can act on what `path` names on the page. A tool
    /// changes nothing it lists.
    pub(crate) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        gate: &Gate,
    ) -> bool {
        let can = if path.has_field("broken-program") {
            // Deleting is all a program that does not load offers.
            command == Command::Delete && self.selection.broken.is_some()
        } else {
            let target = data_target_at(path).filter(|_| !self.tab.is_tool());
            target.is_some_and(|target| target.allows(command, library))
        };
        can && gate.may_change()
    }

    /// Deleting what `path` names on the page, and the question to ask
    /// first.
    pub(crate) fn delete_op(&self, library: &Library, path: &Path) -> Option<(Op, String)> {
        if path.has_field("broken-program") {
            let name = self.selection.broken.clone()?;
            let question = format!("Delete program {}?", name.as_str());
            return Some((Op::delete_broken_program(name), question));
        }
        if path.has_field("mask-image-remove") {
            let Some(DataSelection::Mask(mask)) = self.selection.entity else {
                return None;
            };
            return entities::remove_mask_image(library, mask);
        }
        data_target_at(path)?.delete_op(library)
    }

    /// Whether `path` is a list's search row, whose list then follows.
    pub(crate) fn searched(&mut self, core: &mut Core, path: &Path) -> bool {
        if !path.has_field("search") {
            return false;
        }
        if path.has_named("list") {
            self.rebuild_programs(core);
        } else {
            self.lists.keep_sort(&mut core.settings.value.ui, self.tab);
            self.rebuild_entities(core);
        }
        true
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            tab: self.tab,
            selection: self.selection.clone(),
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(crate) fn go_to(&mut self, place: Place) {
        self.tab = place.tab;
        self.selection = place.selection;
    }

    pub(crate) fn view(&mut self, library: &Library, ui: &UiSettings) -> Shown<'_> {
        let Selection {
            program,
            entity,
            broken,
            variant,
        } = &self.selection;
        let broken = broken.as_ref().and_then(|name| {
            let mut broken = library.broken_programs().iter();
            let found = broken.find(|held| held.name() == name)?;
            Some((name.as_str().to_string(), found.error().to_string()))
        });
        Shown {
            tab: self.tab,
            broken,
            selected_path: entity.zip(*program).map(|(held, id)| held.path(id)),
            program_selected: program.is_some(),
            selected_variant: *variant,
            lists: self.lists.view(self.tab, &self.selection, ui),
        }
    }
}
