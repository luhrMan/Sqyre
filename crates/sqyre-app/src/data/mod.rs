//! The Data Editor: which program and which of its entities are selected,
//! and the parts that show them.

mod atlas;
mod button;
pub(crate) mod draft;
pub(crate) mod entities;
mod image_picker;
pub(crate) mod images;
pub(crate) mod lists;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod outline;
mod page_view;
pub(crate) mod tools;
mod window_picker;

use sqyre_domain::{kind, Coordinates, EntityId, EntityName, ImageSearch, Resolution};
use sqyre_persist::{Library, Op, UiSettings};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::DesktopRect;
use sqyre_ports::WindowBinding;
use sqyre_ui::{Command, Path, Segment};

use crate::confirms::PendingRename;
use crate::core::{Core, LibraryData, Platform};
use crate::draft_slot::OpenDraft;
use crate::forms::Showing;
use crate::gate::Gate;
use crate::macros::target_groups;
use crate::request::Request;
use crate::view::data::{program_path, running_program_path, DataSelection, DataTab};
use atlas::AtlasLists;
use button::ButtonMacro;
use draft::{DataDesired, DataDraft, Form};
use entities::{data_target_at, name_in, DataTarget};
use image_picker::{ImagePickTarget, ImagePicker};
use images::Images;
use lists::{active_bucket, Lists};
use tools::Tools;
use window_picker::RunningProgram;

type ProgramId = EntityId<kind::Program>;
type VariantId = EntityId<kind::Variant>;

