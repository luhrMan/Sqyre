//! The Macros page: which macro is selected, and the parts that show it.
//! Its list, the selected macro's settings, actions and variables, and the
//! YAML and AI Builders.

mod actions;
mod builders;
pub(crate) mod key_record;
mod list;
mod meta;
pub(crate) mod page_view;
pub(crate) mod recording;
pub(crate) mod screen_pick;
pub(crate) mod templates;
pub(crate) mod temporary;
mod variables;

use std::time::Instant;

use sqyre_bridges::RecordEvent;
use sqyre_domain::{
    kind, Action, CoordRef, EntityId, EntityName, Macro, MacroMeta, NameKey, TagName,
};
use sqyre_persist::{Draft, Library, Op, UiSettings};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::DesktopRect;
use sqyre_ui::{Command, NewEntity, Path, Problem, Segment, Submenu, TreeMove, TreeNode, TreeRow};
use sqyre_validate::{FieldStep, FieldWarning, ValidateError};

use crate::confirms::PendingRename;
use crate::core::{Core, LibraryData, Platform, Report};
use crate::field_path::{key_field_at, FieldEdit, FieldValue};
use crate::forms::Showing;
use crate::forms::ACTION_FORM;
use crate::gate::Gate;
use crate::parts::cannot_read;
use crate::view::macros::{
    ActionFormView, AiBuilderView, ListName, MacroCenterKind, MacroListView, TreePopup,
    TreeSearchView, VariableFormView, VariablesCenterView, YamlBuilderView, TREE_SEARCH,
};
use crate::view::overlays::KeyRecordView;
use actions::Actions;
pub(crate) use actions::{item_groups, RowChange};
use builders::Builders;
pub(crate) use builders::{yaml_problems_of, YamlName, YamlSave};
use key_record::{KeyField, KeyForm, KeyRecorder};
use list::MacroList;
use meta::Meta;
use recording::{Recorded, Review};
use screen_pick::{Answer, ScreenPicker};
use variables::Variables;

type MacroId = EntityId<kind::Macro>;
type ActionId = EntityId<kind::Action>;

/// The Macros page. Its parts are told which macro is selected.
pub(crate) struct MacroPage {
    selection: Selection,
    /// What the middle shows.
    center: MacroCenterKind,
    /// The open popup of the tree's toolbar.
    popup: Option<TreePopup>,
    key_recorder: KeyRecorder,
    screen_picker: ScreenPicker,
    recorded: Recorded,
    list: MacroList,
    meta: Meta,
    actions: Actions,
    variables: Variables,
    builders: Builders,
}

/// The macro selected in the list. It belongs to the loaded library; a
/// reload starts it anew.
#[derive(Clone, Debug, Default, PartialEq)]
struct Selection {
    loaded: Option<MacroId>,
    /// One that does not load, by its typed name.
    broken: Option<EntityName<kind::Macro>>,
}

/// What the page shows, to come back to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    selection: Selection,
    center: MacroCenterKind,
    popup: Option<TreePopup>,
    actions: actions::Place,
    variables: variables::Place,
}

impl Place {
    /// This place with the toolbar's popup closed.
    pub(crate) fn without_popup(self) -> Self {
        Self {
            popup: None,
            ..self
        }
    }

    /// Select what `to` does where this place selects what `from` does:
    /// saved as YAML, the macro is a new one, and so are its actions.
    pub(crate) fn follow(&mut self, from: &Self, to: Self) {
        if self.selection == from.selection && to.selection != from.selection {
            self.selection = to.selection;
            self.actions.deselect();
        }
    }
}

/// What on the page holds edits until they are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MacroEdits {
    Action,
    Name,
    Settings,
    Variable,
    Yaml,
}

impl MacroEdits {
    /// What a form's Save at `path` saves.
    pub(crate) fn at(path: &Path) -> Self {
        if path.action_id().is_some() {
            Self::Action
        } else if path.variable_id().is_some() {
            Self::Variable
        } else {
            Self::Settings
        }
    }
}

/// What is left to do for edits the page was told to save.
pub(crate) enum Saving {
    /// Nothing: they were committed, or why not was reported.
    Done,
    /// The macro's name may be taken, for which `MacroPage::renaming` has
    /// the rename.
    Name,
    /// The YAML may ask first, for which `MacroPage::read_yaml` reads it.
    Yaml,
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) center: MacroCenterKind,
    pub(crate) list: MacroListView<'a>,
    /// The tree's rows, and the ones selected in it.
    pub(crate) rows: &'a [TreeRow],
    pub(crate) search: TreeSearchView<'a>,
    pub(crate) selected_rows: Vec<TreeNode>,
    pub(crate) action_form: ActionFormView<'a>,
    pub(crate) popup: &'a mut Option<TreePopup>,
    /// The macro's settings, which the popups edit.
    pub(crate) meta: Option<&'a mut Draft<MacroMeta>>,
    pub(crate) meta_dirty: bool,
    pub(crate) variables: VariablesCenterView<'a>,
    pub(crate) variable_form: VariableFormView<'a>,
    pub(crate) yaml: YamlBuilderView<'a>,
    pub(crate) ai: AiBuilderView<'a>,
    pub(crate) key_record: Option<KeyRecordView>,
    /// What a finished recording asks before it is added.
    pub(crate) recorded: Option<(&'a str, &'a mut Review)>,
}

