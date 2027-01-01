//! The selected macro's settings: their draft and its save. The popups of
//! the tree's toolbar are its form.

#[cfg(test)]
mod tests;

use sqyre_domain::{Key, MacroMeta};
use sqyre_persist::{Draft, Library};
use sqyre_ui::{Path, Segment};

use super::MacroId;
use crate::core::{Core, Report};
use crate::draft_slot::DraftSlot;
use crate::field_path::{key_field_at, set_key_field};
use crate::view::macros::{macro_settings_path, TreePopup};

/// The macro settings' form. Which macro is selected is told to it.
#[derive(Default)]
pub(super) struct Meta {
    open: Open,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    draft: DraftSlot<MacroMeta>,
    /// The popup the draft was opened for.
    popup: Option<TreePopup>,
}

/// The walk segments of a macro setting's field below its section,
/// when `segments` is one's path.
pub(super) fn setting_segments(segments: &[Segment]) -> Option<&[Segment]> {
    let (_section, field) = segments
        .strip_prefix(macro_settings_path().segments())?
        .split_first()?;
    Some(field)
}

impl Meta {
    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self, report: &Report) {
        self.close_form(report);
        self.open = Open::default();
    }

    /// Follow a library change: edits of settings that changed elsewhere
    /// stay, and say so.
    pub(super) fn refresh(&mut self, core: &Core) {
        if self.open.draft.rebase(core.library.handle.library()) {
            if let Some(draft) = self.open.draft.get() {
                core.report.problems.lock().warning(
                    Path::macro_(draft.target().id()),
                    "This macro's settings changed elsewhere; your edits still apply on top of the new version",
                );
            }
        }
    }

    /// Edit the settings of `selected`. The edits go with the `popup` they
    /// were made in, unless it is only `covered` by a question.
    pub(super) fn sync_form(
        &mut self,
        core: &Core,
        selected: Option<MacroId>,
        popup: Option<TreePopup>,
        covered: bool,
    ) {
        if !covered && self.open.popup != popup {
            self.open.popup = popup;
            self.close_form(&core.report);
        }
        self.open_form(core, selected);
    }

    fn open_form(&mut self, core: &Core, selected: Option<MacroId>) {
        match selected {
            Some(id) => {
                self.open.draft.open(core.library.handle.library(), id);
            }
            None => self.close_form(&core.report),
        }
    }

    /// Drop the draft, and the problems of its edits.
    pub(super) fn close_form(&mut self, report: &Report) {
        if let Some(id) = self.open.draft.close() {
            report.forget(&Path::macro_(id));
        }
    }

    /// Make the change that was saved to macro `id` by `switch` to its
    /// unsaved edits too, so saving them does not undo it.
    pub(super) fn switched(&mut self, id: MacroId, switch: impl Fn(&mut MacroMeta)) {
        let open = self.open.draft.get_mut();
        if let Some(draft) = open.filter(|draft| draft.target().id() == id) {
            switch(&mut draft.value);
            self.open.draft.measure();
        }
    }

    /// Whether `path` is one of the settings' fields, which then changed.
    /// Its Record button is the key recorder's.
    pub(super) fn edited(&mut self, path: &Path) -> bool {
        let edited = setting_segments(path.segments()).is_some() && !path.has_field("record");
        if edited {
            self.open.draft.measure();
        }
        edited
    }

    /// Whether the key field at `segments` takes a single key, when they
    /// name one.
    pub(super) fn key_field(&self, segments: &[Segment]) -> Option<bool> {
        key_field_at(&self.open.draft.get()?.value, segments)
    }

    /// Put recorded keys into the key field at `segments`.
    pub(super) fn set_key(&mut self, segments: &[Segment], chord: &[Key]) {
        let Some(draft) = self.open.draft.get_mut() else {
            return;
        };
        if set_key_field(&mut draft.value, segments, chord) {
            self.open.draft.measure();
        }
    }

    pub(super) fn save(&mut self, core: &mut Core, selected: Option<MacroId>) {
        if !self.is_dirty() {
            return;
        }
        // No whole-macro validation gate here: a macro may be unrunnable
        // for reasons outside its meta (its actions), and persist keeps
        // that as its check, not a refused commit. The meta fields are
        // bounded widgets; preview refuses what is truly refused.
        let Some(draft) = self.open.draft.get().cloned() else {
            return;
        };
        let scope = Path::macro_(draft.target().id());
        if self.open.draft.commit(core, draft, &scope) {
            self.open_form(core, selected);
        }
    }

    /// Whether the settings hold edits to save.
    pub(super) fn is_dirty(&self) -> bool {
        self.open.draft.is_dirty()
    }

    /// Whether the edits are of `selected`, in the `popup` that is open.
    pub(super) fn form_is_shown(
        &self,
        selected: Option<MacroId>,
        popup: Option<TreePopup>,
    ) -> bool {
        self.open.popup == popup && self.open.draft.is_of(selected)
    }

    /// Whether `library` no longer holds the macro being edited.
    pub(super) fn edits_gone_in(&self, library: &Library) -> bool {
        self.open.draft.is_gone_from(library)
    }

    /// The edited settings in words, as a question names them.
    pub(super) fn describe_edits(&self, library: &Library) -> String {
        let id = self.open.draft.get().map(|draft| draft.target().id());
        format!("the settings of macro “{}”", super::name_of(library, id))
    }

    /// The settings to edit in the toolbar's popups, when a macro is
    /// selected.
    pub(super) fn view(&mut self) -> Option<&mut Draft<MacroMeta>> {
        self.open.draft.get_mut()
    }
}
