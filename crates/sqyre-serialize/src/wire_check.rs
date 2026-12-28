//! Checks a parsed macro or program entry against the `sqyre_domain` field
//! tables: allowed and required keys, value shapes, enum values and number
//! ranges. Each action is checked against its own `type`, so a problem is
//! reported at its exact path (`/root/subactions/0/blur`).

use serde_yaml::Value;
use sqyre_domain::{
    ActionFlags, ActionType, Bounded, Choice, FieldKind, FieldSpec, Fields, Macro, MapKey, Program,
    Resolution, Rgb,
};
use thiserror::Error;

use crate::{check_yaml_nesting_depth, MAX_YAML_NESTING_DEPTH};

/// Stop collecting after this many problems; the first ones are what matter.
const MAX_PROBLEMS: usize = 32;

/// One problem: a `/`-separated path into the entry and what is wrong there.
#[derive(Debug, Clone, PartialEq)]
pub struct WireProblem {
    pub path: String,
    pub fault: WireFault,
}

impl std::fmt::Display for WireProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path == "/" {
            write!(f, "{}", self.fault)
        } else {
            write!(f, "{}: {}", self.path, self.fault)
        }
    }
}

/// The first problems found in an entry, in document order.
#[derive(Debug)]
pub struct YamlValidateReport {
    pub errors: Vec<WireProblem>,
}