impl MacroPage {
    pub(crate) fn new(monitor_count: usize, ui: &UiSettings) -> Self {
        Self {
            selection: Selection::default(),
            center: MacroCenterKind::Tree,
            popup: None,
            key_recorder: KeyRecorder::default(),
            screen_picker: ScreenPicker::default(),
            recorded: Recorded::default(),
            list: MacroList::new(ui),
            meta: Meta::default(),
            actions: Actions::default(),
            variables: Variables::new(monitor_count),
            builders: Builders::default(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, report: &Report) {
        self.selection = Selection::default();
        self.popup = None;
        self.list.reload();
        self.actions.reload(report);
        self.meta.reload(report);
        self.variables.reload(report);
        self.builders.reload(report);
    }

    /// Take the list's order from the settings.
    pub(crate) fn follow_settings(&mut self, core: &Core) {
        if self.list.follow_settings(&core.settings.value.ui) {
            self.list.rebuild_rows(&core.library);
        }
    }

    /// Remember the selected macro for the next start.
    pub(crate) fn keep_last(&self, core: &mut Core) {
        let macros = core.library.handle.library().macros();
        let selected = self.selection.loaded.and_then(|id| macros.by_id(id));
        if let Some((name, _)) = selected {
            let last = &mut core.settings.value.runtime.last_selected_macro;
            if last.as_str() != name.as_str() {
                *last = name.as_str().to_string();
            }
        }
    }

    /// Select the macro that was selected last time, when that is wanted
    /// and it is still there.
    pub(crate) fn restore_last(&mut self, core: &Core) {
        let runtime = &core.settings.value.runtime;
        if !runtime.restore_last_macro {
            return;
        }
        let last = NameKey::of(&runtime.last_selected_macro);
        if let Some(id) = core.library.handle.library().macros().id(&last) {
            self.select_macro(core, id);
        }
    }

    /// Follow a library change: a selected macro that is gone gives way to
    /// the first one, with none of its actions selected.
    pub(crate) fn follow_selection(&mut self, core: &Core) {
        let library = core.library.handle.library();
        self.list.refresh(library);
        let Selection { loaded, broken } = &mut self.selection;
        broken.take_if(|name| library.broken_macro(name).is_none());
        let macros = library.macros();
        let gone = loaded.is_none_or(|id| macros.by_id(id).is_none());
        if broken.is_some() || !gone {
            return;
        }
        *loaded = macros.entries().next().map(|(id, _, _)| id);
        self.actions.deselect(&core.report);
    }

    /// List the macros again.
    pub(crate) fn rebuild_list(&mut self, data: &LibraryData) {
        self.list.rebuild_rows(data);
    }

    /// Mark the list and the tree with the problems at their rows.
    pub(crate) fn mark_problems(&mut self, core: &Core) {
        self.list.mark_problems(core);
        self.actions.mark_problems(core);
    }

    /// Follow a library change in the list and the parts that show the
    /// selected macro.
    pub(crate) fn refresh(&mut self, core: &Core) {
        self.rebuild_list(&core.library);
        self.actions.refresh(core, self.selection.loaded);
        self.meta.refresh(core);
        self.variables.refresh(core, self.selection.loaded);
    }

    /// The selected macro, when one that loads is.
    pub(crate) fn selected(&self) -> Option<MacroId> {
        self.selection.loaded
    }

    /// The selected macro that does not load.
    pub(crate) fn selected_broken(&self) -> Option<&EntityName<kind::Macro>> {
        self.selection.broken.as_ref()
    }

    /// The macro that `path` names, else the selected one.
    pub(crate) fn macro_at(&self, path: &Path) -> Option<MacroId> {
        path.macro_id().or(self.selection.loaded)
    }

    /// Whether the selected macro can run.
    pub(crate) fn selected_can_run(&self) -> bool {
        let selected = self.selection.loaded;
        selected.is_some_and(|id| self.list.is_runnable(id))
    }

    /// Whether `center` is what the middle shows, on whatever page.
    pub(crate) fn shows(&self, center: MacroCenterKind) -> bool {
        self.center == center
    }

    /// Select `id`, the one way any macro becomes selected: nothing
    /// of the macro selected before it stays (its action, variable and
    /// popup), and all of the new one shows at once.
    pub(crate) fn select_macro(&mut self, core: &Core, id: MacroId) {
        let to = Selection {
            loaded: Some(id),
            broken: None,
        };
        if self.selection == to {
            return;
        }
        self.selection = to;
        self.popup = None;
        self.actions.show_macro(core, Some(id));
        self.variables.show_macro(core, Some(id));
    }

    /// Select the macro in the list's row `index`, when it is one that does
    /// not load, which opens its YAML in the YAML Builder.
    pub(crate) fn select_broken(&mut self, core: &Core, index: usize) {
        let Some(name) = self.list.broken_at(index) else {
            return;
        };
        self.selection = Selection {
            loaded: None,
            broken: Some(name),
        };
        self.center = MacroCenterKind::YamlBuilder;
        self.actions.show_macro(core, None);
        self.variables.show_macro(core, None);
    }

    /// Make a new macro and select it.
    pub(crate) fn new_macro(&mut self, core: &mut Core) -> Option<MacroId> {
        let id = list::new_macro(core, &Path::root(), "")?;
        self.select_macro(core, id);
        Some(id)
    }

    /// Make the macro of the template picked at `path`, which then shows in
    /// the tree view.
    pub(crate) fn add_template(&mut self, core: &mut Core, path: &Path) -> Option<MacroId> {
        let id = templates::add(core, path)?;
        self.show_made(core, id);
        Some(id)
    }

    /// Select macro `id`, made from a document, in the tree view.
    fn show_made(&mut self, core: &Core, id: MacroId) {
        self.select_macro(core, id);
        self.center = MacroCenterKind::Tree;
    }

    /// The first program that a tag of the selected macro names.
    pub(crate) fn program_of_tags<'a>(
        &self,
        library: &'a Library,
    ) -> Option<&'a EntityName<kind::Program>> {
        let (_, macro_) = library.macros().by_id(self.selection.loaded?)?;
        macro_.meta.tags.iter().find_map(|tag| {
            let program = tag.key().segments().first()?;
            library.programs().name(program)
        })
    }

