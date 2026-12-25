//! The Macros page: which macro is selected, and the parts that show it.
//! Its list, the selected macro's settings, actions and variables, and the
//! YAML and AI Builders.

pub(crate) mod actions;
mod builders;
pub(crate) mod capture;
pub(crate) mod list;
pub(crate) mod meta;
pub(crate) mod targets;
mod variables;

use sqyre_domain::{kind, EntityId, EntityName};
use sqyre_persist::{Library, Op};
use sqyre_ui::{Command, Path, Segment};

use crate::core::{Core, Report};
use crate::gate::Gate;
use crate::view::macros::{
    AiBuilderView, MacroCenterKind, VariableFormView, VariablesCenterView, YamlBuilderView,
};
use builders::Builders;
pub(crate) use builders::{YamlName, YamlSave};
use variables::Variables;

type MacroId = EntityId<kind::Macro>;

/// The Macros page. Its parts are told which macro is selected.
pub(crate) struct MacroPage {
    selection: Selection,
    /// What the middle shows.
    center: MacroCenterKind,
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
    variables: variables::Place,
}

impl Place {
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
}

/// What on the page holds edits until they are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MacroEdits {
    Variable,
    Yaml,
}

/// What is left to do for edits the page was told to save.
pub(crate) enum Saving {
    /// Nothing: they were committed, or why not was reported.
    Done,
    /// The YAML may ask first, for which `MacroPage::read_yaml` reads it.
    Yaml,
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) center: MacroCenterKind,
    pub(crate) selected_broken: Option<&'a str>,
    pub(crate) variables: VariablesCenterView<'a>,
    pub(crate) variable_form: VariableFormView<'a>,
    pub(crate) yaml: YamlBuilderView<'a>,
    pub(crate) ai: AiBuilderView<'a>,
}

impl MacroPage {
    pub(crate) fn new(monitor_count: usize) -> Self {
        Self {
            selection: Selection::default(),
            center: MacroCenterKind::Tree,
            variables: Variables::new(monitor_count),
            builders: Builders::default(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, report: &Report) {
        self.selection = Selection::default();
        self.variables.reload(report);
        self.builders.reload(report);
    }

    /// Follow a library change: a selected macro that is gone gives way to
    /// the first one. Whether it did.
    pub(crate) fn follow_selection(&mut self, library: &Library) -> bool {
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

    /// Follow a library change in the parts that show the selected macro.
    pub(crate) fn refresh(&mut self, core: &Core) {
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
        self.variables.show_macro(core, id);
        true
    }

    /// Select a macro that does not load, which opens its YAML in the YAML
    /// Builder.
    pub(crate) fn select_broken(&mut self, name: EntityName<kind::Macro>) {
        self.selection = Selection {
            loaded: None,
            broken: Some(name),
        };
        self.center = MacroCenterKind::YamlBuilder;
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
            variables: self.variables.place(),
        }
    }

    /// Go back to `place`; a refresh follows.
    pub(crate) fn go_to(&mut self, place: Place) {
        self.selection = place.selection;
        self.center = place.center;
        self.variables.go_to(place.variables);
    }

    /// Edit what has a form on show, and drop the drafts of the rest.
    pub(crate) fn sync_forms(&mut self, core: &Core, showing: Showing) {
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
        if path.has_field("ai-generate") {
            self.builders.write_ai_prompt(core.library.handle.library());
            return true;
        }
        self.center == MacroCenterKind::Variables
            && path.action_id().is_none()
            && self.variables.edited(&core.report)
    }

    /// Import the AI Builder's reply as a new macro. Whether it landed.
    pub(crate) fn import_ai(&mut self, core: &mut Core) -> bool {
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

    /// Whether `command` can act on what `path` names on the page.
    pub(crate) fn may(
        &self,
        path: &Path,
        command: Command,
        library: &Library,
        gate: &Gate,
    ) -> bool {
        let macro_ = self.selection.loaded;
        self.variables.may(path, command, library, macro_, gate)
    }

    /// Deleting what `path` names on the page, and the question to ask
    /// first.
    pub(crate) fn delete_op(&self, library: &Library, path: &Path) -> Option<(Op, String)> {
        variables::delete_op(library, self.selection.loaded, path.variable_id()?)
    }

    /// Whether `edits` holds something to save.
    pub(crate) fn is_unsaved(&self, edits: MacroEdits) -> bool {
        match edits {
            MacroEdits::Variable => self.variables.is_dirty(),
            MacroEdits::Yaml => self.builders.yaml_is_dirty(),
        }
    }

    /// Whether the form `edits` was opened for is still on show.
    pub(crate) fn is_shown(&self, edits: MacroEdits, showing: Showing) -> bool {
        match edits {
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
            MacroEdits::Variable => self.variables.edits_gone_in(library),
            MacroEdits::Yaml => self.builders.yaml_gone_in(library),
        }
    }

    pub(crate) fn save_edits(&mut self, core: &mut Core, edits: MacroEdits) -> Saving {
        match edits {
            MacroEdits::Variable => self.variables.save(core),
            MacroEdits::Yaml => return Saving::Yaml,
        }
        Saving::Done
    }

    pub(crate) fn drop_edits(&mut self, report: &Report, edits: MacroEdits) {
        match edits {
            MacroEdits::Variable => self.variables.close_form(report),
            MacroEdits::Yaml => self.builders.close_yaml(report),
        }
    }

    /// `edits` in words, as a question names them.
    pub(crate) fn describe_edits(&self, edits: MacroEdits, library: &Library) -> String {
        match edits {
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

    pub(crate) fn view(&mut self, core: &Core, gate: &Gate) -> Shown<'_> {
        if self.center == MacroCenterKind::Variables {
            self.variables.read_runtime(&core.platform);
        }
        let (variables, variable_form) = self.variables.view();
        let (yaml, ai) = self.builders.view(gate);
        Shown {
            center: self.center,
            selected_broken: self.selection.broken.as_ref().map(EntityName::as_str),
            variables,
            variable_form,
            yaml,
            ai,
        }
    }
}