impl YamlValidateReport {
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

/// What is wrong at one place in a document, by the field tables.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum WireFault {
    #[error("yaml nesting too deep (max {MAX_YAML_NESTING_DEPTH})")]
    TooDeep,
    /// The value has the wrong shape: `expected` names the right one.
    #[error("expected {expected}")]
    Expected { expected: &'static str },
    #[error("keys must be text")]
    KeyNotText,
    #[error("unknown key \"{key}\"")]
    UnknownKey { key: String },
    #[error("missing required key \"{key}\"")]
    MissingKey { key: &'static str },
    #[error("missing one of: {}", field.wire_keys().join(", "))]
    MissingOneOf { field: &'static FieldSpec },
    #[error("only one of: {}", field.wire_keys().join(", "))]
    MoreThanOneOf { field: &'static FieldSpec },
    #[error("unknown action type \"{word}\"")]
    UnknownActionType { word: String },
    #[error("must be between {} and {}", range.min, range.max)]
    OutOfRange { range: Bounded },
    #[error(
        "expected one of: {}",
        choices.iter().map(|c| c.wire).collect::<Vec<_>>().join(", ")
    )]
    NotOneOf { choices: &'static [Choice] },
}

fn expected(expected: &'static str) -> WireFault {
    WireFault::Expected { expected }
}

/// The format problems of a macro's entry in `db.yaml`. Its name is the
/// entry's key, never written inside it.
pub fn report_macro_entry_schema(entry: &Value) -> YamlValidateReport {
    report(entry, <Macro as Fields>::FIELDS)
}

/// The format problems of a program's entry in `db.yaml`, named like a
/// macro's.
pub fn report_program_entry_schema(entry: &Value) -> YamlValidateReport {
    report(entry, <Program as Fields>::FIELDS)
}

fn report(entry: &Value, fields: &'static [FieldSpec]) -> YamlValidateReport {
    let mut c = Checker::default();
    if check_yaml_nesting_depth(entry).is_err() {
        c.report("", WireFault::TooDeep);
    } else {
        c.object(entry, &[fields], "", false);
    }
    YamlValidateReport { errors: c.problems }
}

#[derive(Default)]
struct Checker {
    problems: Vec<WireProblem>,
}

impl Checker {
    fn report(&mut self, path: &str, fault: WireFault) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(WireProblem {
                path: if path.is_empty() {
                    "/".into()
                } else {
                    path.into()
                },
                fault,
            });
        }
    }

    /// A mapping whose keys come from `field_sets`; `action_type` also allows
    /// the `type` key, which [`Self::action`] has already matched.
    fn object(
        &mut self,
        value: &Value,
        field_sets: &[&'static [FieldSpec]],
        path: &str,
        action_type: bool,
    ) {
        let value = untagged(value);
        let Some(map) = value.as_mapping() else {
            self.report(path, expected("a mapping"));
            return;
        };
        let fields = || field_sets.iter().flat_map(|set| set.iter());
        for (key, v) in map {
            let Some(key) = key.as_str() else {
                self.report(path, WireFault::KeyNotText);
                continue;
            };
            let at = format!("{path}/{key}");
            if action_type && key == "type" {
                continue;
            }
            match fields().find_map(|f| written_as(f, key)) {
                Some(f) => self.field(v, f, &at),
                None => self.report(&at, WireFault::UnknownKey { key: key.into() }),
            }
        }
        for f in fields() {
            self.presence(map, f, path);
        }
    }

    /// Reports `f` missing from `map` when it must be there, and a
    /// [`FieldKind::OneOf`] written more than once. A [`FieldKind::Toggle`]
    /// that is on checks its own fields the same way.
    fn presence(&mut self, map: &serde_yaml::Mapping, f: &'static FieldSpec, path: &str) {
        let keys = f.wire_keys();
        let written = keys.iter().filter(|k| map.contains_key(**k)).count();
        match f.kind {
            FieldKind::OneOf(_) => match written {
                0 if f.required => self.report(path, WireFault::MissingOneOf { field: f }),
                2.. => self.report(path, WireFault::MoreThanOneOf { field: f }),
                _ => {}
            },
            FieldKind::Toggle(fields) if written > 0 => {
                for inner in fields {
                    self.presence(map, inner, path);
                }
            }
            _ if f.required && written == 0 => {
                self.report(path, WireFault::MissingKey { key: f.key })
            }
            _ => {}
        }
    }

    fn action(&mut self, value: &Value, path: &str) {
        let value = untagged(value);
        let Some(map) = value.as_mapping() else {
            self.report(path, expected("an action mapping"));
            return;
        };
        let Some(ty) = map.get("type") else {
            self.report(path, WireFault::MissingKey { key: "type" });
            return;
        };
        let Some(ty) = ty.as_str() else {
            self.report(&format!("{path}/type"), expected("a string"));
            return;
        };
        match ActionType::from_key(ty) {
            Some(t) => self.object(
                value,
                &[<ActionFlags as Fields>::FIELDS, t.fields()],
                path,
                true,
            ),
            None => self.report(
                &format!("{path}/type"),
                WireFault::UnknownActionType { word: ty.into() },
            ),
        }
    }

    fn field(&mut self, v: &Value, f: &'static FieldSpec, path: &str) {
        let v = untagged(v);
        match f.kind {
            FieldKind::Text | FieldKind::Ref(_) | FieldKind::Output(_) | FieldKind::Key => {
                self.expect(v.is_string(), path, "a string")
            }
            FieldKind::Bool => self.expect(v.is_bool(), path, "true or false"),
            FieldKind::Number => self.expect(v.is_number(), path, "a number"),
            FieldKind::Bounded(b) => match v.as_f64() {
                Some(n) if b.contains(n) => {}
                Some(_) => self.report(path, WireFault::OutOfRange { range: b }),
                None => self.report(path, expected("a number")),
            },
            FieldKind::Value | FieldKind::NumberExpr => self.expect(
                v.is_null() || v.is_bool() || v.is_number() || v.is_string(),
                path,
                "a number, text, true/false or nothing",
            ),
            FieldKind::Count => self.expect(
                v.is_null() || v.is_number() || v.is_string(),
                path,
                "a count",
            ),
            FieldKind::Color | FieldKind::HexColor => self.expect(v.is_string(), path, "a colour"),
            FieldKind::FixedColor => self.expect(
                v.as_str().is_some_and(|s| Rgb::parse(s).is_some()),
                path,
                "a colour",
            ),
            FieldKind::Positive | FieldKind::Monitor => self.expect(
                v.as_u64()
                    .is_some_and(|n| n >= 1 && u32::try_from(n).is_ok()),
                path,
                "a whole number from 1",
            ),
            FieldKind::Coord(_) => self.expect(v.is_string() || v.is_null(), path, "a reference"),
            FieldKind::Tags(_) | FieldKind::TagFilters | FieldKind::Refs(_) | FieldKind::Keys => {
                for (i, item) in self.items(v, path) {
                    self.expect(item.is_string(), &format!("{path}/{i}"), "a string");
                }
            }
            FieldKind::Enum(choices) => match v.as_str() {
                Some(s) if choices.iter().any(|c| c.wire == s) => {}
                _ => self.report(path, WireFault::NotOneOf { choices }),
            },
            FieldKind::Action => self.action(v, path),
            FieldKind::Rows(rows) => {
                for (i, item) in self.items(v, path) {
                    self.object(item, &[rows], &format!("{path}/{i}"), false);
                }
            }
            FieldKind::Keyed(key, fields) => {
                let Some(map) = v.as_mapping() else {
                    self.report(path, expected("a mapping"));
                    return;
                };
                for (k, row) in map {
                    let Some(k) = k.as_str() else {
                        self.report(path, WireFault::KeyNotText);
                        continue;
                    };
                    let at = format!("{path}/{k}");
                    if key == MapKey::Resolution && k.parse::<Resolution>().is_err() {
                        self.report(&at, expected("a resolution such as 1920x1080"));
                        continue;
                    }
                    self.object(row, &[fields], &at, false);
                }
            }
            FieldKind::Nested(fields) => self.object(v, &[fields], path, false),
            // Never written under their own key: `Self::object` checks each
            // of their fields under that field's key.
            FieldKind::OneOf(_) | FieldKind::Toggle(_) => {}
            FieldKind::Actions => {
                for (i, item) in self.items(v, path) {
                    self.action(item, &format!("{path}/{i}"));
                }
            }
        }
    }

    /// The items of a sequence, or none (after reporting) when `v` is not one.
    fn items<'v>(&mut self, v: &'v Value, path: &str) -> impl Iterator<Item = (usize, &'v Value)> {
        let seq = v.as_sequence();
        if seq.is_none() {
            self.report(path, expected("a list"));
        }
        seq.into_iter().flatten().enumerate()
    }

    /// Reports `path` as not `shape` unless `ok`.
    fn expect(&mut self, ok: bool, path: &str, shape: &'static str) {
        if !ok {
            self.report(path, expected(shape));
        }
    }
}

/// The spec a mapping key `key` is checked against, when `f` is written
/// under it: `f` itself, or a field of a [`FieldKind::OneOf`] or
/// [`FieldKind::Toggle`].
fn written_as<'f>(f: &'f FieldSpec, key: &str) -> Option<&'f FieldSpec> {
    match f.kind.alternatives() {
        Some(fields) => fields.iter().find_map(|inner| written_as(inner, key)),
        None => (f.key == key).then_some(f),
    }
}

