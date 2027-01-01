//! Settings, Action defaults: what a new action of each type starts with
//! (`settings-preferences.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{Action, ActionType, ActionTypeMeta, NewValues};
use sqyre_persist::Settings;
use sqyre_ui::{ActionTypeRow, Path, Segment};

use crate::core::Core;
use crate::forms::ACTION_FORM;
use crate::view::settings::{has_default_fields, DefaultFormView, SettingsSection};

/// Where the form's problems are reported.
fn form_path() -> Path {
    Path::root().join(ACTION_FORM.iter().copied())
}

/// `action` as the settings keep it, when it loads again.
fn kept_text(action: &Action) -> Result<String, String> {
    let text = sqyre_serialize::encode_actions(&[action]).map_err(|error| error.to_string())?;
    sqyre_serialize::decode_actions(&text).map_err(|error| error.to_string())?;
    Ok(text)
}

/// The type of action that one of `segments` is the name of.
pub(crate) fn type_named_in(segments: &[Segment]) -> Option<ActionType> {
    let mut types = sqyre_domain::action_type_table().iter();
    let named = types.find(|meta| segments.contains(&Segment::Named(meta.label)));
    named.map(|meta| meta.action_type)
}

/// What Add action adds: the type's default, or blank. A default that
/// cannot be read is reported and left; the action is blank then.
pub(crate) fn new_action(core: &Core, action_type: ActionType) -> Action {
    match saved_default(&core.settings.value, action_type) {
        Some(Ok(action)) => action,
        Some(Err(problem)) => {
            core.report
                .error(SettingsSection::default_path(action_type), problem);
            Action::blank(action_type)
        }
        None => Action::blank(action_type),
    }
}

/// The default `settings` hold for the type, or why it cannot be used.
fn saved_default(settings: &Settings, action_type: ActionType) -> Option<Result<Action, String>> {
    let text = settings.runtime.action_defaults.get(action_type.key())?;
    let label = action_type.label();
    Some(
        match sqyre_serialize::decode_actions(text).map(|mut held| held.pop()) {
            Ok(Some(action)) if action.action_type() == action_type => Ok(action),
            Ok(_) => Err(format!(
                "The saved default for {label} is for something else"
            )),
            Err(error) => Err(format!(
                "The saved default for {label} cannot be read: {error}"
            )),
        },
    )
}

/// What new actions and overlay buttons start with, as `settings` say. A
/// default that cannot be used is left out: [`new_action`] reports it.
pub(super) fn new_values(settings: &Settings) -> NewValues {
    let mut new = NewValues::default();
    for &action_type in ActionType::ALL {
        if let Some(Ok(action)) = saved_default(settings, action_type) {
            new.set_action(action.kind);
        }
    }
    new.set(settings.overlay.new_button());
    new.set(settings.overlay.new_gate());
    new
}

/// The names of the types that have fields to set.
pub(crate) fn type_labels() -> impl Iterator<Item = &'static str> {
    types().map(|meta| meta.label)
}

/// The types that have fields to set, category by category.
fn types() -> impl Iterator<Item = &'static ActionTypeMeta> {
    let table = sqyre_domain::action_type_table().iter();
    let with_fields =
        table.filter(|meta| has_default_fields(&Action::blank(meta.action_type).kind));
    let mut types: Vec<_> = with_fields.collect();
    types.sort_by_key(|meta| meta.category);
    types.into_iter()
}

/// The type Action defaults selects when it opens with none.
const FIRST: ActionType = ActionType::Move;

/// The Action defaults section.
pub(super) struct ActionDefaults {
    selected: Option<ActionType>,
    /// The selected type's default being edited, while the section shows.
    form: Option<Action>,
}

impl Default for ActionDefaults {
    fn default() -> Self {
        Self {
            selected: Some(FIRST),
            form: None,
        }
    }
}

impl ActionDefaults {
    /// Open the selected type's default while the section is `shown`, and
    /// close it when it is not.
    pub(super) fn sync_form(&mut self, core: &Core, shown: bool) {
        let wanted = shown.then_some(self.selected).flatten();
        if self.form.as_ref().map(Action::action_type) == wanted {
            return;
        }
        if self.form.take().is_some() {
            core.report.forget(&form_path());
        }
        if let Some(action_type) = wanted {
            self.form = Some(new_action(core, action_type));
        }
    }

    pub(super) fn open(&self) -> Option<&Action> {
        self.form.as_ref()
    }

    /// Edit the open default, and keep it when `change` says it did.
    pub(super) fn edit(&mut self, core: &mut Core, change: impl FnOnce(&mut Action) -> bool) {
        if self.form.as_mut().is_some_and(change) {
            self.save(core);
        }
    }

    /// A field of the form changed, or its reset was pressed.
    pub(super) fn edited(&mut self, core: &mut Core, path: &Path) {
        if path.has_field("default-reset") {
            self.reset(core);
        } else {
            self.save(core);
        }
    }

    /// Keep the open form as its type's default. One that would not load
    /// again is reported and not kept; a blank one needs no keeping.
    fn save(&self, core: &mut Core) {
        let Some(open) = &self.form else {
            return;
        };
        let action_type = open.action_type();
        let kept = kept_text(open);
        let blank = kept_text(&Action::blank(action_type));
        core.report.forget(&form_path());
        let defaults = &mut core.settings.value.runtime.action_defaults;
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
                core.report.error(form_path(), problem);
            }
        }
    }

    /// Start new actions of the open form's type blank again.
    fn reset(&mut self, core: &mut Core) {
        let Some(open) = self.form.take() else {
            return;
        };
        let defaults = &mut core.settings.value.runtime.action_defaults;
        defaults.remove(open.action_type().key());
        core.report.forget(&form_path());
        self.sync_form(core, true);
    }

    /// Select the type whose default `path` names.
    pub(super) fn select(&mut self, path: &Path) -> bool {
        let section = SettingsSection::ActionDefaults.path();
        let Some(row @ [_]) = path.segments().strip_prefix(section.segments()) else {
            return false;
        };
        let named = type_named_in(row);
        if named.is_some() {
            self.selected = named;
        }
        named.is_some()
    }

    /// Unselect the type; Action defaults stays.
    pub(super) fn deselect(&mut self) {
        self.selected = None;
    }

    /// The first type, when the section opens with none selected.
    pub(super) fn select_first(&mut self) {
        if self.selected.is_none() {
            self.selected = Some(FIRST);
        }
    }

    /// The types that have fields to set, and whether each starts as
    /// something but blank.
    pub(super) fn rows(&self, settings: &Settings) -> Vec<ActionTypeRow> {
        let defaults = &settings.runtime.action_defaults;
        types()
            .map(|meta| ActionTypeRow {
                action_type: meta.action_type,
                selected: Some(meta.action_type) == self.selected,
                changed: defaults.contains_key(meta.action_type.key()),
            })
            .collect()
    }

    /// The open default's form, beside the section's `rows`.
    pub(super) fn view(&mut self, rows: &[ActionTypeRow]) -> Option<DefaultFormView<'_>> {
        let changed = rows.iter().any(|row| row.selected && row.changed);
        let action = self.form.as_mut()?;
        Some(DefaultFormView { action, changed })
    }
}