    /// End the list's search: its submenu closes.
    pub(crate) fn leave_list(&mut self, data: &LibraryData) {
        self.list.end_search(data);
    }

    /// Whether the left bar still has the icon that opens `submenu`.
    pub(crate) fn has_submenu(&self, submenu: &Submenu) -> bool {
        match submenu {
            Submenu::List | Submenu::Templates => true,
            Submenu::Group(_) => !self.list.rows_in(submenu).is_empty(),
        }
    }

    /// Whether `submenu` lists macro `id`.
    pub(crate) fn lists(&self, submenu: &Submenu, id: MacroId) -> bool {
        list::holds(self.list.rows_in(submenu), id)
    }

    /// Show the list row of macro `id`, whatever hides it.
    pub(crate) fn reveal(&mut self, data: &LibraryData, id: MacroId) {
        self.list.reveal(data, id);
    }

    /// Show action `id` in its macro's tree, opening what hides it. Whether
    /// it has a row there.
    pub(crate) fn reveal_action(&mut self, core: &mut Core, action: ActionId) -> bool {
        let library = core.library.handle.library();
        let Some(macro_id) = library.action_macro(action) else {
            return false;
        };
        let is_root = macro_in(library, Some(macro_id)).is_some_and(|m| m.root.id == action);
        self.show_macro(core, macro_id);
        self.show_center(MacroCenterKind::Tree);
        self.actions.uncover(core, macro_id, action);
        self.actions.refresh(core, Some(macro_id));
        !is_root
    }

    /// Show variable `id` in its macro's Variables view.
    pub(crate) fn reveal_variable(&mut self, core: &mut Core, variable: EntityId<kind::Variable>) {
        let Some(macro_id) = core.library.handle.library().variable_macro(variable) else {
            return;
        };
        self.show_macro(core, macro_id);
        self.show_center(MacroCenterKind::Variables);
        self.select_variable(variable);
    }

    /// Reveal and select macro `id` in the list.
    fn show_macro(&mut self, core: &Core, id: MacroId) {
        self.reveal(&core.library, id);
        self.select_macro(core, id);
    }

    /// Copy the macro at `path` and select the copy.
    pub(crate) fn duplicate(&mut self, core: &mut Core, path: &Path) {
        let copied = self.macro_at(path).and_then(|id| list::duplicate(core, id));
        if let Some(id) = copied {
            self.select_macro(core, id);
        }
    }

    /// Save what `switch` changes of the settings of the macro at `path`.
    /// Their unsaved edits stay, with the same change made to them.
    pub(crate) fn switch_meta(
        &mut self,
        core: &mut Core,
        path: &Path,
        switch: impl Fn(&mut MacroMeta),
    ) {
        let Some(id) = self.macro_at(path) else {
            return;
        };
        if core.update::<MacroMeta>(id, &Path::macro_(id), &switch) {
            self.meta.switched(id, switch);
        }
    }

    /// The rename in the list to what was typed, when that is another name.
    pub(crate) fn renaming(&self, library: &Library) -> Option<PendingRename> {
        self.list.renaming(library)
    }

    /// What has a name field for its row in the list.
    pub(crate) fn renamed(&self) -> Option<ListName> {
        self.list.renamed()
    }

