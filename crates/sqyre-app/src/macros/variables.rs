//! The Variables view: the declared variable's draft, and warnings about
//! unknown names.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityName};
use sqyre_persist::Op;
use sqyre_ui::{Path, ProblemMark, Segment};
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
                        let draft_value = self.draft.get().map(|draft| &draft.value);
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
                        problem: (!sqyre_validate::number_variable_start_ok(decl))
                            .then(|| ProblemMark::error("The starting value is not a number")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if self
            .selected_variable
            .is_some_and(|id| !self.variable_rows.iter().any(|row| row.id == id))
        {
            self.selected_variable = None;
            self.close_var_draft();
        }
    }

    /// Open the selected variable for editing.
    pub(crate) fn ensure_var_draft(&mut self) {
        let opened = self
            .selected_variable
            .is_some_and(|id| self.var_draft.open(self.core.library.handle.library(), id));
        if !opened {
            self.close_var_draft();
        }
    }

    pub(crate) fn save_var(&mut self) {
        if !self.var_draft.is_dirty() {
            return;
        }
        let Some(draft) = self.var_draft.get().cloned() else {
            return;
        };
        let variable_id = draft.target().id();
        let scope = variable_path(variable_id);
        // The Number-start check is this draft's own gate: an unusable
        // start keeps the draft for fixing (the walk shows the row's
        // problem; saving elsewhere would not rewrite it either way).
        if !sqyre_validate::number_variable_start_ok(&draft.value) {
            let name = self
                .variable_rows
                .iter()
                .find(|row| row.id == variable_id)
                .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                .unwrap_or_else(|| EntityName::new(""));
            let error = sqyre_validate::ValidateError::NumberVariableStart { name };
            self.core.report.error(scope, error.to_string());
            return;
        }
        if self.core.commit(vec![Op::update(draft)], &scope) {
            self.forget_problems(&scope);
            self.var_draft.clear();
            self.ensure_var_draft();
        }
    }
}
