//! Program ↔ YAML map / string. A program's name is the key it is stored
//! under, never written inside it; a program document on its own (an
//! import, the YAML builder) writes it under `name`, beside the program's
//! own keys.

use crate::macro_codec::NAME;
use crate::{check_yaml_nesting_depth, Result, SerializeError};
use serde_yaml::{Mapping, Value};
use sqyre_next_domain::{kind, EntityName, Program};

/// Reject absurdly large single-program YAML documents before parsing.
pub const MAX_PROGRAM_YAML_BYTES: usize = 4 * 1024 * 1024;

/// Decode a program from a YAML mapping.
pub fn decode_program_from_map(data: &Value) -> Result<Program> {
    check_yaml_nesting_depth(data)?;
    Ok(serde_yaml::from_value(data.clone())?)
}

/// Encode a program to a YAML mapping.
pub fn encode_program_to_map(program: &Program) -> Result<Mapping> {
    match serde_yaml::to_value(program)? {
        Value::Mapping(m) => Ok(m),
        got => Err(SerializeError::NotAMapping { got }),
    }
}

/// A program document: the program's name and the program. The document is
/// checked against the generated program schema before it is decoded, so a
/// broken key is reported at its path.
pub fn decode_program_document(yaml: &str) -> Result<(EntityName<kind::Program>, Program)> {
    if yaml.len() > MAX_PROGRAM_YAML_BYTES {
        return Err(SerializeError::TooLarge {
            what: "program",
            len: yaml.len(),
            max: MAX_PROGRAM_YAML_BYTES,
        });
    }
    crate::check_yaml_safety(yaml)?;
    let value: Value = serde_yaml::from_str(yaml)?;
    let report = crate::report_program_yaml_schema(&value);
    if !report.is_ok() {
        return Err(SerializeError::Schema(report));
    }
    let Value::Mapping(mut map) = value else {
        return Err(SerializeError::NotAMapping { got: value });
    };
    let Some(Value::String(name)) = map.remove(NAME) else {
        return Err(SerializeError::NoProgramName);
    };
    Ok((
        EntityName::new(name),
        decode_program_from_map(&Value::Mapping(map))?,
    ))
}

/// `program` as a document named `name`, the name first.
pub fn encode_program_document(
    name: &EntityName<kind::Program>,
    program: &Program,
) -> Result<String> {
    let mut doc = Mapping::new();
    doc.insert(NAME.into(), name.as_str().into());
    doc.extend(encode_program_to_map(program)?);
    Ok(serde_yaml::to_string(&doc)?)
}

pub fn decode_program_from_yaml(yaml: &str) -> Result<Program> {
    if yaml.len() > MAX_PROGRAM_YAML_BYTES {
        return Err(SerializeError::TooLarge {
            what: "program",
            len: yaml.len(),
            max: MAX_PROGRAM_YAML_BYTES,
        });
    }
    crate::check_yaml_safety(yaml)?;
    let value: Value = serde_yaml::from_str(yaml)?;
    decode_program_from_map(&value)
}

pub fn encode_program_to_yaml(program: &Program) -> Result<String> {
    Ok(serde_yaml::to_string(&encode_program_to_map(program)?)?)
}

#[cfg(test)]
mod tests;
