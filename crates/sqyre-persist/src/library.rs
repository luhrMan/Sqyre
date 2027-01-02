//! The library: the macros and programs `db.yaml` holds, with the entries
//! that did not load kept beside them, and each macro as checked.

use crate::broken::BrokenEntry;
use crate::db::{self, DbError, EncodeError};
use crate::error::{at, Result};
use crate::files;
use crate::DataDir;
use sqyre_domain::{
    kind, Entities, EntityId, EntityKind, EntityName, Item, Macro, NameKey, Program, TagName,
    Track, TrackError,
};
use sqyre_validate::{is_safe_fs_entity_name, ActionFindings, RunnableMacro, ValidateError};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A macro as checked: runnable, or why it is not. The error is shared, as
/// the library is cloned for each preview and `ValidateError` is not
/// `Clone`.
pub type MacroCheck = std::result::Result<RunnableMacro, Arc<ValidateError>>;

/// All that was checked of one macro.
#[derive(Debug, Clone)]
pub(crate) struct CheckedMacro {
    runnable: MacroCheck,
    /// Shared, as the error of a [`MacroCheck`] is.
    findings: Arc<ActionFindings>,
}

impl CheckedMacro {
    fn of(macro_: &Macro) -> Self {
        let runnable = RunnableMacro::check(macro_).map_err(Arc::new);
        let findings = match &runnable {
            Ok(sound) => ActionFindings::of_runnable(sound),
            Err(_) => ActionFindings::of(macro_),
        };
        Self {
            runnable,
            findings: Arc::new(findings),
        }
    }
}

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
    /// Each loaded macro as checked, kept true by every change that saves
    /// it differently.
    pub(crate) checked: BTreeMap<EntityId<kind::Macro>, CheckedMacro>,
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
        let mut library = db::from_yaml(text)?;
        let ids: Vec<_> = library.macros.entries().map(|(id, _, _)| id).collect();
        library.recheck(ids);
        Ok(library)
    }

    /// The library as `db.yaml` text.
    pub fn to_yaml(&self) -> std::result::Result<String, EncodeError> {
        db::to_yaml(self, &mut db::Written::default())
    }

    /// The macros that loaded, in name order.
    pub fn macros(&self) -> &Entities<kind::Macro, Macro> {
        &self.macros
    }

    /// Every tag on a macro, as often as it is there.
    pub fn macro_tags(&self) -> impl Iterator<Item = &TagName> {
        self.macros.iter().flat_map(|(_, macro_)| &macro_.meta.tags)
    }

    /// Every tag on an item of a program, as often as it is there.
    pub fn item_tags(&self) -> impl Iterator<Item = &TagName> {
        let items = self.programs.iter().flat_map(|(_, p)| p.items.iter());
        items.flat_map(|(_, item)| &item.tags)
    }

    /// The macro whose name has `key`.
    pub fn macro_(&self, key: &NameKey) -> Option<&Macro> {
        self.macros.get(key)
    }

    /// The macro whose tree holds action `id`.
    pub fn action_macro(&self, id: EntityId<kind::Action>) -> Option<EntityId<kind::Macro>> {
        self.macros
            .iter()
            .find(|(_, m)| m.root.contains_id(id))
            .and_then(|(name, _)| self.macros.id(name.key()))
    }

    /// The macro declaring variable `id`.
    pub fn variable_macro(&self, id: EntityId<kind::Variable>) -> Option<EntityId<kind::Macro>> {
        self.macros
            .iter()
            .find(|(_, m)| m.variable_decls.by_id(id).is_some())
            .and_then(|(name, _)| self.macros.id(name.key()))
    }

    /// The macro entries that did not load, in the order written.
    pub fn broken_macros(&self) -> &[BrokenEntry<kind::Macro>] {
        &self.broken_macros
    }

    /// The macro entry written as `name`, when it did not load.
    pub fn broken_macro(
        &self,
        name: &EntityName<kind::Macro>,
    ) -> Option<&BrokenEntry<kind::Macro>> {
        self.broken_macros.iter().find(|b| b.is_written(name))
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

    /// The program entry written as `name`, when it did not load.
    pub fn broken_program(
        &self,
        name: &EntityName<kind::Program>,
    ) -> Option<&BrokenEntry<kind::Program>> {
        self.broken_programs.iter().find(|b| b.is_written(name))
    }

    /// The name, as spelled, of the program holding `key`, loaded or not.
    pub fn program_holding(&self, key: &NameKey) -> Option<&EntityName<kind::Program>> {
        db::holder(&self.programs, &self.broken_programs, key)
    }

    /// Macro `id` as checked; `None` when the library holds no such macro.
    pub fn runnable(&self, id: EntityId<kind::Macro>) -> Option<&MacroCheck> {
        Some(&self.checked.get(&id)?.runnable)
    }

    /// What is wrong with the actions of macro `id`; `None` when the library
    /// holds no such macro.
    pub fn action_findings(&self, id: EntityId<kind::Macro>) -> Option<&ActionFindings> {
        Some(&self.checked.get(&id)?.findings)
    }

    /// Each macro that loaded but cannot run, in name order, with why:
    /// listed beside the broken entries.
    pub fn unrunnable(&self) -> impl Iterator<Item = (&EntityName<kind::Macro>, &ValidateError)> {
        self.macros
            .entries()
            .filter_map(|(id, name, _)| match self.runnable(id) {
                Some(Err(e)) => Some((name, &**e)),
                _ => None,
            })
    }

    /// Checks each macro of `ids` again, and forgets those the library no
    /// longer holds.
    pub(crate) fn recheck(&mut self, ids: impl IntoIterator<Item = EntityId<kind::Macro>>) {
        for id in ids {
            match self.macros.by_id(id) {
                Some((_, m)) => {
                    self.checked.insert(id, CheckedMacro::of(m));
                }
                None => {
                    self.checked.remove(&id);
                }
            }
        }
    }

    /// The icon variants of item `item`, in name order; `None` when the
    /// library holds no such item.
    pub fn variants(&self, item: EntityId<kind::Item>) -> Option<&Entities<kind::Variant, ()>> {
        self.variants.get(&item)
    }

    /// The icon files of `item`'s variants under `data`, in name
    /// order: the file layout's one owner (`files.rs`) answering,
    /// so no other crate reconstructs its strings.
    pub fn variant_files(
        &self,
        data: &DataDir,
        item: EntityId<kind::Item>,
    ) -> Vec<std::path::PathBuf> {
        let Some((program_name, item_name)) =
            self.programs.iter().find_map(|(program_name, program)| {
                program
                    .items
                    .by_id(item)
                    .map(|(item_name, _)| (program_name, item_name))
            })
        else {
            return Vec::new();
        };
        let Some(variants) = self.variants(item) else {
            return Vec::new();
        };
        variants
            .iter()
            .map(|(variant_name, ())| {
                data.path().join(files::variant_file(
                    program_name,
                    item_name.as_str(),
                    variant_name.as_str(),
                ))
            })
            .collect()
    }

    /// The saved process icon of `program`, when the library holds
    /// the program and its icon is on disk: the running-program
    /// row's leading icon while the program is bound as saved.
    pub fn process_icon_file(
        &self,
        data: &DataDir,
        program: &NameKey,
    ) -> Option<std::path::PathBuf> {
        let program_name = self.programs.name(program)?;
        saved_image(
            data,
            EntityKind::Program,
            program_name,
            program_name.as_str(),
        )
    }

    /// The saved example image of search area `area` in
    /// `program`, when the library holds the area (at any
    /// resolution) and its image is on disk: the cell canvas's
    /// ground (`data-editor-forms.md`).
    pub fn search_area_file(
        &self,
        data: &DataDir,
        program: &NameKey,
        area: &NameKey,
    ) -> Option<std::path::PathBuf> {
        let program_name = self.programs.name(program)?;
        let holder = self.program(program)?;
        let area_name = holder
            .coordinates
            .values()
            .find_map(|coordinates| coordinates.search_areas.name(area))?;
        saved_image(
            data,
            EntityKind::Of(sqyre_domain::ProgramEntityKind::SearchArea),
            program_name,
            area_name.as_str(),
        )
    }

    /// Reads each item's icon files into its variant list: `{item}~{variant}.png`
    /// in `images/icons/{program}/`. A file whose variant name is one already
    /// read (differing only in case) is left on disk, ignored.
    pub(crate) fn scan_variants(&mut self, data: &DataDir) -> Result<()> {
        self.variants.clear();
        for (program_name, program) in self.programs.iter() {
            let Some(folder) = files::entity_folder(
                EntityKind::Of(sqyre_domain::ProgramEntityKind::Item),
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
            let files = entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().is_file())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            add_variants(&mut self.variants, &program.items, files);
        }
        Ok(())
    }

    /// Reads each mouse path's steps from its file. One that gives none says
    /// why in its place, and the rest of the library loads.
    pub(crate) fn read_paths(&mut self, data: &DataDir) {
        let kind = EntityKind::Of(sqyre_domain::ProgramEntityKind::MousePath);
        self.programs.change_each(|program_name, program| {
            program.mouse_paths.change_each(|name, path| {
                let Some(file) = files::entity_file(kind, program_name, name.as_str()) else {
                    return false;
                };
                path.track = read_track(&data.path().join(file));
                true
            });
            !program.mouse_paths.is_empty()
        });
    }
}