    /// Whether `submenu` lists the row that is a name field.
    pub(crate) fn lists_name(&self, submenu: &Submenu) -> bool {
        self.list.lists_name(submenu)
    }

    /// The tag whose header in the list asked to be renamed.
    pub(crate) fn asked_tag(&self) -> Option<TagName> {
        self.list.asked_tag()
    }

    /// Make the list row of `of` a field with its name.
    pub(crate) fn open_name(&mut self, library: &Library, of: ListName) {
        self.list.open_name(library, of);
    }

    /// Close the name field, dropping what was typed.
    pub(crate) fn close_name(&mut self) {
        self.list.close_name();
    }

    /// Keep the name field on its row, while that shows.
    pub(crate) fn sync_name(&mut self, library: &Library, showing: Showing) {
        self.list.sync_name(library, self.name_shown(showing));
    }

    /// Whether the name field's row shows. A macro's goes with its selection.
    fn name_shown(&self, showing: Showing) -> bool {
        let selected = match self.list.renamed() {
            Some(ListName::Macro(id)) => self.selection.loaded == Some(id),
            Some(ListName::Tag(_)) => true,
            None => false,
        };
        selected && showing.page && showing.name_row
    }

    pub(crate) fn select_variable(&mut self, id: EntityId<kind::Variable>) {
        self.variables.select(id);
    }

    /// Unselect the declared variable; the macro stays.
    pub(crate) fn deselect_variable(&mut self) {
        self.variables.deselect();
    }

    /// Show `center` in the middle.
    pub(crate) fn show_center(&mut self, center: MacroCenterKind) {
        self.center = center;
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            selection: self.selection.clone(),
            center: self.center,
            popup: self.popup,
            actions: self.actions.place(),
            variables: self.variables.place(),
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(crate) fn go_to(&mut self, place: Place) {
        self.selection = place.selection;
        self.center = place.center;
        self.popup = place.popup;
        self.actions.go_to(place.actions);
        self.variables.go_to(place.variables);
    }

    /// Open `popup` over the tree, in place of the one open.
    pub(crate) fn open_popup(&mut self, popup: TreePopup) {
        self.popup = Some(popup);
    }

    pub(crate) fn close_popup(&mut self) {
        self.popup = None;
    }

    /// Close the popup while a question covers it, for `uncover_popup`.
    pub(crate) fn cover_popup(&mut self) -> Option<TreePopup> {
        self.popup.take()
    }

    pub(crate) fn uncover_popup(&mut self, popup: Option<TreePopup>) {
        self.popup = popup;
    }

    /// The key field with the Record button at `path`: one of the macro's
    /// settings, or of the form on show.
    pub(crate) fn key_field(&self, default: Option<&Action>, path: &Path) -> Option<KeyField> {
        let (_, field) = path.segments().split_last()?;
        let (form, segments, single) = if let Some(rest) = meta::setting_segments(field) {
            (KeyForm::Settings, rest, self.meta.key_field(rest)?)
        } else {
            let rest = field.strip_prefix(ACTION_FORM)?;
            let form = self.actions.form_on_show(default)?;
            (KeyForm::Action, rest, key_field_at(&form.kind, rest)?)
        };
        Some(KeyField {
            form,
            segments: segments.to_vec(),
            single,
        })
    }

    /// Wait on a chord for `field`, in place of any waited on.
    pub(crate) fn record_key(&mut self, core: &Core, field: KeyField) {
        self.key_recorder.open(&core.platform.bridges.chords, field);
    }

    /// Whether the key recorder's prompt is open.
    pub(crate) fn records_key(&self) -> bool {
        self.key_recorder.is_open()
    }

    pub(crate) fn cancel_key_record(&mut self, core: &Core) {
        self.key_recorder.cancel(&core.platform.bridges.chords);
    }

    /// Save the recorded keys into the field they are for. One of the form
    /// on show is left to write.
    pub(crate) fn save_key_record(&mut self, core: &Core) -> Option<FieldEdit> {
        let (field, chord) = self.key_recorder.save(&core.platform.bridges.chords)?;
        match field.form {
            KeyForm::Settings => {
                self.meta.set_key(&field.segments, &chord);
                None
            }
            KeyForm::Action => Some(FieldEdit {
                segments: field.segments,
                value: FieldValue::Keys(chord),
            }),
        }
    }

    /// Follow the keys pressed, for the recorder.
    pub(crate) fn poll_key_record(&mut self, core: &Core) {
        self.key_recorder.poll(&core.platform.bridges.chords);
    }

    /// Pick on the desktop for the field with the button at `path`: one of
    /// the form on show, or of a run's Prompt.
    pub(crate) fn pick_on_screen(&mut self, core: &Core, default: Option<&Action>, path: &Path) {
        let form = self.actions.form_on_show(default);
        self.screen_picker.arm_for(core, form, path);
    }

    /// The action whose form shows: `default`, when a type's default does.
    pub(crate) fn form_on_show<'a>(&'a self, default: Option<&'a Action>) -> Option<&'a Action> {
        self.actions.form_on_show(default)
    }

    /// Pick an area on the desktop for Screen Cap, which is at `path`.
    pub(crate) fn pick_shot_area(&mut self, core: &Core, path: &Path) {
        self.screen_picker.arm_for_shot(core, path);
    }

    /// Whether something is being picked on the desktop.
    pub(crate) fn picks_on_screen(&self) -> bool {
        self.screen_picker.is_armed()
    }

    /// The question of the run's Prompt that is picked for.
    pub(crate) fn picked_question(&self) -> Option<usize> {
        self.screen_picker.question()
    }

    /// Whether the area `answered` to the question picked for has its grid
    /// on the desktop.
    pub(crate) fn has_cells_to_pick(
        &self,
        core: &Core,
        answered: CoordRef<kind::SearchArea>,
    ) -> bool {
        self.screen_picker
            .cells(core, None, Some(answered))
            .is_some()
    }

    /// What a cells pick outlines on the desktop, and what it fills.
    /// `answered` is the area the question picked for has now.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn cell_pick_marks(
        &self,
        core: &Core,
        default: Option<&Action>,
        answered: Option<CoordRef<kind::SearchArea>>,
    ) -> Option<(DesktopRect, Vec<DesktopRect>)> {
        let form = self.actions.form_on_show(default);
        self.screen_picker.cell_marks(core, form, answered)
    }

