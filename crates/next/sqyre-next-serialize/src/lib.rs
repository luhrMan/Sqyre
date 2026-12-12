//! Encode/decode macros and actions via typed serde on domain types.
//!
//! Public map/YAML helpers wrap `serde_yaml::{to_value,from_value}` so
//! clipboard, undo, and persist keep the same API.

#![forbid(unsafe_code)]

mod action;
mod macro_codec;
mod macro_yaml;
mod program_codec;
mod wire_check;
mod yaml_guard;

pub use action::{action_from_map, action_to_map, action_to_map_with_uid};
pub use macro_codec::{
    decode_macro_from_map, decode_macro_from_yaml, encode_macro_to_map, encode_macro_to_yaml,
    MAX_MACRO_YAML_BYTES,
};
pub use macro_yaml::{
    prepare_import_macro_yaml, prepare_macro_yaml, report_macro_yaml, report_macro_yaml_schema,
    report_program_yaml_schema, strip_yaml_fences, MacroYamlError, YamlProblem, YamlSchemaError,
    YamlValidateLayer, YamlValidateReport,
};
pub use program_codec::{
    decode_program_from_map, decode_program_from_yaml, encode_program_to_map,
    encode_program_to_yaml, MAX_PROGRAM_YAML_BYTES,
};
pub use wire_check::WireFault;
pub use yaml_guard::check_yaml_safety;

use serde_yaml::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SerializeError {
    /// A fixed message; text that varies is a variant of its own.
    #[error("{0}")]
    Message(&'static str),
    #[error("yaml nesting too deep (max {MAX_YAML_NESTING_DEPTH})")]
    TooDeep,
    /// A document over its kind's size limit, refused before parsing.
    #[error("{what} yaml too large ({len} bytes; max {max})")]
    TooLarge {
        what: &'static str,
        len: usize,
        max: usize,
    },
    #[error("macro \"{name}\": root must be a loop")]
    RootNotALoop {
        name: sqyre_next_domain::EntityName<sqyre_next_domain::kind::Macro>,
    },
    #[error("expected mapping, got {got:?}")]
    NotAMapping { got: Value },
    #[error("yaml parse error: {0}")]
    Parse(#[from] libyaml_safer::Error),
    #[error(transparent)]
    Yaml(#[from] serde_yaml::Error),
}

pub type Result<T> = std::result::Result<T, SerializeError>;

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
