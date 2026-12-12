//! `db.yaml` as written: two mappings, `macros` and `programs`, each from
//! an entity's name to its fields. Every entry is read on its own, so one
//! that does not load is kept as written ([`BrokenEntry`]) and the rest
//! load. Each name is written once, as its entry's key.

use crate::broken::{BrokenEntry, EntryError};
use crate::Library;
use serde_yaml::{Mapping, Value};
use sqyre_next_domain::{kind, Entities, EntityName, Kind, Macro, NameKey, Program};
use sqyre_next_serialize::{
    check_yaml_safety, decode_macro_from_map, decode_program_from_map, encode_macro_to_map,
    encode_program_to_map, report_macro_yaml_schema, report_program_yaml_schema, SerializeError,
    YamlValidateReport,
};
use thiserror::Error;

/// `db.yaml` bodies over this are refused before they are parsed.
pub const MAX_DB_YAML_BYTES: usize = 32 * 1024 * 1024;

const MACROS: &str = "macros";
const PROGRAMS: &str = "programs";
/// A macro's name inside its document; in `db.yaml` the key holds it.
const NAME: &str = "name";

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
trait Section: Sized {
    type K: Kind;
    const KEY: &'static str;
    /// The entity's document: the entry's value, with what its key holds.
    fn document(key: &Value, value: &Value) -> Result<Value, EntryError>;
    fn report(document: &Value) -> YamlValidateReport;
    fn decode(document: &Value) -> Result<Self, SerializeError>;
    fn encode(&self) -> Result<Mapping, SerializeError>;
    fn encode_error(name: EntityName<Self::K>, source: SerializeError) -> EncodeError;
}

impl Section for Macro {
    type K = kind::Macro;
    const KEY: &'static str = MACROS;

    /// The entry with its key as its `name`, first, as a macro document
    /// holds it.
    fn document(key: &Value, value: &Value) -> Result<Value, EntryError> {
        let Value::Mapping(map) = value else {
            return Ok(value.clone());
        };
        if map.contains_key(NAME) {
            return Err(EntryError::NameWrittenInside);
        }
        let mut named = Mapping::new();
        named.insert(NAME.into(), key.clone());
        named.extend(map.clone());
        Ok(Value::Mapping(named))
    }

    fn report(document: &Value) -> YamlValidateReport {
        report_macro_yaml_schema(document)
    }

    fn decode(document: &Value) -> Result<Self, SerializeError> {
        decode_macro_from_map(document)
    }

    fn encode(&self) -> Result<Mapping, SerializeError> {
        let mut map = encode_macro_to_map(self)?;
        map.remove(NAME);
        Ok(map)
    }

    fn encode_error(name: EntityName<kind::Macro>, source: SerializeError) -> EncodeError {
        EncodeError::Macro { name, source }
    }
}

impl Section for Program {
    type K = kind::Program;
    const KEY: &'static str = PROGRAMS;

    /// A program's name is its key, never written inside it.
    fn document(_: &Value, value: &Value) -> Result<Value, EntryError> {
        Ok(value.clone())
    }

    fn report(document: &Value) -> YamlValidateReport {
        report_program_yaml_schema(document)
    }

    fn decode(document: &Value) -> Result<Self, SerializeError> {
        decode_program_from_map(document)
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
/// document passes the format check and decodes and its name's key is not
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
            None => read_entry::<T>(key, value),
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

fn read_entry<T: Section>(key: &Value, value: &Value) -> Result<T, EntryError> {
    let document = T::document(key, value)?;
    let report = T::report(&document);
    if !report.is_ok() {
        return Err(EntryError::Schema(report));
    }
    T::decode(&document).map_err(EntryError::Decode)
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
    })
}

fn write_section<T: Section>(
    loaded: &Entities<T::K, T>,
    broken: &[BrokenEntry<T::K>],
) -> Result<Mapping, EncodeError> {
    let mut out = Mapping::new();
    for (name, entity) in loaded.iter() {
        let map = entity
            .encode()
            .map_err(|source| T::encode_error(name.clone(), source))?;
        out.insert(name.as_str().into(), Value::Mapping(map));
    }
    for entry in broken {
        let (key, yaml) = entry.written();
        out.insert(key.clone(), yaml.clone());
    }
    Ok(out)
}

/// The library as `db.yaml` text: macros then programs, each in name order,
/// with the entries that did not load after them as written.
pub(crate) fn to_yaml(library: &Library) -> Result<String, EncodeError> {
    let mut root = Mapping::new();
    root.insert(
        MACROS.into(),
        Value::Mapping(write_section(&library.macros, &library.broken_macros)?),
    );
    root.insert(
        PROGRAMS.into(),
        Value::Mapping(write_section(&library.programs, &library.broken_programs)?),
    );
    Ok(serde_yaml::to_string(&Value::Mapping(root))?)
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
