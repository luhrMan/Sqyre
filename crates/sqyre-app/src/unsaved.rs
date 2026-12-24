//! Unsaved edits: which forms hold some, and the question asked before
//! anything drops them (`fields.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, EntityName};
use sqyre_persist::{Library, Replace};
use sqyre_ui::{Command, Intent, Path};

use crate::confirms::PendingRename;
use crate::data::draft::DataDesired;
use crate::data::entities::DataTarget;
use crate::macros::builders::YamlSource;
use crate::view::data::{DataSelection, DataTab};
use crate::view::macros::{MacroCenterKind, TreePopup};
use crate::view::overlays::{push_listed, UnsavedPrompt};
use crate::view::PageKind;
use crate::SqyreApp;

/// A name being typed, which Enter saves.
pub struct NameEdit<T> {
    /// What is being named.
    of: Option<T>,
    saved: String,
    pub text: String,
}

impl<T> Default for NameEdit<T> {
    fn default() -> Self {
        Self {
            of: None,
            saved: String::new(),
            text: String::new(),
        }
    }
}

impl<T: Copy + PartialEq> NameEdit<T> {
    /// Show the name `of` has now, keeping what was typed over it.
    pub(crate) fn follow(&mut self, of: T, name: &str) {
        let keep = self.of == Some(of) && self.is_dirty() && self.text.trim() != name;
        self.of = Some(of);
        if self.saved != name {
            self.saved = name.to_string();
        }
        if !keep && self.text != name {
            self.text = name.to_string();
        }
    }

    /// Name nothing, dropping what was typed.
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn of(&self) -> Option<T> {
        self.of
    }

    /// Whether a name was typed that is not the saved one.
    pub(crate) fn is_dirty(&self) -> bool {
        self.of.is_some() && self.text.trim() != self.saved
    }

    fn revert(&mut self) {
        self.text = self.saved.clone();
    }
}

/// One thing that holds edits until they are saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edits {
    Action,
    MacroName,
    MacroSettings,
    Variable,
    Data,
    DataName,
    VariantName,
    /// Last: saving it makes the macro anew, its actions included.
    Yaml,
}

impl Edits {
    const ALL: [Self; 8] = [
        Self::Action,
        Self::MacroName,
        Self::MacroSettings,
        Self::Variable,
        Self::Data,
        Self::DataName,
        Self::VariantName,
        Self::Yaml,
    ];
}

/// What the window shows: all that decides which forms do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Place {
    page: PageKind,
    macro_view: MacroCenterKind,
    right_panel: bool,
    selected_macro: Option<EntityId<kind::Macro>>,
    selected_broken: Option<EntityName<kind::Macro>>,
    selected_action: Option<EntityId<kind::Action>>,
    selected_actions: Vec<EntityId<kind::Action>>,
    selected_variable: Option<EntityId<kind::Variable>>,
    tree_popup: Option<TreePopup>,
    data_tab: DataTab,
    selected_program: Option<EntityId<kind::Program>>,
    selected_broken_program: Option<EntityName<kind::Program>>,
    selected_data: Option<DataSelection>,
    selected_variant: Option<EntityId<kind::Variant>>,
}

/// What the user was doing when unsaved edits stood in its way.
pub(crate) enum Then {
    Go(Box<Place>),
    Do(Intent),
    Rename {
        pending: PendingRename,
        replace: Option<Replace>,
        scope: Path,
    },
    Quit,
}

/// The question about unsaved edits, while it waits for its answer.
pub(crate) struct Leaving {
    lost: Vec<Edits>,
    then: Then,
    /// The popup the edits are in, closed while the question shows.
    popup: Option<TreePopup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Save,
    Discard,
    Cancel,
}

impl SqyreApp {
    pub(crate) fn place(&self) -> Place {
        Place {
            page: self.page,
            macro_view: self.macro_view,
            right_panel: self.core.settings.value.ui.right_panel_open,
            selected_macro: self.selected_macro,
            selected_broken: self.selected_broken.clone(),
            selected_action: self.selected_action,
            selected_actions: self.selected_actions.clone(),
            selected_variable: self.selected_variable,
            tree_popup: self.tree_popup,
            data_tab: self.data_tab,
            selected_program: self.selected_program,
            selected_broken_program: self.selected_broken_program.clone(),
            selected_data: self.selected_data,
            selected_variant: self.selected_variant,
        }
    }

