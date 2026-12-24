//! The selected macro's settings: their draft and its save.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, MacroMeta};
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
    pub(crate) fn ensure_meta_draft(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        if self
            .meta_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == macro_id)
        {
            return;
        }
        let library = self.core.library.handle.library();
        let Some(target) = library.target::<kind::Macro>(macro_id) else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        match library.draft::<MacroMeta>(target) {
            Some(draft) => {
                self.meta_base = Some(draft.value.clone());
                self.meta_draft = Some(draft);
                self.recompute_meta_dirty();
            }
            None => {
                self.meta_draft = None;
                self.meta_base = None;
                self.meta_dirty = false;
            }
        }
    }

    /// The meta draft's dirty measure, over wire bytes like the action's.
    pub(crate) fn recompute_meta_dirty(&mut self) {
        self.meta_dirty = match (&self.meta_draft, &self.meta_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    pub(crate) fn save_meta(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        if !self.meta_dirty {
            return;
        }
        // No whole-macro validation gate here: a macro may be unrunnable
        // for reasons outside its meta (its actions), and persist keeps
        // that as its check, not a refused commit. The meta fields are
        // bounded widgets; preview refuses what is truly refused.
        let Some(draft) = self.meta_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::macro_(macro_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.core.report.problems.lock().retain_not_at(&scope);
                self.meta_base = None;
                self.refresh_derived();
                self.ensure_meta_draft();
            }
            false => {
                let library = self.core.library.handle.library();
                if let Some(target) = library.target::<kind::Macro>(macro_id) {
                    if let Some(mut fresh) = library.draft::<MacroMeta>(target) {
                        self.meta_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.meta_draft = Some(fresh);
                        self.recompute_meta_dirty();
                    }
                }
            }
        }
    }
}
