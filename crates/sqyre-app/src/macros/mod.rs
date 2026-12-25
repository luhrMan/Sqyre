//! The Macros page: which macro is selected, and the parts that show it.
//! Its list, the selected macro's settings, actions and variables, and the
//! YAML and AI Builders.

pub(crate) mod actions;
mod builders;
pub(crate) mod key_record;
mod list;
mod meta;
pub(crate) mod recording;
pub(crate) mod ref_picker;
pub(crate) mod screen_pick;
pub(crate) mod targets;
mod temporary;
mod variables;

use sqyre_domain::{kind, EntityId, EntityName, Key, MacroMeta, TagName};
use sqyre_persist::{Draft, Library, Op, UiSettings};
use sqyre_ui::{Command, Path, Segment};

use crate::confirms::PendingRename;
use crate::core::{Core, LibraryData, Platform, Report};
use crate::gate::Gate;
use crate::view::macros::{
    AiBuilderView, MacroCenterKind, MacroListView, TreePopup, VariableFormView,
    VariablesCenterView, YamlBuilderView,
};
use builders::Builders;
pub(crate) use builders::{YamlName, YamlSave};
use list::MacroList;
use meta::Meta;
use variables::Variables;

type MacroId = EntityId<kind::Macro>;

/// The Macros page. Its parts are told which macro is selected.
pub(crate) struct MacroPage {
    selection: Selection,
    /// What the middle shows.
    center: MacroCenterKind,
    /// The open popup of the tree's toolbar.
    popup: Option<TreePopup>,
    list: MacroList,
    meta: Meta,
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

    /// Select `to` where this place selects `from`: saved as YAML, the
    /// macro is a new one. Whether it did.
    pub(crate) fn follow(&mut self, from: Option<MacroId>, to: Option<MacroId>) -> bool {
        let moved = self.selection.loaded == from && to != from;
        if moved {
            self.selection.loaded = to;
        }
        moved
    }
}

/// How much of the page the window shows.
#[derive(Clone, Copy)]
pub(crate) struct Showing {
    /// It is the page on show.
    pub(crate) page: bool,
    pub(crate) right_panel: bool,
    /// A question about unsaved edits covers the toolbar's popup.
    pub(crate) asking: bool,
}

/// What on the page holds edits until they are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MacroEdits {
    Name,
    Settings,
    Variable,
    Yaml,
}

/// What is left to do for edits the page was told to save.
pub(crate) enum Saving {
    /// Nothing: they were committed, or why not was reported.
    Done,
    /// The macro's name may be taken, for which `MacroPage::renaming` has
    /// the rename.
    Name(MacroId),
    /// The YAML may ask first, for which `MacroPage::read_yaml` reads it.
    Yaml,
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) center: MacroCenterKind,
    pub(crate) list: MacroListView<'a>,
    /// The name field over the selected macro's tree.
    pub(crate) name: &'a mut String,
    pub(crate) popup: &'a mut Option<TreePopup>,
    /// The macro's settings, which the popups edit.
    pub(crate) meta: Option<&'a mut Draft<MacroMeta>>,
    pub(crate) meta_dirty: bool,
    pub(crate) variables: VariablesCenterView<'a>,
    pub(crate) variable_form: VariableFormView<'a>,
    pub(crate) yaml: YamlBuilderView<'a>,
    pub(crate) ai: AiBuilderView<'a>,
}