    fn go_to(&mut self, place: Place) {
        self.page = place.page;
        self.macro_view = place.macro_view;
        self.core.settings.value.ui.right_panel_open = place.right_panel;
        self.selected_macro = place.selected_macro;
        self.selected_broken = place.selected_broken;
        self.selected_action = place.selected_action;
        self.selected_actions = place.selected_actions;
        self.selected_variable = place.selected_variable;
        self.tree_popup = place.tree_popup;
        self.data_tab = place.data_tab;
        self.selected_program = place.selected_program;
        self.selected_broken_program = place.selected_broken_program;
        self.selected_data = place.selected_data;
        self.selected_variant = place.selected_variant;
        // The rows of both lists, the tree and the panels follow.
        self.refresh_derived();
    }

    /// Whether `edits` holds something to save.
    fn is_unsaved(&self, edits: Edits) -> bool {
        match edits {
            Edits::Action => self.draft.is_dirty(),
            Edits::MacroName => self.macro_name.is_dirty(),
            Edits::MacroSettings => self.meta_draft.is_dirty(),
            Edits::Variable => self.var_draft.is_dirty(),
            Edits::Data => self.data_dirty(),
            Edits::DataName => self.data_name.is_dirty(),
            Edits::VariantName => self.variant_name.is_dirty(),
            Edits::Yaml => self.yaml_dirty(),
        }
    }

    /// Whether the form `edits` was opened for is still on show.
    fn is_shown(&self, edits: Edits) -> bool {
        match edits {
            Edits::Action => {
                self.action_form_shown()
                    && self.draft.get().map(|d| d.target().id()) == self.selected_action
            }
            Edits::MacroName => {
                self.page == PageKind::Macros && self.macro_name.of() == self.selected_macro
            }
            Edits::MacroSettings => {
                self.tree_popup == self.meta_popup
                    && self.meta_draft.get().map(|d| d.target().id()) == self.selected_macro
            }
            Edits::Variable => {
                self.variable_form_shown()
                    && self.var_draft.get().map(|d| d.target().id()) == self.selected_variable
            }
            Edits::Data => {
                self.data_form_shown()
                    && self.data_draft.as_ref().map(|d| d.edits()) == self.desired_data()
            }
            Edits::DataName => self.data_form_shown() && self.data_name.of() == self.desired_data(),
            Edits::VariantName => self.data_form_shown() && self.renamed_variant().is_some(),
            Edits::Yaml => {
                self.yaml_shown() && self.yaml_source.as_ref() == Some(&self.yaml_wanted())
            }
        }
    }

    /// The icon variant being renamed, while its item's form is the one open.
    pub(crate) fn renamed_variant(&self) -> Option<DataTarget> {
        let id = self.variant_name.of()?;
        let (Some(program), Some(DataSelection::Item(item))) =
            (self.selected_program, self.selected_data)
        else {
            return None;
        };
        let variants = self.core.library.handle.library().variants(item)?;
        variants.by_id(id)?;
        Some(DataTarget::Variant(program, item, id))
    }

    fn unsaved(&self, which: impl Fn(Edits) -> bool) -> Vec<Edits> {
        let all = Edits::ALL.into_iter();
        all.filter(|edits| self.is_unsaved(*edits) && which(*edits))
            .collect()
    }

    /// Whether anything at all waits to be saved.
    pub(crate) fn any_unsaved(&self) -> bool {
        Edits::ALL.into_iter().any(|edits| self.is_unsaved(edits))
    }