/// The Data Editor. Its parts are told what is selected.
pub(crate) struct DataPage {
    tab: DataTab,
    selection: Selection,
    lists: Lists,
    form: Form,
    button_macro: ButtonMacro,
    atlas: AtlasLists,
    images: Images,
    running: RunningProgram,
    image_picker: ImagePicker,
    tools: Tools,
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

/// What on the page holds edits until they are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataEdits {
    Form,
    Name,
    VariantName,
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) tab: DataTab,
    pub(crate) lists: lists::Shown<'a>,
    pub(crate) form: draft::Shown<'a>,
    pub(crate) button_pick: &'a mut Option<String>,
    pub(crate) atlas: atlas::Shown<'a>,
    pub(crate) images: images::Shown<'a>,
    pub(crate) running: window_picker::Shown<'a>,
    /// An image is being picked, so no other can be.
    pub(crate) picking_image: bool,
    pub(crate) tools: tools::Shown<'a>,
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
            form: Form::default(),
            button_macro: ButtonMacro::default(),
            atlas: AtlasLists::default(),
            images: Images::default(),
            running: RunningProgram::default(),
            image_picker: ImagePicker::default(),
            tools: Tools::default(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, core: &Core) {
        self.selection = Selection::default();
        self.lists.reload();
        self.form.reload(core);
        self.atlas = AtlasLists::default();
        self.images.reload();
        self.running = RunningProgram::default();
        self.image_picker = ImagePicker::default();
        self.tools.reset();
    }

    /// Take the item list's order from other settings.
    pub(crate) fn follow_settings(&mut self, ui: &UiSettings) {
        self.lists.follow_settings(ui);
    }

    /// Follow a library change under the page.
    pub(crate) fn refresh(&mut self, core: &Core) {
        if self.follow_selection(core.library.handle.library()) {
            self.form.close(core);
        }
        self.form.rebase(core, self.scope());
        self.rebuild_lists(core);
    }

    /// A selected program that is gone gives way to the first one, and an
    /// entity its program no longer holds is not selected any more. Whether
    /// either was gone.
    fn follow_selection(&mut self, library: &Library) -> bool {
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

    /// The selected entity.
    pub(crate) fn entity(&self) -> Option<DataSelection> {
        self.selection.entity
    }

    /// The icon variant that is shown of the selected item.
    fn variant(&self) -> Option<DataTarget> {
        let Some(DataSelection::Item(item)) = self.selection.entity else {
            return None;
        };
        let (program, variant) = self.selection.program.zip(self.selection.variant)?;
        Some(DataTarget::Variant(program, item, variant))
    }

    /// The point or search area that the Points or Search Areas tab shows,
    /// where it is on the desktop: the one under the pointer, else the one
    /// being edited, as its form has it.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn outlined_place(&self, core: &Core) -> Option<DesktopRect> {
        // Not Screen Cap's: the box would be in its picture.
        let shown = |entity: &DataSelection| {
            entity.tab() == self.tab && matches!(self.tab, DataTab::Points | DataTab::SearchAreas)
        };
        let hovered = self.lists.hovered().filter(shown);
        let entity = hovered.or(self.selection.entity.filter(shown))?;
        let edited = self.form.edits() == Some(DataDesired::Entity(entity));
        let draft = self.form.draft().filter(|_| edited);
        outline::place_of(core, self.selection.program?, entity, draft)
    }

    /// What the form on show should edit: the selected program on the
    /// Programs tab, else the selected entity.
    fn wanted(&self) -> Option<DataDesired> {
        let Selection {
            program, entity, ..
        } = self.selection;
        match self.tab {
            DataTab::Programs => program.map(DataDesired::Program),
            DataTab::ScreenCap | DataTab::MatchCheck => None,
            DataTab::Items
            | DataTab::Points
            | DataTab::SearchAreas
            | DataTab::Masks
            | DataTab::Atlases
            | DataTab::OverlayButtons => entity
                .filter(|entity| entity.tab() == self.tab)
                .map(DataDesired::Entity),
        }
    }

    /// A program's form is in the middle, an entity's in the right panel.
    fn form_shown(&self, showing: Showing) -> bool {
        showing.page
            && match self.wanted() {
                Some(DataDesired::Program(_)) => true,
                Some(DataDesired::Entity(_)) => showing.right_panel,
                None => false,
            }
    }

    /// Edit what has its form on show, and nothing else.
    pub(crate) fn sync_form(&mut self, core: &Core, showing: Showing) {
        let wanted = self.wanted().filter(|_| self.form_shown(showing));
        self.open_form(core, wanted);
    }

    fn open_form(&mut self, core: &Core, wanted: Option<DataDesired>) {
        if !self.form.follow(core, wanted) {
            return;
        }
        // What shows beside the form comes from the draft.
        self.images.invalidate();
        if matches!(wanted, Some(DataDesired::Entity(_))) && self.form.draft().is_none() {
            self.selection.entity = None;
        }
    }

    /// Catch up when something else is selected than what shows beside the
    /// form was made for.
    pub(crate) fn follow_moved_selection(&mut self, core: &mut Core) {
        if self.images.are_stale(&self.selection) {
            self.derive(core);
            self.tools.reset();
        }
    }

    /// Let the tool on show look at the screen; a macro that runs has it to
    /// itself.
    pub(crate) fn run_tools(&mut self, core: &Core, gate: &Gate, showing: Showing) {
        if showing.page && !gate.running {
            self.tools.run(core, self.tab, &self.selection);
        }
    }

    /// Do what a tool's button at `path` says, when it is one.
    pub(crate) fn tool_edited(
        &mut self,
        core: &mut Core,
        gate: &Gate,
        field: &str,
    ) -> Vec<Request> {
        self.tools.edited(core, gate, &self.selection, field)
    }

    /// Make what shows beside the form from the library and its files.
    pub(crate) fn derive(&mut self, core: &mut Core) {
        self.selection.variant = self.images.derive(&core.library, &self.selection);
        let Selection {
            program, entity, ..
        } = self.selection;
        let recorded = self.recording(&core.library).map(|(_, recorded)| recorded);
        let library = core.library.handle.library();
        let draft = self.form.draft();
        self.atlas.derive(library, program, entity, draft, recorded);
        if let Some(program) = program.filter(|_| entity.is_none()) {
            window_picker::freshen_saved_icon(core, program);
        }
        self.sync_program_icon(&core.library);
    }

    fn sync_program_icon(&mut self, data: &LibraryData) {
        let edited = self.form.program(self.selection.program);
        self.running.sync_icon(data, edited);
    }

    /// Whether a window can be picked for `program` now, and is not being.
    pub(crate) fn can_pick_window(&self, program: ProgramId) -> bool {
        self.tab == DataTab::Programs
            && self.selection.program == Some(program)
            && self.running.picks_for() != Some(program)
    }

    pub(crate) fn open_window_picker(&mut self, platform: &Platform, program: ProgramId) {
        self.running.open_picker(platform, program);
    }

    pub(crate) fn close_window_picker(&mut self) {
        self.running.close_picker();
    }

    /// The program whose window is being picked.
    pub(crate) fn picks_window_for(&self) -> Option<ProgramId> {
        self.running.picks_for()
    }

    /// Take what the page's jobs finished. Leaving a form, `showing` its
    /// page or not, closes what was opened from it (`surfaces.md`).
    pub(crate) fn poll(&mut self, core: &mut Core, showing: Showing) {
        let edited = self.form.program(self.selection.program);
        let edited = edited.filter(|_| showing.page && self.tab == DataTab::Programs);
        if self.running.picks_for() != edited.map(OpenDraft::id) {
            self.running.close_picker();
        }
        self.running.poll(core, edited);
        let picks = ImagePickTarget::on(self.tab, &self.selection).filter(|_| showing.page);
        if let Some(made) = self.image_picker.poll(core, picks) {
            self.selection.variant = Some(made);
        }
        self.tools.poll(core, &self.selection);
    }

    /// Bind the edited program to `binding`'s window (unsaved until Save,
    /// like every draft edit).
    fn bind_program(&mut self, core: &Core, binding: WindowBinding) {
        self.form.edit_program(|meta| {
            meta.process_path = binding.process_path;
            meta.window_title = binding.window_title;
        });
        self.sync_program_icon(&core.library);
        if let Some(program) = self.selection.program {
            core.report.forget(&running_program_path(program));
        }
    }

    /// Open the folder of the edited program's running program (on
    /// Android, the package's App info screen).
    fn reveal_program(&self, core: &Core) {
        if let Some(open) = self.form.program(self.selection.program) {
            let path = open.draft.value.process_path.trim();
            if !path.is_empty() {
                core.reveal(std::path::Path::new(path), running_program_path(open.id()));
            }
        }
    }

    /// Keep the name fields on what is selected.
    pub(crate) fn sync_names(&mut self, library: &Library, showing: Showing) {
        let renamed = self.renamed_variant(library);
        let renamed = renamed.filter(|_| self.form_shown(showing));
        self.form.sync_names(library, self.wanted(), renamed);
    }

    /// The icon variant being renamed, while its item is selected.
    fn renamed_variant(&self, library: &Library) -> Option<DataTarget> {
        let id = self.form.named_variant()?;
        let Some(DataSelection::Item(item)) = self.selection.entity else {
            return None;
        };
        library.variants(item)?.by_id(id)?;
        Some(DataTarget::Variant(self.selection.program?, item, id))
    }

    /// What the form on show edits, as it has it.
    pub(crate) fn edited(&self) -> Option<&DataDraft> {
        self.form.draft()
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

    /// Select the program, entity or icon variant `path` names.
    pub(crate) fn select(&mut self, core: &Core, path: &Path) {
        let last = path.segments().last().copied();
        if let Some(entity) = last.and_then(DataSelection::at) {
            if let Some(program) = path.program_id().or(self.selection.program) {
                self.select_entity(core, program, entity);
            }
        } else if let Some(DataTarget::Variant(program, item, variant)) = data_target_at(path) {
            let item = DataSelection::Item(item);
            self.selection = Selection {
                program: Some(program),
                broken: None,
                entity: Some(item),
                variant: Some(variant),
            };
            self.go_to_tab_of(item);
        } else if let Some(Segment::Program(id)) = last {
            if self.selection.program != Some(id) || self.selection.broken.is_some() {
                self.select_program(id);
                self.rebuild_lists(core);
            }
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
        self.tools.reset();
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

    /// Give the overlay button form's items field its items as icons.
    pub(crate) fn sync_fields(&self, core: &mut Core) {
        let gate = match self.form.draft() {
            Some(DataDraft::OverlayButton(open)) => open.draft.value.show_when_found.as_ref(),
            Some(_) | None => None,
        };
        let groups = gate.map(|gate| {
            let search = ImageSearch {
                targets: gate.targets.clone(),
                ..ImageSearch::default()
            };
            target_groups(&search, &core.library)
        });
        core.cx.set_target_groups(groups.unwrap_or_default());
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

    /// Make what the New at `path` is for: the middle list's makes an entity
    /// of the tab, the program list's a program.
    pub(crate) fn new_at(&mut self, core: &mut Core, path: &Path) {
        if path.has_named("center") {
            self.new_entity(core, path);
        } else {
            self.new_program(core);
        }
    }

    /// Make a program and select it.
    fn new_program(&mut self, core: &mut Core) {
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
        let can = if command == Command::Save {
            self.form.is_dirty()
        } else if path.has_field("broken-program") {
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

    /// A control of the page changed: a form's image pick, the
    /// running-program row and its window picker, a list's search, a name,
    /// else a field of the form.
    pub(crate) fn control_edited(&mut self, core: &mut Core, gate: &Gate, path: &Path) {
        if path.has_field("variant-pick") || path.has_field("mask-pick") {
            if let Some(target) = ImagePickTarget::on(self.tab, &self.selection) {
                self.image_picker.start(&core.platform, target, gate);
            }
            return;
        }
        if path.has_field("window-search") {
            return self
                .running
                .filter(self.form.program(self.selection.program));
        }
        if path.has_field("window-pick") {
            let picked = path.last_index().and_then(|at| self.running.take_pick(at));
            if let Some((program, binding)) = picked {
                if self.form.edits() == Some(DataDesired::Program(program)) {
                    self.bind_program(core, binding);
                }
            }
            return;
        }
        if path.has_field("running-clear") {
            self.running.forget_window();
            return self.bind_program(core, WindowBinding::default());
        }
        if path.has_field("running-reveal") {
            return self.reveal_program(core);
        }
        if path.has_field("search") {
            if path.has_named("list") {
                self.rebuild_programs(core);
            } else {
                self.lists.keep_sort(&mut core.settings.value.ui, self.tab);
                self.rebuild_entities(core);
            }
            return;
        }
        if path.has_field("entity-name") || path.has_field("variant-name") {
            return;
        }
        self.form.edited(core, path);
        if matches!(self.form.draft(), Some(DataDraft::Atlas(_))) {
            self.derive(core);
        }
    }

    /// Save the form's edits, a program's with the icon of the window it
    /// was bound to.
    pub(crate) fn save_form(&mut self, core: &mut Core) {
        if !self.form.is_dirty() {
            return;
        }
        let program = self.form.program(self.selection.program);
        let icon = program.and_then(|open| self.running.icon_op(open));
        if self.form.save(core, self.scope(), icon) {
            // The saved value moved, and with it what its files show (the
            // saved process icon's gate included).
            self.images.invalidate();
            self.open_form(core, self.wanted());
        }
    }

    /// Whether renaming `target` starts with a click: an icon variant's
    /// name is typed in its row, which has to open first.
    pub(crate) fn names_in_row(&self, target: DataTarget) -> bool {
        match target {
            DataTarget::Variant(_, _, id) => self.form.named_variant() != Some(id),
            DataTarget::Program(_) | DataTarget::Entity(_, _) => false,
        }
    }

    /// Type the name of the icon variant `target` in its row.
    pub(crate) fn name_in_row(&mut self, library: &Library, target: DataTarget) {
        if let (DataTarget::Variant(_, _, id), Some(name)) = (target, target.name(library)) {
            self.form.name_variant(id, &name);
            self.selection.variant = Some(id);
        }
    }

    /// The rename of `target` to the name typed for it, unless that is its
    /// name: an icon variant's row then closes.
    pub(crate) fn renaming(
        &mut self,
        library: &Library,
        target: DataTarget,
    ) -> Option<PendingRename> {
        let rename = self.form.renaming(library, target);
        if rename.is_none() && matches!(target, DataTarget::Variant(_, _, _)) {
            self.form.close_variant_name();
        }
        rename
    }

    /// The rename that the macro picked in the overlay button form asks
    /// for, and where.
    pub(crate) fn take_button_pick(&mut self, library: &Library) -> Option<(PendingRename, Path)> {
        let (program, entity) = self.selection.program.zip(self.selection.entity)?;
        self.button_macro.take_pick(library, program, entity)
    }

    /// The name typed for an icon variant was saved.
    pub(crate) fn variant_renamed(&mut self) {
        self.form.close_variant_name();
    }

    /// Whether `edits` holds something to save.
    pub(crate) fn is_unsaved(&self, edits: DataEdits) -> bool {
        self.form.is_unsaved(edits)
    }

    /// Whether the form `edits` was opened for is still on show.
    pub(crate) fn is_shown(&self, edits: DataEdits, library: &Library, showing: Showing) -> bool {
        self.form_shown(showing)
            && match edits {
                DataEdits::Form => self.form.edits() == self.wanted(),
                DataEdits::Name => self.form.named() == self.wanted(),
                DataEdits::VariantName => self.renamed_variant(library).is_some(),
            }
    }

    /// Whether `library` no longer holds what `edits` are of.
    pub(crate) fn edits_gone_in(&self, edits: DataEdits, library: &Library) -> bool {
        self.form.edits_gone_in(edits, library)
    }

    /// What `edits` name anew; the form's own edits name nothing.
    pub(crate) fn named_by(&self, edits: DataEdits, library: &Library) -> Option<DataTarget> {
        match edits {
            DataEdits::Form => None,
            DataEdits::Name => {
                let program = self.selection.program?;
                Some(match self.form.named()? {
                    DataDesired::Program(id) => DataTarget::Program(id),
                    DataDesired::Entity(entity) => DataTarget::Entity(program, entity),
                })
            }
            DataEdits::VariantName => self.renamed_variant(library),
        }
    }

    pub(crate) fn drop_edits(&mut self, core: &Core, edits: DataEdits) {
        self.form.drop_edits(core, edits);
    }

    /// `edits` in words, as a question names them.
    pub(crate) fn describe_edits(&self, edits: DataEdits, library: &Library) -> String {
        self.form.describe_edits(edits, library)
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
            atlas: self.atlas.view(),
            images: self.images.view(library, self.form.draft()),
            running: self.running.view(),
            picking_image: self.image_picker.is_picking(),
            tools: self.tools.view(),
            form: self.form.view(),
            button_pick: self.button_macro.view(),
        }
    }
}
