//! Program ↔ YAML. A program's name is the key it is stored under, never
//! written inside it.

use crate::{check_yaml_nesting_depth, mapping, Result};
use serde_yaml::{Mapping, Value};
use sqyre_domain::Program;

/// Decode a program from a YAML mapping.
pub fn decode_program_from_map(data: &Value) -> Result<Program> {
    check_yaml_nesting_depth(data)?;
    Ok(serde_yaml::from_value(data.clone())?)
}

/// Encode a program to a YAML mapping.
pub fn encode_program_to_map(program: &Program) -> Result<Mapping> {
    mapping(serde_yaml::to_value(program)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SerializeError, MAX_YAML_NESTING_DEPTH};

    #[test]
    fn a_program_nested_too_deep_is_not_decoded() {
        let mut deep = Value::Null;
        for _ in 0..MAX_YAML_NESTING_DEPTH + 1 {
            deep = Value::Sequence(vec![deep]);
        }
        let error = decode_program_from_map(&deep).unwrap_err();
        assert!(matches!(error, SerializeError::TooDeep), "{error:?}");
    }
}