    /// End a pick the run's Prompt asked for: the Prompt is gone.
    pub(crate) fn drop_prompt_pick(&mut self, core: &Core) {
        self.screen_picker.drop_prompt_pick(core);
    }

    /// The next thing picked on the desktop, to be put where it goes
    /// before the one after is asked for.
    pub(crate) fn poll_screen_pick(
        &mut self,
        core: &mut Core,
        default: Option<&Action>,
        answered: Option<CoordRef<kind::SearchArea>>,
    ) -> Option<Answer> {
        let form = self.actions.form_on_show(default);
        self.screen_picker.poll(core, form, answered)
    }

    /// Ask whether to add a finished recording. Whether it made any action
    /// to ask about.
    pub(crate) fn ask_recorded(
        &mut self,
        core: &Core,
        started: Instant,
        events: Vec<RecordEvent>,
    ) -> bool {
        self.recorded.ask(core, started, events)
    }

    /// Whether a recording waits for its answer.
    pub(crate) fn asks_about_recording(&self) -> bool {
        self.recorded.asks()
    }

    /// Drop the recording that was asked about.
    pub(crate) fn drop_recorded(&mut self) {
        self.recorded.drop_recording();
    }

    /// Insert the recording that was asked about at the selected place,
    /// as one commit. One that does not land is still there to add.
    pub(crate) fn add_recorded(&mut self, core: &mut Core) {
        let Some(macro_) = self.selection.loaded else {
            return;
        };
        let by = self.actions.selection();
        let landed = match self.recorded.chosen(core) {
            Some(Ok(chosen)) => {
                self.actions
                    .insert(core, macro_, &by, chosen.places, chosen.actions)
            }
            Some(Err(problem)) => {
                core.report.error(Path::macro_(macro_), problem);
                false
            }
            None => false,
        };
        if landed {
            self.recorded.drop_recording();
        }
    }

    /// Edit what the page on show has selected, and drop the drafts of the
    /// rest. A form waits in a closed right panel, which can slide out
    /// (`layout.md`).
    pub(crate) fn sync_forms(&mut self, core: &Core, showing: Showing) {
        self.actions.form_open = self.action_form_shown(showing);
        let variables = self.center == MacroCenterKind::Variables;
        self.actions.sync_form(core, showing.page && !variables);
        let selected = self.selection.loaded;
        self.meta
            .sync_form(core, selected, self.popup, showing.asking);
        self.variables.sync_form(core, showing.page && variables);
        let shown = self.yaml_shown(showing);
        self.builders.sync_yaml(core, &self.selection, shown);
    }

    /// Whether the selected action's form has the right panel. A field's
    /// picker standing in for it is part of it.
    fn action_form_shown(&self, showing: Showing) -> bool {
        showing.page && showing.right_panel && self.center != MacroCenterKind::Variables
    }

    fn variable_form_shown(&self, showing: Showing) -> bool {
        showing.page && showing.right_panel && self.center == MacroCenterKind::Variables
    }

    fn yaml_shown(&self, showing: Showing) -> bool {
        showing.page && self.center == MacroCenterKind::YamlBuilder
    }