    /// The unsaved edits of what `library` no longer holds.
    pub(crate) fn unsaved_gone_in(&self, library: &Library) -> Vec<Edits> {
        let macro_gone = |id: EntityId<kind::Macro>| library.target::<kind::Macro>(id).is_none();
        self.unsaved(|edits| match edits {
            Edits::Action => self.draft.get().is_some_and(|draft| {
                let id = draft.target().id();
                library.target::<kind::Action>(id).is_none()
            }),
            Edits::MacroName => self.macro_name.of().is_some_and(macro_gone),
            Edits::MacroSettings => {
                let draft = self.meta_draft.get();
                draft.is_some_and(|draft| macro_gone(draft.target().id()))
            }
            Edits::Variable => self.var_draft.get().is_some_and(|draft| {
                let id = draft.target().id();
                library.target::<kind::Variable>(id).is_none()
            }),
            Edits::Data => {
                let draft = self.data_draft.as_ref();
                draft.is_some_and(|draft| draft.edits().name(library).is_none())
            }
            Edits::DataName => {
                let of = self.data_name.of();
                of.is_some_and(|of| of.name(library).is_none())
            }
            Edits::VariantName => {
                let of = self.variant_name.of();
                of.is_some_and(|id| library.target::<kind::Variant>(id).is_none())
            }
            Edits::Yaml => match &self.yaml_source {
                Some(YamlSource::Loaded(id)) => macro_gone(*id),
                Some(YamlSource::Broken(name)) => {
                    !library.broken_macros().iter().any(|b| b.name() == name)
                }
                Some(YamlSource::New) | None => false,
            },
        })
    }

    /// Stay where unsaved edits are, and ask about them, when what shows
    /// now would hide them. Every way of hiding a form comes through here.
    pub(crate) fn hold_unsaved(&mut self) {
        if let Some(leaving) = &self.leaving {
            let mut held = self.shown.clone().unwrap_or_else(|| self.place());
            held.tree_popup = None;
            if self.place() == held {
                return;
            }
            if matches!(leaving.then, Then::Quit) {
                self.call_off_restart();
            }
            self.leaving = None;
        }
        let lost = self.unsaved(|edits| !self.is_shown(edits));
        if lost.is_empty() {
            return;
        }
        let to = self.place();
        self.go_to(self.shown.clone().unwrap_or_else(|| to.clone()));
        self.ask_about(lost, Then::Go(Box::new(to)));
    }

    /// Ask what to do with the edits in `lost`, then do `then`. Whether
    /// there was something to ask; if not, nothing was done.
    pub(crate) fn ask_first(&mut self, lost: Vec<Edits>, then: Then) -> bool {
        let ask = !lost.is_empty();
        if ask {
            self.ask_about(lost, then);
        }
        ask
    }

    fn ask_about(&mut self, lost: Vec<Edits>, then: Then) {
        let popup = match self.leaving.take() {
            Some(leaving) => leaving.popup,
            None => self.tree_popup.take(),
        };
        self.leaving = Some(Leaving { lost, then, popup });
    }

    /// Ask about the unsaved edits that `library`, the one to come, has no
    /// place for.
    pub(crate) fn ask_before_losing(&mut self, library: &Library, then: Then) -> bool {
        self.ask_first(self.unsaved_gone_in(library), then)
    }

    /// Ask about the unsaved edits of a macro that is about to be made
    /// anew from its YAML.
    pub(crate) fn ask_before_yaml(&mut self, then: Then) -> bool {
        let lost = self.unsaved(|edits| matches!(edits, Edits::Action | Edits::MacroName));
        self.ask_first(lost, then)
    }

    /// Quit, asking first while anything is unsaved.
    pub(crate) fn quit(&mut self) {
        if !self.ask_first(self.unsaved(|_| true), Then::Quit) {
            self.quit_now();
        } else if self.tray_hidden {
            self.set_tray_visible(true);
        }
    }

    fn quit_now(&mut self) {
        sqyre_ports::diag::set_process_exiting();
        self.core.cx.request_quit();
    }

