//! What a picker's `+` may make for the form on show, and the program it
//! goes in (`lists.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, Action, EntityKind, EntityName, FieldRef, NameKey, Visit as _};
use sqyre_persist::Library;
use sqyre_ui::Making;

use crate::catalog::shown_programs;
use crate::gate::Gate;
use crate::view::CHANGE_BLOCKED;

/// The program that `action` names in a field of its own, which its other
/// references are then into.
fn program_field(action: &Action) -> Option<String> {
    let mut named = None;
    action.kind.visit(&mut |_, field| {
        if let FieldRef::Ref(name, EntityKind::Program) = field {
            named = Some(name.trim().to_string()).filter(|name| !name.is_empty());
        }
    });
    named
}

/// The program `name` as it is spelled.
fn program_named(library: &Library, name: &str) -> Option<String> {
    let key = NameKey::of(name);
    let mut programs = library.programs().iter();
    let found = programs.find(|(name, _)| *name.key() == key);
    found.map(|(name, _)| name.as_str().to_string())
}

/// What the pickers of the form on show may make: the form of `action`, or
/// else one of something in the program `of_form`, where one is known.
pub(crate) fn making(
    library: &Library,
    gate: &Gate,
    action: Option<&Action>,
    of_form: Option<&EntityName<kind::Program>>,
) -> Making {
    Making {
        blocked: (!gate.may_change()).then_some(CHANGE_BLOCKED),
        program: makes_in(library, action, of_form),
    }
}

/// The program that what is made goes in, or why none can be told.
fn makes_in(
    library: &Library,
    action: Option<&Action>,
    of_form: Option<&EntityName<kind::Program>>,
) -> Result<String, String> {
    if let Some(named) = action.and_then(program_field) {
        let gone = || format!("There is no program {named}");
        return program_named(library, &named).ok_or_else(gone);
    }
    let only = || {
        let mut programs = shown_programs(library);
        let (_, name, _) = programs.next()?;
        programs.next().is_none().then_some(name)
    };
    let found = of_form.or_else(only).map(EntityName::as_str);
    found.map(str::to_string).ok_or_else(|| {
        "Type the program first, as in Program~Name: which one this goes in cannot be told"
            .to_string()
    })
}
