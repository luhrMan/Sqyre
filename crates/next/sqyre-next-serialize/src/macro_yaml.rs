//! The pasted / edited single-macro YAML pipeline behind Validate, Apply and
//! Import: text checks, generated JSON Schema (`additionalProperties: false`),
//! serde decode, then the name ([`sqyre_next_validate::validate_named`]) and
//! the macro ([`sqyre_next_validate::validate_macro`]).

use crate::{
    check_yaml_nesting_depth, check_yaml_safety, decode_macro_document, wire_check::WireFault,
    SerializeError, MAX_MACRO_YAML_BYTES,
};
use serde_yaml::Value as YamlValue;
use sqyre_next_domain::{kind, EntityKind, EntityName, Macro, NameKey};
use sqyre_next_validate::ValidateError;
use thiserror::Error;

/// Why a pasted / edited macro document was refused.
#[derive(Debug, Error)]
pub enum MacroYamlError {
    #[error("Paste a macro YAML document first.")]
    Empty,
    #[error("Paste a single macro document (with `name:` and `root:`), not a full db.yaml.")]
    WholeDatabase,
    #[error("YAML document too large ({0} bytes; max {MAX_MACRO_YAML_BYTES})")]
    TooLarge(usize),
    #[error("YAML safety: {0}")]
    Unsafe(#[source] SerializeError),
    #[error("YAML parse: {0}")]
    Parse(#[source] serde_yaml::Error),
    /// The document breaks the generated schema.
    #[error("{}", .0.summary())]
    Schema(YamlValidateReport),
    #[error("decode: {0}")]
    Decode(#[source] SerializeError),
    #[error("semantic: {0}")]
    Semantic(#[source] ValidateError),
}

/// One schema / decode / semantic error with a YAML-ish instance path.
#[derive(Debug)]
pub struct YamlSchemaError {
    pub path: String,
    pub problem: YamlProblem,
}

/// What is wrong with a document, in the layer that found it.
#[derive(Debug, Error)]
pub enum YamlProblem {
    /// The text was refused before its shape was checked: empty,
    /// oversized, unsafe or not YAML.
    #[error(transparent)]
    Refused(MacroYamlError),
    #[error(transparent)]
    Schema(WireFault),
    #[error(transparent)]
    Decode(SerializeError),
    #[error(transparent)]
    Semantic(ValidateError),
}

impl YamlSchemaError {
    /// `problem` at the document's top.
    fn top(problem: YamlProblem) -> Self {
        Self {
            path: "/".into(),
            problem,
        }
    }

    pub fn layer(&self) -> YamlValidateLayer {
        match self.problem {
            YamlProblem::Refused(_) | YamlProblem::Schema(_) => YamlValidateLayer::Schema,
            YamlProblem::Decode(_) => YamlValidateLayer::Decode,
            YamlProblem::Semantic(_) => YamlValidateLayer::Semantic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YamlValidateLayer {
    Schema,
    Decode,
    Semantic,
}

impl std::fmt::Display for YamlSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() || self.path == "/" {
            write!(f, "[{:?}] {}", self.layer(), self.problem)
        } else {
            write!(f, "[{:?}] {}: {}", self.layer(), self.path, self.problem)
        }
    }
}

/// Aggregate validation result for the editor status line.
#[derive(Debug, Default)]
pub struct YamlValidateReport {
    pub errors: Vec<YamlSchemaError>,
}

impl YamlValidateReport {
    pub fn ok() -> Self {
        Self { errors: Vec::new() }
    }

    /// A report of one problem at the document's top.
    fn one(problem: YamlProblem) -> Self {
        Self {
            errors: vec![YamlSchemaError::top(problem)],
        }
    }

    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn summary(&self) -> String {
        match self.errors.as_slice() {
            [] => "Valid".into(),
            [one] => one.to_string(),
            many => format!("{} errors; first: {}", many.len(), many[0]),
        }
    }
}

/// Schema-only check on a parsed macro document: the keys, value shapes
/// and ranges the macro and action types allow.
pub fn report_macro_yaml_schema(value: &YamlValue) -> YamlValidateReport {
    schema_report(value, crate::wire_check::check_macro_document)
}

/// Schema-only check on a macro's entry in `db.yaml`: a macro document's
/// keys without its name, which is the entry's key.
pub fn report_macro_entry_schema(value: &YamlValue) -> YamlValidateReport {
    schema_report(value, crate::wire_check::check_macro_entry)
}

/// The macro's name, then the macro.
fn check_named_macro(name: &EntityName<kind::Macro>, macro_: &Macro) -> Result<(), ValidateError> {
    sqyre_next_validate::validate_named(EntityKind::Macro, name.as_str())?;
    sqyre_next_validate::validate_macro(macro_)
}

/// Schema-only check on a parsed program document: the keys, value shapes
/// and ranges the program entity types allow.
pub fn report_program_yaml_schema(value: &YamlValue) -> YamlValidateReport {
    schema_report(value, crate::wire_check::check_program_document)
}

/// Schema-only check on a program's entry in `db.yaml`: a program document's
/// keys without its name, which is the entry's key.
pub fn report_program_entry_schema(value: &YamlValue) -> YamlValidateReport {
    schema_report(value, crate::wire_check::check_program_entry)
}

/// The nesting check, then `check`'s problems, as schema errors.
fn schema_report(
    value: &YamlValue,
    check: fn(&YamlValue) -> Vec<crate::wire_check::WireProblem>,
) -> YamlValidateReport {
    if let Err(e) = check_yaml_nesting_depth(value) {
        return YamlValidateReport::one(YamlProblem::Refused(MacroYamlError::Unsafe(e)));
    }
    let errors = check(value)
        .into_iter()
        .map(|p| YamlSchemaError {
            path: p.path,
            problem: YamlProblem::Schema(p.fault),
        })
        .collect();
    YamlValidateReport { errors }
}

/// Reject oversized or alias-bearing YAML text before it reaches `serde_yaml`.
fn check_macro_yaml_text(yaml: &str) -> Result<(), MacroYamlError> {
    if yaml.len() > MAX_MACRO_YAML_BYTES {
        return Err(MacroYamlError::TooLarge(yaml.len()));
    }
    check_yaml_safety(yaml).map_err(MacroYamlError::Unsafe)
}

/// Schema + decode + semantic validation. Does not uniquify the name.
fn validate_macro_yaml(yaml: &str) -> Result<(EntityName<kind::Macro>, Macro), MacroYamlError> {
    let trimmed = yaml.trim();
    if trimmed.is_empty() {
        return Err(MacroYamlError::Empty);
    }
    check_macro_yaml_text(trimmed)?;
    let value: YamlValue = serde_yaml::from_str(trimmed).map_err(MacroYamlError::Parse)?;
    let report = report_macro_yaml_schema(&value);
    if !report.is_ok() {
        return Err(MacroYamlError::Schema(report));
    }
    let (name, macro_) = decode_macro_document(trimmed).map_err(MacroYamlError::Decode)?;
    check_named_macro(&name, &macro_).map_err(MacroYamlError::Semantic)?;
    Ok((name, macro_))
}

/// Full validate report for the editor (collects first failure layer).
pub fn report_macro_yaml(yaml: &str) -> YamlValidateReport {
    let trimmed = yaml.trim();
    if trimmed.is_empty() {
        return YamlValidateReport::one(YamlProblem::Refused(MacroYamlError::Empty));
    }
    if let Err(e) = check_macro_yaml_text(trimmed) {
        return YamlValidateReport::one(YamlProblem::Refused(e));
    }
    let value: YamlValue = match serde_yaml::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return YamlValidateReport::one(YamlProblem::Refused(MacroYamlError::Parse(e)));
        }
    };
    let schema_report = report_macro_yaml_schema(&value);
    if !schema_report.is_ok() {
        return schema_report;
    }
    let (name, macro_) = match decode_macro_document(trimmed) {
        Ok(doc) => doc,
        Err(e) => return YamlValidateReport::one(YamlProblem::Decode(e)),
    };
    if let Err(e) = check_named_macro(&name, &macro_) {
        return YamlValidateReport::one(YamlProblem::Semantic(e));
    }
    YamlValidateReport::ok()
}

/// Strip markdown fences, reject db.yaml wrappers, then validate.
pub fn prepare_macro_yaml(raw: &str) -> Result<(EntityName<kind::Macro>, Macro), MacroYamlError> {
    let yaml = strip_yaml_fences(raw);
    if looks_like_db_yaml(&yaml) {
        return Err(MacroYamlError::WholeDatabase);
    }
    validate_macro_yaml(&yaml)
}

/// Like [`prepare_macro_yaml`] but uniquifies `name` against the names
/// `taken` holds (by [`NameKey`]).
pub fn prepare_import_macro_yaml(
    raw: &str,
    taken: impl Fn(&NameKey) -> bool,
) -> Result<(EntityName<kind::Macro>, Macro), MacroYamlError> {
    let (name, macro_) = prepare_macro_yaml(raw)?;
    let name = EntityName::new(sqyre_next_validate::unique_name(name.as_str(), |n| {
        taken(&NameKey::of(n))
    }));
    Ok((name, macro_))
}

/// Strip common markdown fences from pasted YAML.
pub fn strip_yaml_fences(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("```yaml") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("```yml") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("```") {
        s = rest;
    }
    s = s.trim();
    if let Some(stripped) = s.strip_suffix("```") {
        s = stripped.trim();
    }
    s.to_string()
}

fn looks_like_db_yaml(yaml: &str) -> bool {
    // Unsafe input fails the real decode below with the safety error.
    if check_yaml_safety(yaml).is_err() {
        return false;
    }
    let Ok(YamlValue::Mapping(map)) = serde_yaml::from_str(yaml) else {
        return false;
    };
    let has_macros = map.contains_key(YamlValue::String("macros".into()));
    let has_root = map.contains_key(YamlValue::String("root".into()));
    has_macros && !has_root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_YAML_NESTING_DEPTH;
    use sqyre_next_domain::Loop;
    use sqyre_next_domain::{Action, ActionKind, ActionType, Macro};

    // Local helper: encode blank actions via domain + serialize.
    fn encode_blank(type_key: &str) -> String {
        let action = Action::blank(ActionType::from_key(type_key).expect(type_key));
        let mut m = Macro::new(0, vec![]);
        // Root must stay a loop; nest blank under root for non-loop types.
        if matches!(action.kind, ActionKind::Loop(_)) && type_key == "loop" {
            m.root = action;
            // Ensure root loop name for decode.
            if let ActionKind::Loop(Loop { name, .. }) = &mut m.root.kind {
                *name = "root".into();
            }
        } else {
            m.root = sqyre_next_domain::root_loop(vec![action]);
        }
        crate::encode_macro_document(&EntityName::new("stub"), &m).unwrap()
    }

    #[test]
    fn schema_report_flags_nesting_too_deep() {
        // Build a YAML value nested deeper than MAX_YAML_NESTING_DEPTH.
        let mut v = YamlValue::Null;
        for _ in 0..MAX_YAML_NESTING_DEPTH + 10 {
            v = YamlValue::Sequence(vec![v]);
        }
        let report = report_macro_yaml_schema(&v);
        assert!(!report.is_ok());
        assert!(
            report.errors[0].problem.to_string().contains("nesting"),
            "{report:?}"
        );
    }

    #[test]
    fn validate_macro_yaml_rejects_oversized_document() {
        let big = format!("name: {}\n", "x".repeat(MAX_MACRO_YAML_BYTES));
        let err = validate_macro_yaml(&big).unwrap_err().to_string();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn report_flags_decode_layer_for_non_loop_root() {
        let yaml = r#"
name: bad-root
root:
  type: wait
  time: 1
"#;
        let report = report_macro_yaml(yaml);
        assert!(!report.is_ok());
        assert_eq!(
            report.errors[0].layer(),
            YamlValidateLayer::Decode,
            "{report:?}"
        );
    }

    #[test]
    fn rejects_unknown_top_level_key() {
        let yaml = r#"
name: bad
root:
  type: loop
  name: root
  count: 1
  subactions: []
extra: true
"#;
        let report = report_macro_yaml(yaml);
        assert!(!report.is_ok(), "{report:?}");
        assert_eq!(report.errors[0].layer(), YamlValidateLayer::Schema);
    }

    #[test]
    fn every_action_fixture_passes_the_schema() {
        let yaml = include_str!("../tests/fixtures/every_action.yaml");
        let report = report_macro_yaml(yaml);
        let schema: Vec<_> = report
            .errors
            .iter()
            .filter(|e| e.layer() != YamlValidateLayer::Semantic)
            .collect();
        assert!(schema.is_empty(), "{schema:?}");
    }

    #[test]
    fn rejects_out_of_range_number_in_the_schema_layer() {
        let doc = |blur: i32| {
            format!(
                "name: n\nroot:\n  type: loop\n  name: root\n  subactions:\n    \
                 - type: imagesearch\n      name: img\n      blur: {blur}\n"
            )
        };
        let schema_errors = |blur| {
            report_macro_yaml(&doc(blur))
                .errors
                .into_iter()
                .filter(|e| e.layer() == YamlValidateLayer::Schema)
                .count()
        };
        assert_eq!(schema_errors(50), 0);
        assert_eq!(schema_errors(500), 1);
    }

    #[test]
    fn rejects_unknown_action_field() {
        let yaml = r#"
name: bad
root:
  type: loop
  name: root
  count: 1
  subactions:
    - type: wait
      time: 1
      notafield: 1
"#;
        let report = report_macro_yaml(yaml);
        assert!(!report.is_ok());
        assert_eq!(report.errors[0].layer(), YamlValidateLayer::Schema);
    }

    #[test]
    fn accepts_minimal_macro() {
        let yaml = r#"
name: ok
root:
  type: loop
  name: root
  count: 1
  subactions: []
"#;
        assert!(validate_macro_yaml(yaml).is_ok());
    }

    #[test]
    fn every_blank_action_schema_and_decode() {
        for t in ActionType::ALL {
            let key = t.key();
            let yaml = encode_blank(key);
            let value: YamlValue = serde_yaml::from_str(&yaml).unwrap();
            let report = report_macro_yaml_schema(&value);
            assert!(
                report.is_ok(),
                "blank {key} schema failed: {}",
                report.summary()
            );
            decode_macro_document(&yaml).unwrap_or_else(|e| panic!("blank {key} decode: {e}"));
        }
    }

    #[test]
    fn prepare_import_uniquifies() {
        let yaml = r#"
name: demo
root:
  type: loop
  name: root
  count: 1
  subactions: []
"#;
        let taken = |names: &'static [&'static str]| {
            move |key: &NameKey| names.iter().any(|n| &NameKey::of(n) == key)
        };
        let name = |taken_names| {
            prepare_import_macro_yaml(yaml, taken(taken_names))
                .unwrap()
                .0
        };
        assert_eq!(name(&["demo"]).as_str(), "demo 2");
        assert_eq!(name(&["demo", "demo 2"]).as_str(), "demo 3");
        // A name taken in another case is taken.
        assert_eq!(name(&["DEMO"]).as_str(), "demo 2");
        assert_eq!(name(&[]).as_str(), "demo");
    }

    #[test]
    fn strip_yaml_fences_variants() {
        assert_eq!(strip_yaml_fences("```yaml\nname: x\n```"), "name: x");
        assert_eq!(strip_yaml_fences("```yml\nname: x\n```"), "name: x");
        assert_eq!(strip_yaml_fences("```\nname: x\n```"), "name: x");
        assert_eq!(strip_yaml_fences("  name: x  "), "name: x");
    }

    #[test]
    fn prepare_rejects_empty_and_db_yaml() {
        assert!(prepare_macro_yaml("").is_err());
        assert!(prepare_macro_yaml("```yaml\n```").is_err());
        let db = r#"
macros:
  - name: a
    root:
      type: loop
      name: root
      count: 1
      subactions: []
"#;
        let err = prepare_macro_yaml(db).unwrap_err().to_string();
        assert!(err.contains("db.yaml"), "{err}");
    }

    #[test]
    fn report_covers_empty_parse_semantic_and_ok() {
        let empty = report_macro_yaml("   ");
        assert!(!empty.is_ok());
        assert_eq!(empty.errors[0].layer(), YamlValidateLayer::Schema);
        assert!(matches!(
            empty.errors[0].problem,
            YamlProblem::Refused(MacroYamlError::Empty)
        ));

        let parse = report_macro_yaml(":\n  - oops");
        assert!(!parse.is_ok());
        // Safety scan may surface the syntax error before serde_yaml sees it.
        assert!(parse.summary().contains("yaml parse"), "{parse:?}");

        // Well-formed YAML that serde_yaml still rejects (duplicate key).
        let dup = report_macro_yaml("name: a\nname: b\n");
        assert_eq!(dup.errors.len(), 1, "{dup:?}");
        assert_eq!(dup.errors[0].path, "/");
        assert!(
            dup.errors[0].problem.to_string().contains("duplicate"),
            "{dup:?}"
        );

        let semantic = report_macro_yaml(
            r#"
name: ""
root:
  type: loop
  name: root
  count: 1
  subactions: []
"#,
        );
        assert!(!semantic.is_ok(), "{semantic:?}");
        assert_eq!(semantic.errors[0].layer(), YamlValidateLayer::Semantic);

        let ok = report_macro_yaml(
            r#"
name: ok
root:
  type: loop
  name: root
  count: 1
  subactions: []
"#,
        );
        assert!(ok.is_ok());
        assert_eq!(ok.summary(), "Valid");
    }

    #[test]
    fn schema_error_display_and_multi_summary() {
        let rooted = YamlSchemaError::top(YamlProblem::Refused(MacroYamlError::Empty));
        let top = "[Schema] Paste a macro YAML document first.";
        assert_eq!(rooted.to_string(), top);
        let nested = YamlSchemaError {
            path: "/root/type".into(),
            problem: YamlProblem::Decode(SerializeError::Message("bad")),
        };
        assert_eq!(nested.to_string(), "[Decode] /root/type: bad");

        let report = YamlValidateReport {
            errors: vec![rooted, nested],
        };
        let summary = report.summary();
        assert!(summary.starts_with("2 errors; first:"), "{summary}");
        assert!(summary.contains(top), "{summary}");
    }

    #[test]
    fn validate_macro_yaml_rejects_empty_and_schema() {
        assert!(validate_macro_yaml("").is_err());
        let err = validate_macro_yaml(
            r#"
name: bad
root:
  type: loop
  name: root
  count: 1
  subactions: []
extra: 1
"#,
        )
        .unwrap_err()
        .to_string();
        assert_eq!(err, "[Schema] /extra: unknown key \"extra\"");
    }
}