    /// The question's answer. A save that does not land stays with the
    /// edits, where its problem shows.
    pub(crate) fn answer_unsaved(&mut self, answer: Answer) {
        let Some(leaving) = self.leaving.take() else {
            return;
        };
        self.tree_popup = leaving.popup;
        let from = self.selected_macro;
        let go = match answer {
            Answer::Cancel => false,
            Answer::Save => self.save_unsaved(&leaving.lost),
            Answer::Discard => {
                for edits in leaving.lost {
                    self.drop_unsaved(edits);
                }
                true
            }
        };
        if !go {
            if matches!(leaving.then, Then::Quit) {
                // An update's restart was called off with it.
                self.call_off_restart();
            }
            return;
        }
        match leaving.then {
            Then::Go(mut to) => {
                // Saved as YAML, the macro is a new one.
                if to.selected_macro == from && self.selected_macro != from {
                    to.selected_macro = self.selected_macro;
                    to.selected_action = None;
                }
                self.go_to(*to);
            }
            // Undo would take back the save itself.
            Then::Do(Intent::Run(_, Command::Undo | Command::Redo)) if answer == Answer::Save => {}
            Then::Do(intent) => self.take(intent),
            Then::Rename {
                pending,
                replace,
                scope,
            } => self.land_rename(&pending, replace, &scope),
            Then::Quit => self.quit_now(),
        }
    }

    /// Save each of `lost`; whether all of it landed.
    fn save_unsaved(&mut self, lost: &[Edits]) -> bool {
        if self.refused_by_run(Path::root(), "save") {
            return false;
        }
        for edits in lost {
            if !self.is_unsaved(*edits) {
                continue;
            }
            match edits {
                Edits::Action => self.save_draft(),
                Edits::MacroName => {
                    if let Some(id) = self.macro_name.of() {
                        self.rename_selected(&Path::macro_(id));
                    }
                }
                Edits::MacroSettings => self.save_meta(),
                Edits::Variable => self.save_var(),
                Edits::Data => self.save_data(),
                Edits::DataName => {
                    if let Some(target) = self.data_name_target() {
                        self.rename_data(target);
                    }
                }
                Edits::VariantName => {
                    if let Some(target) = self.renamed_variant() {
                        self.rename_data(target);
                    }
                }
                Edits::Yaml => self.save_yaml(false),
            }
            self.refresh_if_changed();
            self.sync_names();
            // Not saved, or another question came up.
            if self.is_unsaved(*edits) || self.leaving.is_some() {
                return false;
            }
        }
        true
    }

    fn drop_unsaved(&mut self, edits: Edits) {
        match edits {
            Edits::Action => self.close_action_draft(),
            Edits::MacroName => self.macro_name.revert(),
            Edits::MacroSettings => self.close_meta_draft(),
            Edits::Variable => self.close_var_draft(),
            Edits::Data => self.close_data_draft(),
            Edits::DataName => self.data_name.revert(),
            Edits::VariantName => self.variant_name.close(),
            Edits::Yaml => self.close_yaml(),
        }
    }

    /// Keep the name fields on what is selected.
    pub(crate) fn sync_names(&mut self) {
        let library = self.core.library.handle.library();
        let macro_ = self.selected_macro.and_then(|id| {
            let (name, _) = library.macros().by_id(id)?;
            Some((id, name.as_str()))
        });
        match macro_ {
            Some((id, name)) => self.macro_name.follow(id, name),
            None => self.macro_name.close(),
        }
        let data = self.desired_data();
        match data.and_then(|of| Some((of, of.name(library)?))) {
            Some((of, name)) => self.data_name.follow(of, &name),
            None => self.data_name.close(),
        }
        let variant = self.renamed_variant().and_then(|target| match target {
            DataTarget::Variant(_, item, id) => {
                let (name, ()) = library.variants(item)?.by_id(id)?;
                Some((id, name.as_str()))
            }
            _ => None,
        });
        match variant {
            Some((id, name)) if self.data_form_shown() => self.variant_name.follow(id, name),
            _ => self.variant_name.close(),
        }
    }

