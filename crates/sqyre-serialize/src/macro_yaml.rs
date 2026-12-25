//! A pasted macro document, read in full: text checks, the field tables,
//! serde decode, then the macro ([`sqyre_validate::validate_macro`]). Its
//! name is the library's to check and to make free.

use crate::macro_codec::{decode_macro_from_map, parse_guarded, split_document};
use crate::{report_macro_entry_schema, SerializeError, YamlValidateReport};
use serde_yaml::Value;
use sqyre_domain::{kind, EntityName, Macro};
use sqyre_validate::ValidateError;
use thiserror::Error;

/// Why a pasted macro document was refused.
#[derive(Debug, Error)]
pub enum MacroYamlError {
    #[error("Paste a macro YAML document first.")]
    Empty,
    #[error("Paste a single macro document (with `name:` and `root:`), not a full db.yaml.")]
    WholeDatabase,
    /// The text cannot be read as a macro document.
    #[error("{0}")]
    Decode(#[from] SerializeError),
    /// Its keys or values break the format.
    #[error("{}", .0.summary())]
    Schema(YamlValidateReport),
    /// It reads as a macro that could not run.
    #[error("{0}")]
    Semantic(#[from] ValidateError),
}

/// The macro in pasted text: Markdown fences come off, a whole db.yaml is
/// refused as one, and the rest is checked in full but for the name.
pub fn prepare_macro_yaml(raw: &str) -> Result<(EntityName<kind::Macro>, Macro), MacroYamlError> {
    let yaml = strip_yaml_fences(raw);
    if yaml.is_empty() {
        return Err(MacroYamlError::Empty);
    }
    let doc = parse_guarded(yaml)?;
    if is_whole_database(&doc) {
        return Err(MacroYamlError::WholeDatabase);
    }
    let (name, entry) = split_document(doc)?;
    let report = report_macro_entry_schema(&entry);
    if !report.is_ok() {
        return Err(MacroYamlError::Schema(report));
    }
    let macro_ = decode_macro_from_map(&entry)?;
    sqyre_validate::validate_macro(&macro_)?;
    Ok((name, macro_))
}

/// `raw` without the Markdown code fence around it.
fn strip_yaml_fences(raw: &str) -> &str {
    let text = raw.trim();
    let text = ["```yaml", "```yml", "```"]
        .iter()
        .find_map(|fence| text.strip_prefix(fence))
        .unwrap_or(text);
    text.strip_suffix("```").unwrap_or(text).trim()
}

fn is_whole_database(doc: &Value) -> bool {
    doc.get("macros").is_some() && doc.get("root").is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACRO: &str = "name: ok\nroot:\n  type: loop\n  name: root\n";

    fn refused(yaml: &str) -> MacroYamlError {
        prepare_macro_yaml(yaml).unwrap_err()
    }

    #[test]
    fn a_fenced_macro_reads_like_a_bare_one() {
        for yaml in [
            MACRO.to_string(),
            format!("```yaml\n{MACRO}```"),
            format!("```yml\n{MACRO}```"),
            format!("\n```\r\n{MACRO}\n```\n"),
        ] {
            let (name, _) = prepare_macro_yaml(&yaml).unwrap_or_else(|e| panic!("{yaml:?}: {e}"));
            assert_eq!(name.as_str(), "ok");
        }
    }

    #[test]
    fn nothing_to_read_is_refused_as_empty() {
        for yaml in ["", "  \n", "```yaml\n```", "```\n```"] {
            assert!(matches!(refused(yaml), MacroYamlError::Empty), "{yaml:?}");
        }
    }

    #[test]
    fn a_whole_database_is_refused_as_one() {
        for yaml in ["macros:\n  a: {}\n", "macros: {}\nprograms: {}\n"] {
            assert!(
                matches!(refused(yaml), MacroYamlError::WholeDatabase),
                "{yaml:?}"
            );
        }
    }

    /// Text that is no macro document says what stopped it being read.
    #[test]
    fn unreadable_text_is_refused_with_its_reason() {
        let big = format!("name: {}\n", "x".repeat(crate::macro_codec::MAX_YAML_BYTES));
        for (yaml, says) in [
            (big.as_str(), "too large"),
            (":\n  - oops", "yaml parse"),
            ("name: a\nname: b\n", "duplicate"),
            ("a: &x [1]\nb: *x\n", "aliases"),
            ("just words", "expected mapping"),
            ("root: {}\n", "names its macro under \"name\""),
            ("name: 3\nroot: {}\n", "names its macro under \"name\""),
            (
                "name: n\nroot: { type: wait, time: 1 }\n",
                "root must be a loop",
            ),
        ] {
            let error = refused(yaml);
            assert!(matches!(error, MacroYamlError::Decode(_)), "{error:?}");
            assert!(error.to_string().contains(says), "{error}");
        }
    }

    /// The field tables answer before the decode: a key, a value or a range
    /// they do not allow is refused at its path.
    #[test]
    fn a_broken_key_value_or_range_is_refused_at_its_path() {
        let blur = |blur: i32| {
            format!("{MACRO}  subactions:\n  - {{ type: imagesearch, name: i, targets: [a~b], searcharea: a~c, blur: {blur} }}\n")
        };
        prepare_macro_yaml(&blur(50)).unwrap();
        for (yaml, says) in [
            (
                format!("{MACRO}extra: 1\n"),
                "/extra: unknown key \"extra\"",
            ),
            (
                format!("{MACRO}  subactions:\n  - {{ type: wait, nope: 1 }}\n"),
                "/root/subactions/0/nope: unknown key \"nope\"",
            ),
            (
                blur(500),
                "/root/subactions/0/blur: must be between 0 and 99",
            ),
        ] {
            let error = refused(&yaml);
            assert!(matches!(error, MacroYamlError::Schema(_)), "{error:?}");
            assert_eq!(error.to_string(), says);
        }
    }
}