/// The most bytes a mouse path's file may hold: hours of steady movement.
const MAX_PATH_BYTES: u64 = 16 * 1024 * 1024;

/// The steps in the mouse path file at `path`.
fn read_track(path: &std::path::Path) -> Track {
    let failed = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => TrackError::Missing,
        kind => TrackError::Io(kind),
    };
    let len = std::fs::metadata(path).map_err(failed)?.len();
    if len > MAX_PATH_BYTES {
        return Err(TrackError::TooLarge {
            len,
            max: MAX_PATH_BYTES,
        });
    }
    let text = std::fs::read_to_string(path).map_err(failed)?;
    Ok(sqyre_serialize::decode_path_steps(&text)?.into())
}

/// Adds the variants that `files`, the file names in a program's icon folder,
/// give its `items`. Of two spellings of one variant, the first in sorted
/// order is it.
fn add_variants(
    variants: &mut BTreeMap<EntityId<kind::Item>, Entities<kind::Variant, ()>>,
    items: &Entities<kind::Item, Item>,
    mut files: Vec<String>,
) {
    files.sort();
    for file in files {
        let Some(stem) = file.strip_suffix(".png") else {
            continue;
        };
        let Some((item, variant)) = stem.split_once('~') else {
            continue;
        };
        if !is_safe_fs_entity_name(item) || !is_safe_fs_entity_name(variant) {
            continue;
        }
        let Some(item_id) = items.id(&NameKey::of(item)) else {
            continue;
        };
        let variants = variants.entry(item_id).or_default();
        if variants.contains(&NameKey::of(variant)) {
            continue;
        }
        variants.add(EntityName::new(variant), ());
    }
}

/// The one image file under `data` of the entity of `kind` named `name` in
/// `program`, when it is on disk.
fn saved_image(
    data: &DataDir,
    kind: EntityKind,
    program: &EntityName<kind::Program>,
    name: &str,
) -> Option<std::path::PathBuf> {
    let path = data.path().join(files::entity_file(kind, program, name)?);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests;