    /// Whether `path` is one of the page's controls, which is then carried
    /// out.
    pub(crate) fn edited(&mut self, core: &mut Core, path: &Path) -> bool {
        if self.meta.edited(path) {
            return true;
        }
        if path.has_field("search") || path.has_field("group") || path.has_field("groups") {
            self.list.keep_sort(&mut core.settings.value.ui);
            self.list.rebuild_rows(&core.library);
            return true;
        }
        if path.has_field(TREE_SEARCH) {
            self.actions.search();
            return true;
        }
        if path.has_field("yaml") {
            self.builders.yaml_edited(&core.report);
            return true;
        }
        if path.has_field("ai-generate") {
            self.builders.write_ai_prompt(core.library.handle.library());
            return true;
        }
        if self.center == MacroCenterKind::Variables
            && path.action_id().is_none()
            && self.variables.edited(&core.report)
        {
            return true;
        }
        self.actions.edited(core, self.selection.loaded, path)
    }

    /// Make a tree row menu's change to the action at `path`.
    pub(crate) fn change_row(
        &mut self,
        core: &mut Core,
        path: &Path,
        change: RowChange,
        showing: Showing,
    ) {
        let shown = self.action_form_shown(showing);
        if let Some(id) = path.action_id() {
            self.actions.change_row(core, id, change, shown);
        }
    }

    /// Import the AI Builder's reply as a new macro, which then shows in
    /// the tree view.
    pub(crate) fn import_ai(&mut self, core: &mut Core) {
        if let Some(id) = self.builders.import_ai(core) {
            self.show_made(core, id);
        }
    }

    /// The action whose form shows, else the one it would show.
    pub(crate) fn selected_action(&self) -> Option<ActionId> {
        self.actions.selected()
    }

    /// The selected action as its open form has it.
    pub(crate) fn edited_action(&self) -> Option<&Action> {
        self.actions.edited_action()
    }

    /// Edit the action in the open form; `change` says whether it did.
    pub(crate) fn edit_action(&mut self, change: impl FnOnce(&mut Action) -> bool) {
        self.actions.edit_open(change);
    }

    /// Select several rows of the tree.
    pub(crate) fn select_rows(&mut self, rows: Vec<TreeNode>) {
        self.actions.select(rows);
    }

    /// Add `action`, picked in the toolbar's popup or the palette: at the
    /// macro's end when `path` is of the macro, else at the selected place.
    pub(crate) fn insert_action(&mut self, core: &mut Core, path: &Path, action: Action) {
        let by = match path.macro_id() {
            Some(_) => Vec::new(),
            None => self.actions.selection(),
        };
        let landed = self
            .selection
            .loaded
            .is_some_and(|id| self.actions.insert(core, id, &by, Vec::new(), vec![action]));
        if landed {
            self.popup = None;
        }
    }

    /// Add the actions `text` holds at the selected place.
    pub(crate) fn paste(&mut self, core: &mut Core, gate: &Gate, text: &str) {
        if let Some(macro_) = self.selection.loaded.filter(|_| gate.may_change()) {
            self.actions.paste(core, macro_, text);
        }
    }

    /// Put the paste that was just asked for where a new action goes while
    /// `row` alone is selected, or at the macro's end for none.
    pub(crate) fn paste_at(&mut self, row: Option<TreeNode>) {
        self.actions.paste_at(row);
    }

    /// Forget where a paste goes once it did not come.
    pub(crate) fn poll_paste(&mut self) {
        self.actions.poll_paste();
    }

    /// Put the actions at `path` on the clipboard. Whether they are there.
    pub(crate) fn copy(&self, core: &Core, path: &Path) -> bool {
        self.actions.copy(core, self.selection.loaded, path)
    }

    /// Make a completed tree drag.
    pub(crate) fn move_actions(&self, core: &mut Core, moved: &TreeMove) {
        actions::move_actions(core, moved);
    }

    /// Make the keyboard move `path` names.
    pub(crate) fn nudge(&self, core: &mut Core, path: &Path) {
        self.actions.nudge(core, self.selection.loaded, path);
    }

    /// Say at the fields of the selected macro's actions what is wrong with
    /// them.
    pub(crate) fn check_fields(&self, core: &mut Core) {
        self.actions
            .warn_unknown_variables(core, self.selection.loaded);
        self.actions.check_form(core, self.selection.loaded);
    }

    /// Give the open form's fields what they offer and show of the library.
    /// `default` is the action default being edited, when one is.
    pub(crate) fn sync_fields(&self, core: &mut Core, default: Option<&Action>) {
        self.actions
            .sync_fields(core, self.selection.loaded, default);
    }

    /// The YAML Builder's text as a macro to save. Text that cannot be
    /// saved is reported.
    pub(crate) fn read_yaml(&self, core: &Core) -> Option<YamlSave> {
        self.builders.read_yaml(core)
    }

    /// Ask whether to keep the YAML or the macro that changed under it.
    pub(crate) fn ask_which_yaml(&mut self) {
        self.builders.ask_which_yaml();
    }

    /// Close that question, unanswered or not.
    pub(crate) fn close_which_yaml(&mut self) {
        self.builders.close_which_yaml();
    }

    /// Whether that question is open.
    pub(crate) fn asks_which_yaml(&self) -> bool {
        self.builders.asks_which_yaml()
    }

