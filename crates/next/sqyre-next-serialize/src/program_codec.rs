//! Program ↔ YAML map / string. A program's name is the key it is stored
//! under, never written inside it.

use crate::{check_yaml_nesting_depth, Result, SerializeError};
use serde_yaml::{Mapping, Value};
use sqyre_next_domain::Program;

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
        other => Err(SerializeError::msg(format!(
            "expected mapping, got {other:?}"
        ))),
    }
}

pub fn decode_program_from_yaml(yaml: &str) -> Result<Program> {
    if yaml.len() > MAX_PROGRAM_YAML_BYTES {
        return Err(SerializeError::msg(format!(
            "program yaml too large ({} bytes; max {MAX_PROGRAM_YAML_BYTES})",
            yaml.len()
        )));
    }
    crate::check_yaml_safety(yaml)?;
    let value: Value = serde_yaml::from_str(yaml)?;
    decode_program_from_map(&value)
}

pub fn encode_program_to_yaml(program: &Program) -> Result<String> {
    Ok(serde_yaml::to_string(&encode_program_to_map(program)?)?)
}
