//! The Variables view: the declared variable's draft, and warnings about
//! unknown names.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityName};
use sqyre_persist::Op;
use sqyre_ui::{Path, Segment};
use sqyre_validate::WarningSeg;

use crate::view::macros::{variable_path, VariableRow};
use crate::SqyreApp;

impl SqyreApp {
    /// The selected macro's known variable spellings, for
    /// `{variable}`/`@` completion (`fields.md`): declared and
    /// bound names in name order, from the one collection in
    /// domain. Runs at commits and intent batches, never per
    /// frame.
    pub(crate) fn sync_variable_names(&mut self) {
        let names = match self
            .selected_macro
            .and_then(|id| self.core.library.handle.library().macros().by_id(id))
        {
            Some((_, macro_)) => {
                let known = sqyre_domain::collect_known_variable_names(macro_);
                let mut names: Vec<String> =
                    known.iter().map(|name| name.as_str().to_string()).collect();
                names.sort_by(|a, b| {
                    sqyre_domain::NameKey::of(a).cmp(&sqyre_domain::NameKey::of(b))
                });
                names
            }
            None => Vec::new(),
        };
        self.core.cx.set_variable_names(names);
    }

    /// Unknown-variable warnings on the selected macro's action
    /// fields (fields.md: shown on the field, never blocking a
    /// save), synced like the settings problems: the desired set
    /// comes from the selected action's draft where there is one
    /// and from the saved tree elsewhere, diffed against what was
    /// reported. Runs on commits and intent batches, never per
    /// frame.
    pub(crate) fn sync_unknown_variable_warnings(&mut self) {
        let desired: Vec<(Path, String)> = match self.selected_macro {
            None => Vec::new(),
            Some(macro_id) => {
                let library = self.core.library.handle.library();
                match library.macros().by_id(macro_id) {
                    None => Vec::new(),
                    Some((_, macro_)) => {
                        let selected_action = self.selected_action;
                        let draft_value = self.draft.as_ref().map(|draft| &draft.value);
                        let mut desired = Vec::new();
                        macro_.root.walk(&mut |action| {
                            let value = if Some(action.id) == selected_action {
                                draft_value.unwrap_or(action)
                            } else {
                                action
                            };
                            let warnings =
                                sqyre_validate::action_unknown_variable_warnings(value, macro_);
                            for warning in warnings {
                                let mut path = Path::action(action.id);
                                for seg in warning.path {
                                    path = path.child(match seg {
                                        WarningSeg::Field(key) => Segment::Field(key),
                                        WarningSeg::Row(index) => Segment::Index(index),
                                    });
                                }
                                desired.push((path, warning.unknown.to_string()));
                            }
                        });
                        desired
                    }
                }
            }
        };
        let mut problems = self.core.report.problems.lock();
        for (path, message) in &self.core.report.variables {
            if !desired.contains(&(path.clone(), message.clone())) {
                problems.retain_not_at(path);
            }
        }
        for (path, message) in &desired {
            if !self
                .core
                .report
                .variables
                .iter()
                .any(|(p, m)| p == path && m == message)
            {
                problems.retain_not_at(path);
                problems.warning(path.clone(), message.clone());
            }
        }
        self.core.report.variables = desired;
    }

    /// The selected macro's declared variables, with the Number-start
    /// problem marked per row; a selected variable it does not
    /// declare is dropped.
    pub(crate) fn recompute_variable_rows(&mut self) {
        let library = self.core.library.handle.library();
        self.variable_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| {
                macro_
                    .variable_decls
                    .entries()
                    .map(|(id, name, decl)| VariableRow {
                        id,
                        name: name.as_str().to_string(),
                        kind_label: decl.type_.label().to_string(),
                        problem: !sqyre_validate::number_variable_start_ok(decl),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if self
            .selected_variable
            .is_some_and(|id| !self.variable_rows.iter().any(|row| row.id == id))
        {
            self.selected_variable = None;
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
        }
    }

    pub(crate) fn ensure_var_draft(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        if self
            .var_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == variable_id)
        {
            return;
        }
        let library = self.core.library.handle.library();
        let Some(target) = library.target::<kind::Variable>(variable_id) else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        match library.draft::<sqyre_domain::VariableDecl>(target) {
            Some(draft) => {
                self.var_base = Some(draft.value.clone());
                self.var_draft = Some(draft);
                self.recompute_var_dirty();
            }
            None => {
                self.var_draft = None;
                self.var_base = None;
                self.var_dirty = false;
            }
        }
    }

    pub(crate) fn recompute_var_dirty(&mut self) {
        self.var_dirty = match (&self.var_draft, &self.var_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    pub(crate) fn save_var(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            return;
        };
        if !self.var_dirty {
            return;
        }
        // The Number-start check is this draft's own gate: an unusable
        // start keeps the draft for fixing (the walk shows the row's
        // problem; saving elsewhere would not rewrite it either way).
        if let Some(draft) = &self.var_draft {
            if !sqyre_validate::number_variable_start_ok(&draft.value) {
                let name = self
                    .variable_rows
                    .iter()
                    .find(|row| row.id == variable_id)
                    .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                    .unwrap_or_else(|| EntityName::new(""));
                self.core.report.error(
                    variable_path(variable_id),
                    sqyre_validate::ValidateError::NumberVariableStart { name }.to_string(),
                );
                return;
            }
        }
        let Some(draft) = self.var_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = variable_path(variable_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.core.report.problems.lock().retain_not_at(&scope);
                self.var_base = None;
                self.refresh_derived();
                self.ensure_var_draft();
            }
            false => {
                let library = self.core.library.handle.library();
                if let Some(target) = library.target::<kind::Variable>(variable_id) {
                    if let Some(mut fresh) = library.draft::<sqyre_domain::VariableDecl>(target) {
                        self.var_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.var_draft = Some(fresh);
                        self.recompute_var_dirty();
                    }
                }
            }
        }
    }
}