    /// Whether `command` can act on what `path` names on the page.
    pub(crate) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        gate: &Gate,
    ) -> bool {
        let at_action = path.action_id().is_some();
        let at_variable = path.variable_id().is_some();
        let macro_ = self.macro_at(path);
        let loads = macro_.is_some_and(|id| library.macros().by_id(id).is_some());
        match command {
            Command::Save | Command::Delete | Command::Copy | Command::Cut | Command::Move
                if at_action =>
            {
                let macro_ = self.selection.loaded;
                self.actions.may(path, command, library, macro_, gate)
            }
            Command::Save | Command::Delete if at_variable => {
                let macro_ = self.selection.loaded;
                self.variables.may(path, command, library, macro_, gate)
            }
            Command::Duplicate
            | Command::Rename
            | Command::ToggleFavorite
            | Command::ToggleHotkey => loads && gate.may_change(),
            Command::Delete => {
                // Deleting is all a macro that does not load offers.
                let broken = path.has_field("broken") && self.selection.broken.is_some();
                (loads || broken) && gate.may_change()
            }
            Command::Save => self.meta.is_dirty() && gate.may_change(),
            Command::RunMacro => {
                !gate.running && macro_.is_some_and(|id| self.list.is_runnable(id))
            }
            Command::New
            | Command::Copy
            | Command::Cut
            | Command::Move
            | Command::Undo
            | Command::Redo
            | Command::StopRun
            | Command::DismissWarnings => false,
        }
    }

    /// Deleting the actions `path` stands for, and the question to ask
    /// first.
    pub(crate) fn delete_actions(
        &self,
        library: &Library,
        path: &Path,
    ) -> Option<(Vec<Op>, String)> {
        self.actions
            .delete_ops(library, self.selection.loaded, path)
    }

    /// Deleting what else `path` names on the page, and the question to ask
    /// first.
    pub(crate) fn delete_op(&self, library: &Library, path: &Path) -> Option<(Op, String)> {
        if path.has_field("broken") {
            let name = self.selection.broken.clone()?;
            let question = format!("Delete macro {}?", name.as_str());
            return Some((Op::delete_broken_macro(name), question));
        }
        if let Some(id) = path.variable_id() {
            return variables::delete_op(library, self.selection.loaded, id);
        }
        let id = path.macro_id()?;
        let (name, _) = library.macros().by_id(id)?;
        let target = library.target::<kind::Macro>(id)?;
        let question = format!("Delete macro {}?", name.as_str());
        Some((Op::delete(target), question))
    }

    /// Whether `edits` holds something to save.
    pub(crate) fn is_unsaved(&self, edits: MacroEdits) -> bool {
        match edits {
            MacroEdits::Action => self.actions.is_dirty(),
            MacroEdits::Name => self.list.name_is_dirty(),
            MacroEdits::Settings => self.meta.is_dirty(),
            MacroEdits::Variable => self.variables.is_dirty(),
            MacroEdits::Yaml => self.builders.yaml_is_dirty(),
        }
    }

    /// Whether the form `edits` was opened for is still on show.
    pub(crate) fn is_shown(&self, edits: MacroEdits, showing: Showing) -> bool {
        match edits {
            MacroEdits::Action => {
                self.action_form_shown(showing) && self.actions.form_is_selected()
            }
            MacroEdits::Name => self.name_shown(showing),
            MacroEdits::Settings => self.meta.form_is_shown(self.selection.loaded, self.popup),
            MacroEdits::Variable => {
                self.variable_form_shown(showing) && self.variables.form_is_selected()
            }
            MacroEdits::Yaml => {
                self.yaml_shown(showing) && self.builders.yaml_is_selected(&self.selection)
            }
        }
    }

    /// Whether `library` no longer holds what `edits` are of.
    pub(crate) fn edits_gone_in(&self, edits: MacroEdits, library: &Library) -> bool {
        match edits {
            MacroEdits::Action => self.actions.edits_gone_in(library),
            MacroEdits::Name => self.list.name_gone_in(library),
            MacroEdits::Settings => self.meta.edits_gone_in(library),
            MacroEdits::Variable => self.variables.edits_gone_in(library),
            MacroEdits::Yaml => self.builders.yaml_gone_in(library),
        }
    }

    pub(crate) fn save_edits(&mut self, core: &mut Core, edits: MacroEdits) -> Saving {
        match edits {
            MacroEdits::Action => self.actions.save(core, self.selection.loaded),
            MacroEdits::Name => return Saving::Name,
            MacroEdits::Settings => self.meta.save(core, self.selection.loaded),
            MacroEdits::Variable => self.variables.save(core),
            MacroEdits::Yaml => return Saving::Yaml,
        }
        Saving::Done
    }

    pub(crate) fn drop_edits(&mut self, report: &Report, edits: MacroEdits) {
        match edits {
            MacroEdits::Action => self.actions.close_form(report),
            MacroEdits::Name => self.list.close_name(),
            MacroEdits::Settings => self.meta.close_form(report),
            MacroEdits::Variable => self.variables.close_form(report),
            MacroEdits::Yaml => self.builders.close_yaml(report),
        }
    }

    /// `edits` in words, as a question names them.
    pub(crate) fn describe_edits(&self, edits: MacroEdits, library: &Library) -> String {
        match edits {
            MacroEdits::Action => self.actions.describe_edits(),
            MacroEdits::Name => self.list.describe_name(),
            MacroEdits::Settings => self.meta.describe_edits(library),
            MacroEdits::Variable => self.variables.describe_edits(),
            MacroEdits::Yaml => self.builders.describe_yaml(library),
        }
    }

    /// Where a shortcut acts: what is selected in the middle, else the
    /// macro.
    pub(crate) fn shortcut_path(&self) -> Option<Path> {
        let inside = if self.center == MacroCenterKind::Variables {
            self.variables.shortcut_path()
        } else {
            self.actions.selected_row().map(TreeNode::path)
        };
        inside.or_else(|| self.selection.loaded.map(Path::macro_))
    }

    pub(crate) fn view<'a>(
        &'a mut self,
        platform: &Platform,
        ui: &UiSettings,
        hotkey_tags: &'a mut Vec<TagName>,
        gate: &Gate,
    ) -> Shown<'a> {
        if self.center == MacroCenterKind::Variables {
            self.variables.read_runtime(platform);
        }
        let compact = ui.compact_program_headers;
        let may_change = gate.may_change();
        let list = self.list.view(
            &self.selection,
            self.center,
            hotkey_tags,
            compact,
            may_change,
        );
        let (rows, search, selected_rows, action_form) = self.actions.view();
        let (variables, variable_form) = self.variables.view();
        let (yaml, ai) = self.builders.view(gate);
        Shown {
            center: self.center,
            list,
            rows,
            search,
            selected_rows,
            action_form,
            popup: &mut self.popup,
            meta_dirty: self.meta.is_dirty(),
            meta: self.meta.view(),
            variables,
            variable_form,
            yaml,
            ai,
            key_record: self.key_recorder.view(),
            recorded: self.recorded.view(),
        }
    }
}

