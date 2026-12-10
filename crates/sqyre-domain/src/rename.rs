//! Coordinate-ref rewrites [`crate::entity_refs`] uses.

use crate::CoordinateRef;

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
