//! The selected macro's settings: their draft and its save.

#[cfg(test)]
mod tests;

use sqyre_persist::Op;
use sqyre_ui::{Path, Segment};

use crate::view::macros::macro_settings_path;
use crate::SqyreApp;

/// The walk segments of a macro setting's field below its section,
/// when `segments` is one's path.
pub(crate) fn macro_setting_segments(segments: &[Segment]) -> Option<&[Segment]> {
    let (_section, field) = segments
        .strip_prefix(macro_settings_path().segments())?
        .split_first()?;
    Some(field)
}

impl SqyreApp {
    /// Open the selected macro's settings for editing.
    pub(crate) fn ensure_meta_draft(&mut self) {
        match self.selected_macro {
            Some(id) => {
                self.meta_draft.open(self.core.library.handle.library(), id);
            }
            None => self.close_meta_draft(),
        }
    }

    pub(crate) fn save_meta(&mut self) {
        if !self.meta_draft.is_dirty() {
            return;
        }
        // No whole-macro validation gate here: a macro may be unrunnable
        // for reasons outside its meta (its actions), and persist keeps
        // that as its check, not a refused commit. The meta fields are
        // bounded widgets; preview refuses what is truly refused.
        let Some(draft) = self.meta_draft.get().cloned() else {
            return;
        };
        let scope = Path::macro_(draft.target().id());
        if self.core.commit(vec![Op::update(draft)], &scope) {
            self.core.report.problems.lock().retain_not_at(&scope);
            self.meta_draft.clear();
            self.ensure_meta_draft();
        }
    }
}
