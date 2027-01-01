//! Known-variable-name collection for a macro (leaf over `Macro` + `variables`).

use crate::{
    monitor_builtin_var_names, Action, ActionKind, BindingRole, BuiltinVar, EntityName,
    KnownVariableNames, Macro, FOREACH_CELL_BUILTIN_VARS, FOREACH_ROW_BUILTIN_VARS,
    IMAGE_SEARCH_BUILTIN_VARS,
};

/// The variables of `macro_`'s own that may name an item or a place: those it declares
/// and those its actions write, but for the numbers they always write (a
/// place found). What Sqyre sets while it runs is left out, but not a name
/// of the macro's own that is spelled like one of those.
pub fn reference_variable_names(macro_: &Macro) -> KnownVariableNames {
    own_variable_names(macro_, |role| !role.is_number())
}

/// The variables `macro_` declares, and those its actions write in a role
/// that `written` takes.
fn own_variable_names(macro_: &Macro, written: impl Fn(BindingRole) -> bool) -> KnownVariableNames {
    let mut own = KnownVariableNames::default();
    for (name, _) in macro_.variable_decls.iter() {
        own.insert(name.clone());
    }
    macro_.root.walk(&mut |action: &Action| {
        for b in action.variable_bindings() {
            if written(b.role) {
                own.insert(b.name);
            }
        }
    });
    own
}

/// Collect defined variable names: those declared and written, and relevant builtins.
///
/// Includes `monitor1Width` / `monitor1Height` (one display). Prefer
/// [`collect_known_variable_names_with_monitors`] when the live display count is known.
pub fn collect_known_variable_names(macro_: &Macro) -> KnownVariableNames {
    collect_known_variable_names_with_monitors(macro_, 1)
}

/// Like [`collect_known_variable_names`], plus monitor builtins for `num_monitors`.
///
/// Names keep their declared/canonical casing for display (autocomplete, chips).
/// Lookup remains case-insensitive and O(1) via [`is_known_variable`].
pub fn collect_known_variable_names_with_monitors(
    macro_: &Macro,
    num_monitors: usize,
) -> KnownVariableNames {
    let mut known = own_variable_names(macro_, |_| true);
    let mut has_image_search = false;
    let mut has_for_each_row = false;
    let mut has_for_each_cell = false;

    macro_.root.walk(&mut |action: &Action| match &action.kind {
        ActionKind::ImageSearch(_) => has_image_search = true,
        ActionKind::ForEachRow(_) => has_for_each_row = true,
        ActionKind::ForEachCell(_) => has_for_each_cell = true,
        _ => {}
    });

    let mut add = |builtins: &[BuiltinVar]| {
        for (name, _) in builtins {
            known.insert(EntityName::new(*name));
        }
    };
    if has_image_search {
        add(&IMAGE_SEARCH_BUILTIN_VARS);
    }
    if has_for_each_row {
        add(&FOREACH_ROW_BUILTIN_VARS);
    }
    if has_for_each_cell {
        add(&FOREACH_CELL_BUILTIN_VARS);
    }

    for name in monitor_builtin_var_names(num_monitors) {
        known.insert(name);
    }

    known
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ForEachRow;
    use crate::SetVariable;
    use crate::{is_known_variable, root_loop, EntityName, NameKey, ScalarValue, VariableDecl};

    #[test]
    fn collect_includes_decls_bindings_and_builtins() {
        let mut m = Macro::new(0, vec![]);
        m.variable_decls
            .insert(EntityName::new("Seed"), VariableDecl::default());
        m.root = root_loop(vec![
            Action::new(ActionKind::SetVariable(SetVariable {
                assignments: vec![crate::VariableAssignment::new("Count", ScalarValue::Null)],
            })),
            Action::new(ActionKind::ForEachRow(ForEachRow {
                name: "rows".into(),
                sources: vec![],
                start_row: ScalarValue::Null,
                end_row: ScalarValue::Null,
                subactions: vec![],
            })),
        ]);
        let known = collect_known_variable_names(&m);
        assert!(is_known_variable(&known, &NameKey::of("seed")));
        assert!(is_known_variable(&known, &NameKey::of("COUNT")));
        assert!(is_known_variable(&known, &NameKey::of("Row")));
        assert!(is_known_variable(&known, &NameKey::of("RowCount")));
        assert!(is_known_variable(&known, &NameKey::of("monitor1Width")));
        assert!(is_known_variable(&known, &NameKey::of("monitor1Height")));
        assert!(known.iter().any(|n| n.as_str() == "Seed"));
        assert!(known.iter().any(|n| n.as_str() == "Count"));
    }

    #[test]
    fn a_macros_own_names_leave_the_builtins_out() {
        let search = Action::new(ActionKind::blank(crate::ActionType::ImageSearch));
        let mut m = Macro::new(0, vec![]);
        assert!(
            reference_variable_names(&m).is_empty(),
            "nothing of its own"
        );
        m.root = root_loop(vec![search]);
        let names = |m: &Macro| {
            let own = reference_variable_names(m);
            let mut names: Vec<_> = own.iter().map(|n| n.as_str().to_owned()).collect();
            names.sort();
            names
        };
        assert!(names(&m).is_empty(), "a find's place names no item");
        for known in ["Cols", "foundX"] {
            assert!(collect_known_variable_names(&m).contains(&NameKey::of(known)));
        }
        for own in ["Seed", "cols"] {
            m.variable_decls
                .insert(EntityName::new(own), VariableDecl::default());
        }
        assert_eq!(names(&m), ["Seed", "cols"]);
    }

    #[test]
    fn monitors_extend_known_names() {
        let known = collect_known_variable_names_with_monitors(&Macro::new(0, vec![]), 2);
        assert!(is_known_variable(&known, &NameKey::of("monitor2Width")));
    }
}
