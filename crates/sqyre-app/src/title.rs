//! The names in the middle of the window's top row: the selected macro, or
//! the selected program and what is selected of it. Each is renamed there
//! too (`shell.md`).

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, EntityKind};
use sqyre_persist::Library;
use sqyre_ui::Path;

use crate::confirms::PendingRename;
use crate::data::entities::DataTarget;

/// What a name of the title names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TitleOf {
    Macro(EntityId<kind::Macro>),
    Data(DataTarget),
}

impl TitleOf {
    pub(crate) fn kind(self) -> EntityKind {
        match self {
            Self::Macro(_) => EntityKind::Macro,
            Self::Data(target) => target.kind(),
        }
    }

    /// Its name as spelled, when `library` holds it.
    pub(crate) fn name(self, library: &Library) -> Option<String> {
        match self {
            Self::Macro(id) => {
                let (name, _) = library.macros().by_id(id)?;
                Some(name.as_str().to_string())
            }
            Self::Data(target) => target.name(library),
        }
    }

    /// Where its commands are run.
    pub(crate) fn path(self) -> Path {
        match self {
            Self::Macro(id) => Path::macro_(id),
            Self::Data(target) => target.path(),
        }
    }

    /// Its rename to what was `typed`, unless that is its name.
    pub(crate) fn renaming(self, library: &Library, typed: &str) -> Option<PendingRename> {
        match self {
            Self::Macro(id) => PendingRename::of_macro(library, id, typed),
            Self::Data(target) => target.renaming(library, typed),
        }
    }
}

/// A name's accessible name.
pub(crate) fn label(kind: EntityKind, name: &str) -> String {
    format!("{} {name}", kind.spec().title)
}
