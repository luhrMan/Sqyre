//! The Macros page: which macro is selected, and the parts that show it.
//! Its list, the selected macro's settings, actions and variables, and the
//! YAML and AI Builders.

pub(crate) mod actions;
pub(crate) mod builders;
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
use crate::view::macros::{MacroCenterKind, VariableFormView, VariablesCenterView};
use variables::Variables;

type MacroId = EntityId<kind::Macro>;

/// The Macros page. Its parts are told which macro is selected.
pub(crate) struct MacroPage {
    selection: Selection,
    /// What the middle shows.
    center: MacroCenterKind,
    variables: Variables,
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
}

/// What the page's own parts put in its view.
pub(crate) struct Shown<'a> {
    pub(crate) center: MacroCenterKind,
    pub(crate) selected_broken: Option<&'a str>,
    pub(crate) variables: VariablesCenterView<'a>,
    pub(crate) variable_form: VariableFormView<'a>,
}

impl MacroPage {
    pub(crate) fn new(monitor_count: usize) -> Self {
        Self {
            selection: Selection::default(),
            center: MacroCenterKind::Tree,
            variables: Variables::new(monitor_count),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(crate) fn reload(&mut self, report: &Report) {
        self.selection = Selection::default();
        self.variables.reload(report);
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
    }

    fn variable_form_shown(&self, showing: Showing) -> bool {
        showing.page && showing.right_panel && self.center == MacroCenterKind::Variables
    }

    /// Whether `path` is one of the page's controls, which is then carried
    /// out.
    pub(crate) fn edited(&mut self, report: &Report, path: &Path) -> bool {
        self.center == MacroCenterKind::Variables
            && path.action_id().is_none()
            && self.variables.edited(report)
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
        }
    }

    /// Whether the form `edits` was opened for is still on show.
    pub(crate) fn is_shown(&self, edits: MacroEdits, showing: Showing) -> bool {
        match edits {
            MacroEdits::Variable => {
                self.variable_form_shown(showing) && self.variables.form_is_selected()
            }
        }
    }

    /// Whether `library` no longer holds what `edits` are of.
    pub(crate) fn edits_gone_in(&self, edits: MacroEdits, library: &Library) -> bool {
        match edits {
            MacroEdits::Variable => self.variables.edits_gone_in(library),
        }
    }

    pub(crate) fn save_edits(&mut self, core: &mut Core, edits: MacroEdits) {
        match edits {
            MacroEdits::Variable => self.variables.save(core),
        }
    }

    pub(crate) fn drop_edits(&mut self, report: &Report, edits: MacroEdits) {
        match edits {
            MacroEdits::Variable => self.variables.close_form(report),
        }
    }

    /// `edits` in words, as a question names them.
    pub(crate) fn describe_edits(&self, edits: MacroEdits) -> String {
        match edits {
            MacroEdits::Variable => self.variables.describe_edits(),
        }
    }

    /// Where a shortcut acts: what is selected in the middle, else the
    /// macro.
    pub(crate) fn shortcut_path(&self) -> Option<Path> {
        let shown = self.center == MacroCenterKind::Variables;
        let inside = shown.then(|| self.variables.shortcut_path()).flatten();
        inside.or_else(|| self.selection.loaded.map(Path::macro_))
    }

    pub(crate) fn view(&mut self, core: &Core) -> Shown<'_> {
        if self.center == MacroCenterKind::Variables {
            self.variables.read_runtime(&core.platform);
        }
        let (variables, variable_form) = self.variables.view();
        Shown {
            center: self.center,
            selected_broken: self.selection.broken.as_ref().map(EntityName::as_str),
            variables,
            variable_form,
        }
    }
}