    /// What the Data Editor's name field renames.
    fn data_name_target(&self) -> Option<DataTarget> {
        let program = self.selected_program?;
        Some(match self.data_name.of()? {
            DataDesired::Program(id) => DataTarget::Program(id),
            DataDesired::Entity(selection) => match selection {
                DataSelection::Item(id) => DataTarget::Item(program, id),
                DataSelection::Point(id) => DataTarget::Point(program, id),
                DataSelection::SearchArea(id) => DataTarget::SearchArea(program, id),
                DataSelection::Mask(id) => DataTarget::Mask(program, id),
                DataSelection::Atlas(id) => DataTarget::Atlas(program, id),
                DataSelection::OverlayButton(id) => DataTarget::OverlayButton(program, id),
            },
        })
    }

    /// `edits` in words, as the question names it.
    fn describe(&self, edits: Edits) -> String {
        let library = self.core.library.handle.library();
        let macro_name = |id: Option<EntityId<kind::Macro>>| {
            let found = id.and_then(|id| library.macros().by_id(id));
            found.map_or(String::new(), |(name, _)| name.as_str().to_string())
        };
        match edits {
            Edits::Action => {
                let name = self.draft.get().map(|draft| draft.value.display_name());
                format!("action “{}”", name.unwrap_or_default())
            }
            Edits::MacroName => {
                format!("the name of macro “{}”", macro_name(self.macro_name.of()))
            }
            Edits::MacroSettings => {
                let id = self.meta_draft.get().map(|draft| draft.target().id());
                format!("the settings of macro “{}”", macro_name(id))
            }
            Edits::Variable => {
                let id = self.var_draft.get().map(|draft| draft.target().id());
                let row = self.variable_rows.iter().find(|row| Some(row.id) == id);
                format!("variable “{}”", row.map_or("", |row| row.name.as_str()))
            }
            Edits::Data => {
                let draft = self.data_draft.as_ref();
                draft.map_or(String::new(), |draft| {
                    let name = draft.edits().name(library).unwrap_or_default();
                    format!("{} “{name}”", draft.noun())
                })
            }
            Edits::DataName => {
                let name = self.data_name.of().and_then(|of| of.name(library));
                format!("the name of “{}”", name.unwrap_or_default())
            }
            Edits::VariantName => {
                format!("the name of icon variant “{}”", self.variant_name.saved)
            }
            Edits::Yaml => match &self.yaml_source {
                Some(YamlSource::Loaded(id)) => {
                    format!("the YAML of macro “{}”", macro_name(Some(*id)))
                }
                Some(YamlSource::Broken(name)) => format!("the YAML of macro “{}”", name.as_str()),
                Some(YamlSource::New) | None => "the YAML of a new macro".to_string(),
            },
        }
    }

    /// What a delete that takes `lost` with it adds to its prompt.
    pub(crate) fn lost_line(&self, lost: &[Edits]) -> Option<String> {
        let names: Vec<String> = lost.iter().map(|edits| self.describe(*edits)).collect();
        (!names.is_empty()).then(|| format!("Unsaved changes are lost: {}.", names.join(", ")))
    }

    /// The question, once no other prompt is in front of it.
    pub(crate) fn unsaved_prompt(&self) -> Option<UnsavedPrompt> {
        let leaving = self.leaving.as_ref().filter(|_| !self.prompt_waiting())?;
        let names: Vec<String> = leaving.lost.iter().map(|e| self.describe(*e)).collect();
        Some(match &names[..] {
            [name] => UnsavedPrompt {
                message: format!("Save your changes to {name}?"),
                lines: Vec::new(),
            },
            _ => {
                let mut text = "You changed:".to_string();
                push_listed(&mut text, &names);
                UnsavedPrompt {
                    message: "Save your changes?".to_string(),
                    lines: vec![text],
                }
            }
        })
    }

    /// Whether another prompt has the window.
    pub(crate) fn prompt_waiting(&self) -> bool {
        self.core.platform.bridges.recording.status().is_some()
            || self.intro.is_some()
            || self.pending_delete.is_some()
            || self.pending_recording.is_some()
            || self.pending_replace.is_some()
            || self.stale_yaml
            || self.backup.opened.is_some()
            || self.key_record.is_some()
            || !self.chooser_rows.is_empty()
            || self.prompt_service.pending().is_some()
    }
}
