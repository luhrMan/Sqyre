//! The Variables view: the declared variables and the selected one's draft.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityName};
use sqyre_persist::Op;
use sqyre_ui::ProblemMark;

use crate::view::macros::{variable_path, VariableRow};
use crate::SqyreApp;

impl SqyreApp {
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
            self.core.report.forget(&scope);
            self.var_draft.clear();
            self.ensure_var_draft();
        }
    }
}