/// `value` with any YAML tags (`!foo 5`) peeled off.
fn untagged(mut value: &Value) -> &Value {
    while let Value::Tagged(t) = value {
        value = &t.value;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each problem as its path and message.
    fn listed(report: YamlValidateReport) -> Vec<(String, String)> {
        report
            .errors
            .into_iter()
            .map(|p| (p.path, p.fault.to_string()))
            .collect()
    }

    fn problems(yaml: &str) -> Vec<(String, String)> {
        listed(report_macro_entry_schema(
            &serde_yaml::from_str(yaml).unwrap(),
        ))
    }

    fn entry(action: &str) -> String {
        format!("root:\n  type: loop\n  name: root\n  subactions:\n    - {action}\n")
    }

    #[test]
    fn minimal_macro_passes() {
        assert_eq!(problems(&entry("type: wait")), vec![]);
    }

    #[test]
    fn reports_each_problem_at_its_path() {
        let cases = [
            (
                "type: imagesearch\n      name: i\n      blur: 500",
                "/root/subactions/0/blur",
                "must be between 0 and 99",
            ),
            (
                "type: wait\n      bogus: 1",
                "/root/subactions/0/bogus",
                "unknown key \"bogus\"",
            ),
            (
                "type: nope",
                "/root/subactions/0/type",
                "unknown action type \"nope\"",
            ),
            (
                "type: press",
                "/root/subactions/0",
                "missing one of: key, button",
            ),
            (
                "type: press\n      key: a\n      button: left",
                "/root/subactions/0",
                "only one of: key, button",
            ),
            (
                "type: while",
                "/root/subactions/0/type",
                "unknown action type \"while\"",
            ),
            (
                "type: loop\n      name: l\n      match: some",
                "/root/subactions/0/match",
                "expected one of: all, any",
            ),
            (
                "type: loop\n      name: l\n      clauses: [{left: a, operator: '==', right: b, x: 1}]",
                "/root/subactions/0/clauses/0/x",
                "unknown key \"x\"",
            ),
            (
                "type: press\n      button: thumb",
                "/root/subactions/0/button",
                "expected one of: left, right, middle",
            ),
            (
                "type: navigateselect\n      select: {key: [a]}",
                "/root/subactions/0/select/key",
                "expected a string",
            ),
            (
                "type: navigateselect\n      select: {button: left, how: hard}",
                "/root/subactions/0/select/how",
                "unknown key \"how\"",
            ),
            (
                "type: wait\n      passthrough: 3",
                "/root/subactions/0/passthrough",
                "unknown key \"passthrough\"",
            ),
            (
                "type: wait\n      continuekey: [1]",
                "/root/subactions/0/continuekey/0",
                "expected a string",
            ),
            (
                "type: setvariable\n      assignments: [{variablename: v, extra: 1}]",
                "/root/subactions/0/assignments/0/extra",
                "unknown key \"extra\"",
            ),
            (
                "type: wait\n      time: [1]",
                "/root/subactions/0/time",
                "expected a number, text, true/false or nothing",
            ),
            ("3", "/root/subactions/0", "expected an action mapping"),
            (
                "name: x",
                "/root/subactions/0",
                "missing required key \"type\"",
            ),
            ("type: 3", "/root/subactions/0/type", "expected a string"),
            (
                "type: imagesearch\n      name: i\n      blur: soft",
                "/root/subactions/0/blur",
                "expected a number",
            ),
            (
                "type: wait\n      continuekey: k",
                "/root/subactions/0/continuekey",
                "expected a list",
            ),
            (
                "type: wait\n      1: x",
                "/root/subactions/0",
                "keys must be text",
            ),
            (
                "type: setvariable\n      assignments: [3]",
                "/root/subactions/0/assignments/0",
                "expected a mapping",
            ),
        ];
        for (action, path, message) in cases {
            let p = problems(&entry(action));
            assert_eq!(p, vec![(path.to_string(), message.to_string())], "{action}");
        }
    }

    #[test]
    fn checks_the_macro_entry_itself() {
        let problem = |path: &str, message: &str| vec![(path.to_string(), message.to_string())];
        assert_eq!(
            problems("name: n\nroot:\n  type: loop\n  name: root\n"),
            problem("/name", "unknown key \"name\"")
        );
        assert_eq!(
            problems("root: 3\n"),
            problem("/root", "expected an action mapping")
        );
        assert_eq!(problems("[]"), problem("/", "expected a mapping"));
    }

    #[test]
    fn an_entry_nested_too_deep_is_not_walked() {
        let mut deep = Value::Null;
        for _ in 0..MAX_YAML_NESTING_DEPTH + 10 {
            deep = Value::Sequence(vec![deep]);
        }
        let report = report_macro_entry_schema(&deep);
        assert!(!report.is_ok());
        assert_eq!(report.summary(), "yaml nesting too deep (max 64)");
    }

    #[test]
    fn a_summary_counts_the_problems_and_quotes_the_first() {
        let summary =
            |yaml: &str| report_macro_entry_schema(&serde_yaml::from_str(yaml).unwrap()).summary();
        assert_eq!(summary(&entry("type: wait")), "Valid");
        assert_eq!(
            summary(&entry("type: wait\n      a: 1")),
            "/root/subactions/0/a: unknown key \"a\""
        );
        assert_eq!(
            summary(&entry("type: wait\n      a: 1\n      b: 1")),
            "2 errors; first: /root/subactions/0/a: unknown key \"a\""
        );
    }

    /// What each blank action is written as passes.
    #[test]
    fn every_blank_action_passes() {
        for t in ActionType::ALL {
            let mut m = Macro::new(0, vec![]);
            m.root = sqyre_domain::root_loop(vec![sqyre_domain::Action::blank(*t)]);
            let entry = Value::Mapping(crate::encode_macro_to_map(&m).unwrap());
            assert_eq!(listed(report_macro_entry_schema(&entry)), vec![], "{t:?}");
        }
    }

    #[test]
    fn the_every_action_fixture_passes() {
        let fixture = include_str!("../tests/fixtures/every_action.yaml");
        let mut doc: serde_yaml::Mapping = serde_yaml::from_str(fixture).unwrap();
        doc.remove("name").expect("the document's name");
        assert_eq!(
            listed(report_macro_entry_schema(&Value::Mapping(doc))),
            vec![]
        );
    }

    #[test]
    fn variable_type_is_checked_not_mistaken_for_an_action_type() {
        let p = problems("root:\n  type: loop\n  name: root\nvariables:\n  v:\n    type: color\n");
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].0, "/variables/v/type");
    }

    #[test]
    fn tagged_values_are_checked_by_their_content() {
        assert_eq!(
            problems(&entry(
                "type: imagesearch\n      name: i\n      blur: !px 5"
            )),
            vec![]
        );
        let p = problems(&entry(
            "type: imagesearch\n      name: i\n      blur: !px 500",
        ));
        assert_eq!(p[0].0, "/root/subactions/0/blur");
    }

    #[test]
    fn stops_after_max_problems() {
        let many: String = (0..40).map(|i| format!("\n      k{i}: 1")).collect();
        let p = problems(&entry(&format!("type: wait{many}")));
        assert_eq!(p.len(), MAX_PROBLEMS);
    }

    fn program_problems(yaml: &str) -> Vec<(String, String)> {
        listed(report_program_entry_schema(
            &serde_yaml::from_str(yaml).unwrap(),
        ))
    }

    #[test]
    fn the_every_entity_fixture_passes() {
        let fixture = include_str!("../tests/fixtures/every_entity.yaml");
        assert_eq!(program_problems(fixture), vec![]);
    }

    #[test]
    fn reports_each_program_problem_at_its_path() {
        let cases = [
            ("bogus: 1", "/bogus", "unknown key \"bogus\""),
            (
                "coordinates: {big: {}}",
                "/coordinates/big",
                "expected a resolution such as 1920x1080",
            ),
            (
                "coordinates: {1920x1080: {points: {P: {x: 1}}}}",
                "/coordinates/1920x1080/points/P",
                "missing required key \"y\"",
            ),
            (
                "coordinates: {1920x1080: {points: {P: {monitor: 0, x: 1, y: 2}}}}",
                "/coordinates/1920x1080/points/P/monitor",
                "expected a whole number from 1",
            ),
            (
                "items: {Bag: {rows: 0}}",
                "/items/Bag/rows",
                "expected a whole number from 1",
            ),
            (
                "items: {Bag: {name: Bag}}",
                "/items/Bag/name",
                "unknown key \"name\"",
            ),
            (
                "atlases: {A: {members: [{enabled: false}]}}",
                "/atlases/A/members/0",
                "missing one of: point, searcharea",
            ),
            (
                "atlases: {A: {members: [{point: P, searcharea: S}]}}",
                "/atlases/A/members/0",
                "only one of: point, searcharea",
            ),
            (
                "overlaybuttons: {M: {bordercolor: nope}}",
                "/overlaybuttons/M/bordercolor",
                "expected a colour",
            ),
            (
                "overlaybuttons: {M: {bgalpha: 300}}",
                "/overlaybuttons/M/bgalpha",
                "must be between 0 and 255",
            ),
            (
                "overlaybuttons: {M: {blur: 3}}",
                "/overlaybuttons/M",
                "missing required key \"showwhenfound\"",
            ),
        ];
        for (yaml, path, message) in cases {
            assert_eq!(
                program_problems(yaml),
                vec![(path.to_string(), message.to_string())],
                "{yaml}"
            );
        }
    }
}