impl MacroPage {
    pub(crate) fn new(monitor_count: usize, ui: &UiSettings) -> Self {
        Self {
            selection: Selection::default(),
            center: MacroCenterKind::Tree,
            popup: None,
            list: MacroList::new(ui),
            meta: Meta::default(),
            variables: Variables::new(monitor_count),
            builders: Builders::default(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, report: &Report) {
        self.selection = Selection::default();
        self.popup = None;
        self.list.reload();
        self.meta.reload(report);
        self.variables.reload(report);
        self.builders.reload(report);
    }

    /// Take the list's order from other settings.
    pub(crate) fn follow_settings(&mut self, ui: &UiSettings) {
        self.list.follow_settings(ui);
    }

    /// Put the list's order into the settings.
    pub(crate) fn keep_sort(&self, ui: &mut UiSettings) {
        self.list.keep_sort(ui);
    }

    /// Follow a library change: a selected macro that is gone gives way to
    /// the first one. Whether it did.
    pub(crate) fn follow_selection(&mut self, library: &Library) -> bool {
        self.list.refresh(library);
        let Selection { loaded, broken } = &mut self.selection;
        broken.take_if(|name| !library.broken_macros().iter().any(|b| b.name() == name));
        let macros = library.macros();
        let gone = loaded.is_none_or(|id| macros.by_id(id).is_none());
        if broken.is_some() || !gone {
            return false;
        }
        *loaded = macros.entries().next().map(|(id, _, _)| id);
        true
    }

    /// List the macros again: with a library change, or other hotkey tags.
    pub(crate) fn rebuild_list(&mut self, data: &LibraryData) {
        self.list.rebuild_rows(data);
    }

    /// Mark the list with the problems at its macros.
    pub(crate) fn mark_problems(&mut self, core: &Core) {
        self.list.mark_problems(core);
    }

    /// Follow a library change in the parts that show the selected macro.
    pub(crate) fn refresh(&mut self, core: &Core) {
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

    /// Show `center` in the middle.
    pub(crate) fn show(&mut self, center: MacroCenterKind) {
        self.center = center;
    }

    /// Select `id`. Whether it was not selected yet.
    pub(crate) fn select_macro(&mut self, core: &Core, id: MacroId) -> bool {
        let to = Selection {
            loaded: Some(id),
            broken: None,
        };
        if self.selection == to {
            return false;
        }
        self.selection = to;
        self.popup = None;
        self.variables.show_macro(core, id);
        true
    }

    /// Select the macro in the list's row `index`, when it is one that does
    /// not load, which opens its YAML in the YAML Builder. Whether it was.
    pub(crate) fn select_broken(&mut self, index: usize) -> bool {
        let Some(name) = self.list.broken_at(index) else {
            return false;
        };
        self.selection = Selection {
            loaded: None,
            broken: Some(name),
        };
        self.center = MacroCenterKind::YamlBuilder;
        true
    }

    /// Make a new macro, to be selected.
    pub(crate) fn new_macro(&self, core: &mut Core) -> Option<MacroId> {
        list::new_macro(core)
    }

    /// Copy the macro at `path`. The copy is to be selected.
    pub(crate) fn duplicate(&self, core: &mut Core, path: &Path) -> Option<MacroId> {
        list::duplicate(core, self.macro_at(path)?)
    }

    /// Renaming macro `id` to what was typed, when that is another name.
    pub(crate) fn renaming(&self, library: &Library, id: MacroId) -> Option<PendingRename> {
        self.list.renaming(library, id)
    }

    /// Keep the name field on the selected macro.
    pub(crate) fn sync_name(&mut self, library: &Library) {
        self.list.sync_name(library, self.selection.loaded);
    }

    /// Whether `path` names something of the page, which is then selected.
    pub(crate) fn select(&mut self, path: &Path) -> bool {
        match path.segments().last() {
            Some(Segment::Variable(id)) => {
                self.variables.select(*id);
                true
            }
            Some(Segment::Named(name)) => {
                let center = MacroCenterKind::from_path_name(name);
                self.center = center.unwrap_or(self.center);
                center.is_some()
            }
            _ => false,
        }
    }

    pub(crate) fn place(&self) -> Place {
        Place {
            selection: self.selection.clone(),
            center: self.center,
            popup: self.popup,
            variables: self.variables.place(),
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(crate) fn go_to(&mut self, place: Place) {
        self.selection = place.selection;
        self.center = place.center;
        self.popup = place.popup;
        self.variables.go_to(place.variables);
    }

    /// Whether a popup of the tree's toolbar is open.
    pub(crate) fn popup_open(&self) -> bool {
        self.popup.is_some()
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

    /// Edit what has a form on show, and drop the drafts of the rest.
    pub(crate) fn sync_forms(&mut self, core: &Core, showing: Showing) {
        let selected = self.selection.loaded;
        self.meta
            .sync_form(core, selected, self.popup, showing.asking);
        let shown = self.variable_form_shown(showing);
        self.variables.sync_form(core, shown);
        let shown = self.yaml_shown(showing);
        self.builders.sync_yaml(core, &self.selection, shown);
    }

    fn variable_form_shown(&self, showing: Showing) -> bool {
        showing.page && showing.right_panel && self.center == MacroCenterKind::Variables
    }

    fn yaml_shown(&self, showing: Showing) -> bool {
        showing.page && self.center == MacroCenterKind::YamlBuilder
    }

    /// Whether `path` is one of the page's controls, which is then carried
    /// out.
    pub(crate) fn edited(&mut self, core: &Core, path: &Path) -> bool {
        if self.meta.edited(path) {
            return true;
        }
        if path.has_field("search") || path.has_field("group") || path.has_field("groups") {
            self.list.rebuild_rows(&core.library);
            return true;
        }
        if path.has_field("ai-generate") {
            self.builders.write_ai_prompt(core.library.handle.library());
            return true;
        }
        self.center == MacroCenterKind::Variables
            && path.action_id().is_none()
            && self.variables.edited(&core.report)
    }

    /// Import the AI Builder's reply as a new macro, to be selected.
    pub(crate) fn import_ai(&mut self, core: &mut Core) -> Option<MacroId> {
        self.builders.import_ai(core)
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

    /// Whether the macro settings' key field at `segments` takes a single
    /// key, when they name one.
    fn settings_key_field(&self, segments: &[Segment]) -> Option<bool> {
        self.meta.key_field(segments)
    }

    /// Put recorded keys into the macro settings' key field at `segments`.
    fn set_settings_key(&mut self, segments: &[Segment], chord: &[Key]) {
        self.meta.set_key(segments, chord);
    }

    /// Whether `command` can act on what `path` names on the page.
    pub(crate) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        gate: &Gate,
    ) -> bool {
        let at_variable = path.variable_id().is_some();
        let macro_ = self.macro_at(path);
        let loads = macro_.is_some_and(|id| library.macros().by_id(id).is_some());
        match command {
            Command::Save | Command::Delete if at_variable => {
                let macro_ = self.selection.loaded;
                self.variables.may(path, command, library, macro_, gate)
            }
            Command::Duplicate | Command::Rename => loads && gate.may_change(),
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

    /// Deleting what `path` names on the page, and the question to ask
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
            MacroEdits::Name => self.list.name_is_dirty(),
            MacroEdits::Settings => self.meta.is_dirty(),
            MacroEdits::Variable => self.variables.is_dirty(),
            MacroEdits::Yaml => self.builders.yaml_is_dirty(),
        }
    }

    /// Whether the form `edits` was opened for is still on show.
    pub(crate) fn is_shown(&self, edits: MacroEdits, showing: Showing) -> bool {
        match edits {
            MacroEdits::Name => showing.page && self.list.renamed() == self.selection.loaded,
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
            MacroEdits::Name => {
                let renamed = self.list.renamed();
                renamed.is_some_and(|id| library.target::<kind::Macro>(id).is_none())
            }
            MacroEdits::Settings => self.meta.edits_gone_in(library),
            MacroEdits::Variable => self.variables.edits_gone_in(library),
            MacroEdits::Yaml => self.builders.yaml_gone_in(library),
        }
    }

    pub(crate) fn save_edits(&mut self, core: &mut Core, edits: MacroEdits) -> Saving {
        match edits {
            MacroEdits::Name => return self.list.renamed().map_or(Saving::Done, Saving::Name),
            MacroEdits::Settings => self.meta.save(core, self.selection.loaded),
            MacroEdits::Variable => self.variables.save(core),
            MacroEdits::Yaml => return Saving::Yaml,
        }
        Saving::Done
    }

    pub(crate) fn drop_edits(&mut self, report: &Report, edits: MacroEdits) {
        match edits {
            MacroEdits::Name => self.list.revert_name(),
            MacroEdits::Settings => self.meta.close_form(report),
            MacroEdits::Variable => self.variables.close_form(report),
            MacroEdits::Yaml => self.builders.close_yaml(report),
        }
    }

    /// `edits` in words, as a question names them.
    pub(crate) fn describe_edits(&self, edits: MacroEdits, library: &Library) -> String {
        match edits {
            MacroEdits::Name => {
                format!(
                    "the name of macro “{}”",
                    name_of(library, self.list.renamed())
                )
            }
            MacroEdits::Settings => self.meta.describe_edits(library),
            MacroEdits::Variable => self.variables.describe_edits(),
            MacroEdits::Yaml => self.builders.describe_yaml(library),
        }
    }

    /// Where a shortcut acts: what is selected in the middle, else the
    /// macro.
    pub(crate) fn shortcut_path(&self) -> Option<Path> {
        let shown = self.center == MacroCenterKind::Variables;
        let inside = shown.then(|| self.variables.shortcut_path()).flatten();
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
        let (list, name) = self
            .list
            .view(&self.selection, self.center, hotkey_tags, compact);
        let (variables, variable_form) = self.variables.view();
        let (yaml, ai) = self.builders.view(gate);
        Shown {
            center: self.center,
            list,
            name,
            popup: &mut self.popup,
            meta_dirty: self.meta.is_dirty(),
            meta: self.meta.view(),
            variables,
            variable_form,
            yaml,
            ai,
        }
    }
}

/// The name of macro `id`, or none when it is not in `library`.
fn name_of(library: &Library, id: Option<MacroId>) -> &str {
    let found = id.and_then(|id| library.macros().by_id(id));
    found.map_or("", |(name, _)| name.as_str())
}
