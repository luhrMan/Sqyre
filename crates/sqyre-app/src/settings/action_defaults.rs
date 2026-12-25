//! Settings, Action defaults: what a new action of each type starts with
//! (`settings-preferences.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{Action, ActionType};
use sqyre_ui::{Path, Segment};

use crate::forms::ACTION_FORM;
use crate::view::settings::{has_default_fields, DefaultRow, SettingsSection};
use crate::view::PageKind;
use crate::SqyreApp;

/// Where the form's problems are reported.
fn form_path() -> Path {
    ACTION_FORM
        .iter()
        .cloned()
        .fold(Path::root(), |path, segment| path.child(segment))
}

/// `action` as the settings keep it, when it loads again.
fn kept_text(action: &Action) -> Result<String, String> {
    let text = sqyre_serialize::encode_actions(&[action]).map_err(|error| error.to_string())?;
    sqyre_serialize::decode_actions(&text).map_err(|error| error.to_string())?;
    Ok(text)
}

impl SqyreApp {
    /// What Add action adds: the type's default, or blank. A default that
    /// cannot be read is reported and left; the action is blank then.
    pub(crate) fn new_action(&mut self, action_type: ActionType) -> Action {
        let blank = Action::blank(action_type);
        let saved = &self.core.settings.value.runtime.action_defaults;
        let Some(text) = saved.get(action_type.key()) else {
            return blank;
        };
        let label = action_type.label();
        let problem = match sqyre_serialize::decode_actions(text).map(|mut held| held.pop()) {
            Ok(Some(action)) if action.action_type() == action_type => return action,
            Ok(_) => format!("The saved default for {label} is for something else"),
            Err(error) => format!("The saved default for {label} cannot be read: {error}"),
        };
        self.core.report.error(Path::root(), problem);
        blank
    }

    /// Open the selected type's default while its section shows, and
    /// close it when it does not.
    pub(crate) fn sync_default_form(&mut self) {
        let shown = self.page == PageKind::Settings
            && self.selected_section == SettingsSection::ActionDefaults;
        let wanted = shown.then_some(self.default_type);
        if self.default_form.as_ref().map(Action::action_type) == wanted {
            return;
        }
        if self.default_form.take().is_some() {
            self.core.report.forget(&form_path());
        }
        if let Some(action_type) = wanted {
            self.default_form = Some(self.new_action(action_type));
        }
    }

    /// Keep the open form as its type's default. One that would not load
    /// again is reported and not kept; a blank one needs no keeping.
    pub(crate) fn save_default(&mut self) {
        let Some(open) = &self.default_form else {
            return;
        };
        let action_type = open.action_type();
        let kept = kept_text(open);
        let blank = kept_text(&Action::blank(action_type));
        self.core.report.forget(&form_path());
        let defaults = &mut self.core.settings.value.runtime.action_defaults;
        match kept {
            Ok(text) if blank.as_ref() == Ok(&text) => {
                defaults.remove(action_type.key());
            }
            Ok(text) => {
                defaults.insert(action_type.key().to_string(), text);
            }
            Err(error) => {
                let label = action_type.label();
                let problem = format!("Could not keep this as the default for {label}: {error}");
                self.core.report.error(form_path(), problem);
            }
        }
    }

    /// Start new actions of the open form's type blank again.
    pub(crate) fn reset_default(&mut self) {
        let Some(open) = self.default_form.take() else {
            return;
        };
        let defaults = &mut self.core.settings.value.runtime.action_defaults;
        defaults.remove(open.action_type().key());
        self.core.report.forget(&form_path());
        self.sync_default_form();
    }

    /// Select the type whose default `path` names.
    pub(crate) fn select_default_type(&mut self, path: &Path) -> bool {
        let section = SettingsSection::ActionDefaults.path();
        let Some([Segment::Named(name)]) = path.segments().strip_prefix(section.segments()) else {
            return false;
        };
        let named = sqyre_domain::action_type_table()
            .iter()
            .find(|meta| meta.label == *name);
        if let Some(meta) = named {
            self.default_type = meta.action_type;
        }
        named.is_some()
    }

    /// The types that have fields to set, and whether each starts as
    /// something but blank.
    pub(crate) fn default_rows(&self) -> Vec<DefaultRow> {
        let defaults = &self.core.settings.value.runtime.action_defaults;
        sqyre_domain::action_type_table()
            .iter()
            .filter(|meta| has_default_fields(&Action::blank(meta.action_type).kind))
            .map(|meta| DefaultRow {
                label: meta.label,
                selected: meta.action_type == self.default_type,
                changed: defaults.contains_key(meta.action_type.key()),
            })
            .collect()
    }
}
