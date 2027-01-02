//! Macros, actions and programs to and from YAML, by typed serde on the
//! domain types: `db.yaml` entries, macro documents and the clipboard.

#![forbid(unsafe_code)]

mod document_lines;
mod macro_codec;
mod macro_yaml;
mod path_codec;
mod program_codec;
mod wire_check;
mod yaml_guard;

pub use document_lines::{macro_name_line, read_macro_document, RefusedDocument};
pub use macro_codec::{
    decode_actions, decode_macro_from_map, encode_actions, encode_macro_document,
    encode_macro_to_map,
};
pub use macro_yaml::{prepare_macro_yaml, MacroYamlError};
pub use path_codec::{decode_path_steps, encode_path_steps};
pub use program_codec::{decode_program_from_map, encode_program_to_map};
pub use wire_check::{
    report_macro_entry_schema, report_program_entry_schema, WireFault, WireProblem,
    YamlValidateReport,
};
pub use yaml_guard::check_yaml_safety;

use serde_yaml::{Mapping, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SerializeError {
    /// A fixed message; text that varies is a variant of its own.
    #[error("{0}")]
    Message(&'static str),
    #[error("yaml nesting too deep (max {MAX_YAML_NESTING_DEPTH})")]
    TooDeep,
    /// An alias (`*x`), on `line`, counted from 0.
    #[error("yaml aliases are not allowed in imported documents")]
    Alias { line: usize },
    /// Text over the size limit, refused before parsing.
    #[error(
        "macro yaml too large ({len} bytes; max {})",
        macro_codec::MAX_YAML_BYTES
    )]
    TooLarge { len: usize },
    #[error("root must be a loop")]
    RootNotALoop,
    #[error("a macro document names its macro under \"name\"")]
    NoName,
    #[error("expected mapping, got {got:?}")]
    NotAMapping { got: Value },
    #[error("yaml parse error: {0}")]
    Parse(#[from] libyaml_safer::Error),
    #[error(transparent)]
    Yaml(#[from] serde_yaml::Error),
}

pub type Result<T> = std::result::Result<T, SerializeError>;

/// `value` as the mapping it must be.
fn mapping(value: Value) -> Result<Mapping> {
    match value {
        Value::Mapping(m) => Ok(m),
        got => Err(SerializeError::NotAMapping { got }),
    }
}

/// Max nesting depth for YAML mappings/sequences (DoS guard). Shared by
/// action/macro decode paths here and by `sqyre-persist`'s `db.yaml` loader.
pub const MAX_YAML_NESTING_DEPTH: usize = 64;

/// Walk `value` and error if mapping/sequence nesting exceeds
/// [`MAX_YAML_NESTING_DEPTH`].
pub fn check_yaml_nesting_depth(value: &Value) -> Result<()> {
    fn walk(v: &Value, depth: usize) -> Result<()> {
        if depth > MAX_YAML_NESTING_DEPTH {
            return Err(SerializeError::TooDeep);
        }
        match v {
            Value::Mapping(m) => {
                for (_, child) in m {
                    walk(child, depth + 1)?;
                }
            }
            Value::Sequence(s) => {
                for child in s {
                    walk(child, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(value, 0)
}