/// Make the macro `new` for its field: its name.
pub(crate) fn make_for_field(core: &mut Core, new: &NewEntity) -> Option<String> {
    let id = list::new_macro(core, &new.field, &new.name)?;
    let (name, _) = core.library.handle.library().macros().by_id(id)?;
    Some(name.as_str().to_string())
}

/// The name of macro `id`, or none when it is not in `library`.
fn name_of(library: &Library, id: Option<MacroId>) -> &str {
    let found = id.and_then(|id| library.macros().by_id(id));
    found.map_or("", |(name, _)| name.as_str())
}

/// The walk path of the field of action `id` that `steps` lead to.
pub(crate) fn field_path(id: ActionId, steps: &[FieldStep]) -> Path {
    let steps = steps.iter().map(|step| match step {
        FieldStep::Field(key) => Segment::Field(key),
        FieldStep::Row(index) => Segment::Index(*index),
    });
    Path::action(id).join(steps)
}

/// The walk path of the field of an action that `error` keeps macro `id`
/// from running for; none when it is of the macro itself.
pub(crate) fn action_error_path(
    library: &Library,
    id: MacroId,
    error: &ValidateError,
) -> Option<Path> {
    let mut errors = library.action_findings(id)?.errors.iter();
    let (action, error) = errors.find(|(_, of)| of == error)?;
    Some(field_path(*action, &error.field_steps()))
}

/// `error` in action `id`, at the field it is in.
fn error_at(id: ActionId, error: &ValidateError) -> Problem {
    Problem::error(field_path(id, &error.field_steps()), error.to_string())
}

/// `warning` in action `id`, at the field it is on.
fn warning_at(id: ActionId, warning: &FieldWarning) -> Problem {
    Problem::warning(field_path(id, &warning.path), warning.unknown.to_string())
}

/// What is wrong with the saved actions of macro `id`, found when the
/// library last checked it: what the macro's list row and its tree both mark.
fn saved_problems(core: &Core, id: MacroId) -> Vec<Problem> {
    let library = core.library.handle.library();
    let Some(found) = library.action_findings(id) else {
        return Vec::new();
    };
    let errors = found.errors.iter();
    let errors = errors.map(|(id, error)| error_at(*id, error));
    let warnings = found.warnings.iter();
    let warnings = warnings.map(|(id, warning)| warning_at(*id, warning));
    let mut problems: Vec<Problem> = errors.chain(warnings).collect();
    if let Some(macro_) = macro_in(library, Some(id)) {
        let ocr = &*core.platform.adapters.ocr;
        macro_
            .root
            .walk(&mut |action| problems.extend(cannot_read(ocr, action)));
    }
    problems
}

/// The macro `id` in `library`, when it is there.
fn macro_in(library: &Library, id: Option<MacroId>) -> Option<&Macro> {
    library.macros().by_id(id?).map(|(_, macro_)| macro_)
}
