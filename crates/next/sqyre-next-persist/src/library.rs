//! The library: the macros and programs `db.yaml` holds, with the entries
//! that did not load kept beside them.

use crate::broken::BrokenEntry;
use crate::db::{self, DbError, EncodeError};
use crate::error::{at, Result};
use crate::DataDir;
use sqyre_next_domain::{kind, Entities, EntityName, Macro, NameKey, Program};

/// The macros and programs, each kind's names unique by [`NameKey`]: two
/// spellings of one name are one name, and only one entity holds it, loaded
/// or not.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub(crate) macros: Entities<kind::Macro, Macro>,
    pub(crate) broken_macros: Vec<BrokenEntry<kind::Macro>>,
    pub(crate) programs: Entities<kind::Program, Program>,
    pub(crate) broken_programs: Vec<BrokenEntry<kind::Program>>,
}

impl Library {
    /// Read `db.yaml` in `data`; a folder with none is an empty library.
    pub fn load(data: &DataDir) -> Result<Self> {
        let file = data.db_file();
        match std::fs::read_to_string(&file) {
            Ok(text) => Ok(Self::from_yaml(&text)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(at(file)(e)),
        }
    }

    /// Read `db.yaml` text. An entry that does not load is kept as a
    /// [`BrokenEntry`]; the file as a whole fails only when it is not a
    /// `db.yaml` at all.
    pub fn from_yaml(text: &str) -> std::result::Result<Self, DbError> {
        db::from_yaml(text)
    }

    /// The library as `db.yaml` text.
    pub fn to_yaml(&self) -> std::result::Result<String, EncodeError> {
        db::to_yaml(self)
    }

    /// The macros that loaded, in name order.
    pub fn macros(&self) -> &Entities<kind::Macro, Macro> {
        &self.macros
    }

    /// The macro whose name has `key`.
    pub fn macro_(&self, key: &NameKey) -> Option<&Macro> {
        self.macros.get(key)
    }

    /// The macro entries that did not load, in the order written.
    pub fn broken_macros(&self) -> &[BrokenEntry<kind::Macro>] {
        &self.broken_macros
    }

    /// The name, as spelled, of the macro holding `key`, loaded or not.
    pub fn macro_holding(&self, key: &NameKey) -> Option<&EntityName<kind::Macro>> {
        db::holder(&self.macros, &self.broken_macros, key)
    }

    /// The programs that loaded, in name order.
    pub fn programs(&self) -> &Entities<kind::Program, Program> {
        &self.programs
    }

    /// The program whose name has `key`.
    pub fn program(&self, key: &NameKey) -> Option<&Program> {
        self.programs.get(key)
    }

    /// The program entries that did not load, in the order written.
    pub fn broken_programs(&self) -> &[BrokenEntry<kind::Program>] {
        &self.broken_programs
    }

    /// The name, as spelled, of the program holding `key`, loaded or not.
    pub fn program_holding(&self, key: &NameKey) -> Option<&EntityName<kind::Program>> {
        db::holder(&self.programs, &self.broken_programs, key)
    }
}

#[cfg(test)]
mod tests;
