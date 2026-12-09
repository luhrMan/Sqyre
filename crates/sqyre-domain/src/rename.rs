//! Reference rewrites shared by [`crate::entity_refs`] and Run Macro renames.

use crate::{ActionKind, CoordinateRef, Macro};

impl Macro {
    /// Point Run Macro actions at `new_name` when they ran `old_name`.
    /// Returns true when any action was modified.
    pub fn rename_macro_reference(&mut self, old_name: &str, new_name: &str) -> bool {
        let old_name = old_name.trim();
        let new_name = new_name.trim();
        if old_name == new_name || old_name.is_empty() || new_name.is_empty() {
            return false;
        }
        let mut changed = false;
        self.root.walk_mut(&mut |a| {
            if let ActionKind::RunMacro { macro_name } = &mut a.kind {
                if macro_name == old_name {
                    *macro_name = new_name.to_string();
                    changed = true;
                }
            }
        });
        changed
    }
}

/// Rewrite a `program~entity` (or bare entity) ref when that entity is renamed.
pub fn rename_coordinate_entity(
    ref_: &CoordinateRef,
    program: &str,
    old_name: &str,
    new_name: &str,
) -> CoordinateRef {
    if ref_.is_empty() {
        return ref_.clone();
    }
    if let Some(prog) = ref_.program() {
        if prog != program || ref_.name() != old_name {
            return ref_.clone();
        }
        return ref_.with_entity_name(prog, new_name);
    }
    if ref_.name() != old_name {
        return ref_.clone();
    }
    ref_.with_entity_name("", new_name)
}

/// Rewrite a `program~entity` ref when its program is renamed.
pub fn rename_coordinate_program(
    ref_: &CoordinateRef,
    old_program: &str,
    new_program: &str,
) -> CoordinateRef {
    if ref_.is_empty() || ref_.program() != Some(old_program) {
        return ref_.clone();
    }
    ref_.with_entity_name(new_program, ref_.name())
}
