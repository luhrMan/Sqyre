//! The library: the macros and programs `db.yaml` holds, with the entries
//! that did not load kept beside them.

use crate::broken::BrokenEntry;
use crate::db::{self, DbError, EncodeError};
use crate::error::{at, Result};
use crate::files;
use crate::DataDir;
use sqyre_next_domain::{
    kind, Entities, EntityId, EntityKind, EntityName, Macro, NameKey, Program,
};
use std::collections::BTreeMap;

/// The macros and programs, each kind's names unique by [`NameKey`]: two
/// spellings of one name are one name, and only one entity holds it, loaded
/// or not.
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub(crate) macros: Entities<kind::Macro, Macro>,
    pub(crate) broken_macros: Vec<BrokenEntry<kind::Macro>>,
    pub(crate) programs: Entities<kind::Program, Program>,
    pub(crate) broken_programs: Vec<BrokenEntry<kind::Program>>,
    /// Each item's icon variants, as its folder holds them.
    pub(crate) variants: BTreeMap<EntityId<kind::Item>, Entities<kind::Variant, ()>>,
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

    /// The icon variants of item `item`, in name order; `None` when the
    /// library holds no such item.
    pub fn variants(&self, item: EntityId<kind::Item>) -> Option<&Entities<kind::Variant, ()>> {
        self.variants.get(&item)
    }

    /// Reads each item's icon files into its variant list: `{item}~{variant}.png`
    /// in `images/icons/{program}/`. A file whose variant name is one already
    /// read (differing only in case) is left on disk, ignored.
    pub(crate) fn scan_variants(&mut self, data: &DataDir) -> Result<()> {
        self.variants.clear();
        for (program_name, program) in self.programs.iter() {
            let Some(folder) = files::entity_folder(
                EntityKind::Of(sqyre_next_domain::ProgramEntityKind::Item),
                program_name,
            ) else {
                continue;
            };
            let folder = data.path().join(folder);
            let entries = match std::fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(at(&folder)(e)),
            };
            let mut files: Vec<String> = entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().is_file())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            files.sort();
            for file in files {
                let Some(stem) = file.strip_suffix(".png") else {
                    continue;
                };
                let Some((item, variant)) = stem.split_once('~') else {
                    continue;
                };
                if !files::is_safe_fs_entity_name(item) || !files::is_safe_fs_entity_name(variant) {
                    continue;
                }
                let Some(item_id) = program.items.id(&NameKey::of(item)) else {
                    continue;
                };
                let variants = self.variants.entry(item_id).or_default();
                if variants.contains(&NameKey::of(variant)) {
                    continue;
                }
                variants.add(EntityName::new(variant), ());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
