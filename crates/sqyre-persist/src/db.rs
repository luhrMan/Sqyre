//! `db.yaml` as written: two mappings, `macros` and `programs`, each from
//! an entity's name to its fields. Every entry is read on its own, so one
//! that does not load is kept as written ([`BrokenEntry`]) and the rest
//! load. Each name is written once, as its entry's key.

use crate::broken::{BrokenEntry, EntryError};
use crate::Library;
use serde::ser::Error as _;
use serde_yaml::{Mapping, Value};
use sqyre_domain::{kind, Entities, EntityId, EntityName, Kind, Macro, NameKey, Program};
use sqyre_serialize::{
    check_yaml_safety, decode_macro_from_map, decode_program_from_map, encode_macro_to_map,
    encode_program_to_map, report_macro_entry_schema, report_program_entry_schema, SerializeError,
    YamlValidateReport,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

/// `db.yaml` bodies over this are refused before they are parsed.
pub const MAX_DB_YAML_BYTES: usize = 32 * 1024 * 1024;

const MACROS: &str = "macros";
const PROGRAMS: &str = "programs";

/// Why `db.yaml` as a whole does not load. The library is then read-only,
/// so the file is never saved over.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("db.yaml is too large ({len} bytes; the most is {MAX_DB_YAML_BYTES})")]
    TooLarge { len: usize },
    #[error("db.yaml is not safe to read: {0}")]
    Unsafe(#[source] SerializeError),
    #[error("db.yaml is not YAML: {0}")]
    Parse(#[source] serde_yaml::Error),
    #[error("db.yaml must be a mapping of macros and programs")]
    RootNotAMapping,
    #[error("db.yaml's “{section}” must be a mapping from each name")]
    SectionNotAMapping { section: &'static str },
    /// A key `db.yaml` does not define; it could not be kept through a save.
    #[error("db.yaml holds “{key}”, which is not macros or programs")]
    UnknownSection { key: String },
}

/// Why the library could not be written as `db.yaml`.
#[derive(Debug, Error)]
pub enum EncodeError {
    #[error("macro “{name}”: {source}")]
    Macro {
        name: EntityName<kind::Macro>,
        #[source]
        source: SerializeError,
    },
    #[error("program “{name}”: {source}")]
    Program {
        name: EntityName<kind::Program>,
        #[source]
        source: SerializeError,
    },
    #[error(transparent)]
    Yaml(#[from] serde_yaml::Error),
}

/// One kind's section of `db.yaml`.
pub(crate) trait Section: Sized + Clone {
    type K: Kind;
    const KEY: &'static str;
    /// The entry's format problems; its name is its key, never written
    /// inside it.
    fn report(entry: &Value) -> YamlValidateReport;
    fn decode(entry: &Value) -> Result<Self, SerializeError>;
    fn encode(&self) -> Result<Mapping, SerializeError>;
    fn encode_error(name: EntityName<Self::K>, source: SerializeError) -> EncodeError;
}

impl Section for Macro {
    type K = kind::Macro;
    const KEY: &'static str = MACROS;

    fn report(entry: &Value) -> YamlValidateReport {
        report_macro_entry_schema(entry)
    }

    fn decode(entry: &Value) -> Result<Self, SerializeError> {
        decode_macro_from_map(entry)
    }

    fn encode(&self) -> Result<Mapping, SerializeError> {
        encode_macro_to_map(self)
    }

    fn encode_error(name: EntityName<kind::Macro>, source: SerializeError) -> EncodeError {
        EncodeError::Macro { name, source }
    }
}

impl Section for Program {
    type K = kind::Program;
    const KEY: &'static str = PROGRAMS;

    fn report(entry: &Value) -> YamlValidateReport {
        report_program_entry_schema(entry)
    }

    fn decode(entry: &Value) -> Result<Self, SerializeError> {
        decode_program_from_map(entry)
    }

    fn encode(&self) -> Result<Mapping, SerializeError> {
        encode_program_to_map(self)
    }

    fn encode_error(name: EntityName<kind::Program>, source: SerializeError) -> EncodeError {
        EncodeError::Program { name, source }
    }
}

/// A section's entries that loaded, and the ones that did not.
struct Read<T: Section> {
    loaded: Entities<T::K, T>,
    broken: Vec<BrokenEntry<T::K>>,
}

/// Read every entry of `T`'s section of `root`. An entry loads when its
/// entry passes the format check and decodes and its name's key is not
/// one an earlier entry holds; otherwise it is kept as written.
fn read_section<T: Section>(root: &Mapping) -> Result<Read<T>, DbError> {
    let section = match root.get(T::KEY) {
        None => {
            return Ok(Read {
                loaded: Entities::new(),
                broken: Vec::new(),
            })
        }
        Some(Value::Mapping(m)) => m,
        Some(_) => return Err(DbError::SectionNotAMapping { section: T::KEY }),
    };
    let mut loaded = Entities::new();
    let mut broken: Vec<BrokenEntry<T::K>> = Vec::new();
    for (key, value) in section {
        let name = EntityName::<T::K>::new(BrokenEntry::<T::K>::name_of(key));
        let entry = match holder(&loaded, &broken, name.key()) {
            Some(earlier) => Err(EntryError::NameTaken {
                earlier: earlier.as_str().to_string(),
            }),
            None => read_entry::<T>(value),
        };
        match entry {
            Ok(entity) => {
                loaded.insert(name, entity);
            }
            Err(error) => broken.push(BrokenEntry::new(key.clone(), value.clone(), error)),
        }
    }
    Ok(Read { loaded, broken })
}

fn read_entry<T: Section>(entry: &Value) -> Result<T, EntryError> {
    let report = T::report(entry);
    if !report.is_ok() {
        return Err(EntryError::Schema(report));
    }
    T::decode(entry).map_err(EntryError::Decode)
}

/// Read `db.yaml` text.
pub(crate) fn from_yaml(text: &str) -> Result<Library, DbError> {
    if text.len() > MAX_DB_YAML_BYTES {
        return Err(DbError::TooLarge { len: text.len() });
    }
    check_yaml_safety(text).map_err(DbError::Unsafe)?;
    let root: Value = serde_yaml::from_str(text).map_err(DbError::Parse)?;
    let root = match root {
        Value::Mapping(m) => m,
        // An empty file is an empty library.
        Value::Null => Mapping::new(),
        _ => return Err(DbError::RootNotAMapping),
    };
    if let Some(key) = root
        .keys()
        .find(|k| !matches!(k.as_str(), Some(MACROS | PROGRAMS)))
    {
        return Err(DbError::UnknownSection {
            key: BrokenEntry::<kind::Macro>::name_of(key),
        });
    }
    let macros = read_section::<Macro>(&root)?;
    let programs = read_section::<Program>(&root)?;
    Ok(Library {
        macros: macros.loaded,
        broken_macros: macros.broken,
        programs: programs.loaded,
        broken_programs: programs.broken,
        variants: BTreeMap::new(),
        runnable: BTreeMap::new(),
    })
}

/// The entries of a library as last written, so that a save encodes only
/// those changed since.
#[derive(Debug, Default)]
pub(crate) struct Written {
    macros: WrittenSection<Macro>,
    programs: WrittenSection<Program>,
}

/// Each entity's value, name and text as last written.
type WrittenSection<T> = BTreeMap<EntityId<<T as Section>::K>, (Arc<T>, String, String)>;

/// One entry of section `section` as `db.yaml` holds it, a line break after
/// it.
fn entry_text(section: &str, key: Value, entry: Value) -> Result<String, EncodeError> {
    let entries: Mapping = [(key, entry)].into_iter().collect();
    let root: Mapping = [(section.into(), Value::Mapping(entries))]
        .into_iter()
        .collect();
    let text = serde_yaml::to_string(&root)?;
    let entry = text.split_once('\n').map(|(_, entry)| entry.to_string());
    Ok(entry.ok_or_else(|| serde_yaml::Error::custom("an entry took no line of its own"))?)
}

/// Appends `T`'s section to `out`, taking the text of what has not changed
/// from `written`.
fn write_section<T: Section>(
    out: &mut String,
    loaded: &Entities<T::K, T>,
    broken: &[BrokenEntry<T::K>],
    written: &mut WrittenSection<T>,
) -> Result<(), EncodeError> {
    out.push_str(T::KEY);
    if loaded.is_empty() && broken.is_empty() {
        out.push_str(": {}\n");
        return Ok(());
    }
    out.push_str(":\n");
    written.retain(|id, _| loaded.shared(*id).is_some());
    for (id, name, _) in loaded.entries() {
        let Some(value) = loaded.shared(id) else {
            continue;
        };
        let same = written
            .get(&id)
            .filter(|(held, spelled, _)| Arc::ptr_eq(held, value) && spelled == name.as_str());
        if let Some((_, _, text)) = same {
            out.push_str(text);
            continue;
        }
        let map = value
            .encode()
            .map_err(|source| T::encode_error(name.clone(), source))?;
        let text = entry_text(T::KEY, name.as_str().into(), Value::Mapping(map))?;
        out.push_str(&text);
        written.insert(id, (Arc::clone(value), name.as_str().to_string(), text));
    }
    for entry in broken {
        let (key, yaml) = entry.written();
        out.push_str(&entry_text(T::KEY, key.clone(), yaml.clone())?);
    }
    Ok(())
}

/// The library as `db.yaml` text: macros then programs, each in name order,
/// with the entries that did not load after them as written. Entries are
/// encoded only where `written` does not hold them.
pub(crate) fn to_yaml(library: &Library, written: &mut Written) -> Result<String, EncodeError> {
    let mut out = String::new();
    write_section(
        &mut out,
        &library.macros,
        &library.broken_macros,
        &mut written.macros,
    )?;
    write_section(
        &mut out,
        &library.programs,
        &library.broken_programs,
        &mut written.programs,
    )?;
    Ok(out)
}

/// Whether `key` is held in `loaded` or by an entry that did not load.
pub(crate) fn holder<'a, K: Kind, T>(
    loaded: &'a Entities<K, T>,
    broken: &'a [BrokenEntry<K>],
    key: &NameKey,
) -> Option<&'a EntityName<K>> {
    loaded.name(key).or_else(|| {
        broken
            .iter()
            .map(BrokenEntry::name)
            .find(|n| n.key() == key)
    })
}
