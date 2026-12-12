//! Checks a parsed macro document against the `sqyre_next_domain` field tables: allowed and required keys, value shapes, enum values and
//! number ranges. Each action is checked against its own `type`, so a
//! problem is reported at its exact path (`/root/subactions/0/blur`).

use serde_yaml::Value;
use sqyre_next_domain::{ActionFlags, ActionType, FieldKind, FieldSpec, Fields, Macro};

/// Stop collecting after this many problems; the first ones are what matter.
const MAX_PROBLEMS: usize = 32;

/// One problem: a `/`-separated path into the document and what is wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WireProblem {
    pub path: String,
    pub message: String,
}

/// Every problem in `doc` (capped at [`MAX_PROBLEMS`]), in document order.
pub(crate) fn check_macro_document(doc: &Value) -> Vec<WireProblem> {
    let mut c = Checker::default();
    c.object(doc, &[<Macro as Fields>::FIELDS], "", false);
    c.problems
}

#[derive(Default)]
struct Checker {
    problems: Vec<WireProblem>,
}

impl Checker {
    fn report(&mut self, path: &str, message: impl Into<String>) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(WireProblem {
                path: if path.is_empty() {
                    "/".into()
                } else {
                    path.into()
                },
                message: message.into(),
            });
        }
    }

    /// A mapping whose keys come from `field_sets`; `action_type` also allows
    /// the `type` key, which [`Self::action`] has already matched.
    fn object(
        &mut self,
        value: &Value,
        field_sets: &[&[FieldSpec]],
        path: &str,
        action_type: bool,
    ) {
        let value = untagged(value);
        let Some(map) = value.as_mapping() else {
            self.report(path, "expected a mapping");
            return;
        };
        let fields = || field_sets.iter().flat_map(|set| set.iter());
        for (key, v) in map {
            let Some(key) = key.as_str() else {
                self.report(path, "keys must be text");
                continue;
            };
            let at = format!("{path}/{key}");
            if action_type && key == "type" {
                continue;
            }
            match fields().find_map(|f| written_as(f, key)) {
                Some(f) => self.field(v, f, &at),
                None => self.report(&at, format!("unknown key \"{key}\"")),
            }
        }
        for f in fields() {
            self.presence(map, f, path);
        }
    }

    /// Reports `f` missing from `map` when it must be there, and a
    /// [`FieldKind::OneOf`] written more than once. A [`FieldKind::Toggle`]
    /// that is on checks its own fields the same way.
    fn presence(&mut self, map: &serde_yaml::Mapping, f: &FieldSpec, path: &str) {
        let keys = f.wire_keys();
        let written = keys.iter().filter(|k| map.contains_key(**k)).count();
        match f.kind {
            FieldKind::OneOf(_) => match written {
                0 if f.required => {
                    self.report(path, format!("missing one of: {}", keys.join(", ")))
                }
                2.. => self.report(path, format!("only one of: {}", keys.join(", "))),
                _ => {}
            },
            FieldKind::Toggle(fields) if written > 0 => {
                for inner in fields {
                    self.presence(map, inner, path);
                }
            }
            _ if f.required && written == 0 => {
                self.report(path, format!("missing required key \"{}\"", f.key))
            }
            _ => {}
        }
    }

    fn action(&mut self, value: &Value, path: &str) {
        let value = untagged(value);
        let Some(map) = value.as_mapping() else {
            self.report(path, "expected an action mapping");
            return;
        };
        let Some(ty) = map.get("type") else {
            self.report(path, "missing required key \"type\"");
            return;
        };
        let Some(ty) = ty.as_str() else {
            self.report(&format!("{path}/type"), "expected a string");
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
                format!("unknown action type \"{ty}\""),
            ),
        }
    }

    fn field(&mut self, v: &Value, f: &FieldSpec, path: &str) {
        let v = untagged(v);
        match f.kind {
            FieldKind::Text | FieldKind::Ref(_) | FieldKind::Output(_) | FieldKind::Key => {
                self.expect(v.is_string(), path, "expected a string")
            }
            FieldKind::Bool => self.expect(v.is_bool(), path, "expected true or false"),
            FieldKind::Number => self.expect(v.is_number(), path, "expected a number"),
            FieldKind::Bounded(b) => match v.as_f64() {
                Some(n) if b.contains(n) => {}
                Some(_) => self.report(path, format!("must be between {} and {}", b.min, b.max)),
                None => self.report(path, "expected a number"),
            },
            FieldKind::Value | FieldKind::NumberExpr => self.expect(
                v.is_null() || v.is_bool() || v.is_number() || v.is_string(),
                path,
                "expected a number, text, true/false or nothing",
            ),
            FieldKind::Count => self.expect(
                v.is_null() || v.is_number() || v.is_string(),
                path,
                "expected a count",
            ),
            FieldKind::Color => self.expect(v.is_string(), path, "expected a colour"),
            FieldKind::Coord(_) => {
                self.expect(v.is_string() || v.is_null(), path, "expected a reference")
            }
            FieldKind::Tags | FieldKind::TagFilters | FieldKind::Refs(_) | FieldKind::Keys => {
                for (i, item) in self.items(v, path) {
                    self.expect(
                        item.is_string(),
                        &format!("{path}/{i}"),
                        "expected a string",
                    );
                }
            }
            FieldKind::Enum(values) => match v.as_str() {
                Some(s) if values.contains(&s) => {}
                _ => self.report(path, format!("expected one of: {}", values.join(", "))),
            },
            FieldKind::Action => self.action(v, path),
            FieldKind::Rows(rows) => {
                for (i, item) in self.items(v, path) {
                    self.object(item, &[rows], &format!("{path}/{i}"), false);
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
            self.report(path, "expected a list");
        }
        seq.into_iter().flatten().enumerate()
    }

    fn expect(&mut self, ok: bool, path: &str, message: &str) {
        if !ok {
            self.report(path, message);
        }
    }
}

/// The spec a mapping key `key` is checked against, when `f` is written
/// under it: `f` itself, or a field of a [`FieldKind::OneOf`] or
/// [`FieldKind::Toggle`].
fn written_as<'f>(f: &'f FieldSpec, key: &str) -> Option<&'f FieldSpec> {
    match f.kind {
        FieldKind::OneOf(fields) | FieldKind::Toggle(fields) => {
            fields.iter().find_map(|inner| written_as(inner, key))
        }
        _ => (f.key == key).then_some(f),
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

    fn problems(yaml: &str) -> Vec<WireProblem> {
        check_macro_document(&serde_yaml::from_str(yaml).unwrap())
    }

    fn doc(action: &str) -> String {
        format!("name: n\nroot:\n  type: loop\n  name: root\n  subactions:\n    - {action}\n")
    }

    #[test]
    fn minimal_macro_passes() {
        assert_eq!(problems(&doc("type: wait")), vec![]);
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
                "expected true or false",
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
            let p = problems(&doc(action));
            assert_eq!(
                p,
                vec![WireProblem {
                    path: path.into(),
                    message: message.into()
                }],
                "{action}"
            );
        }
    }

    #[test]
    fn checks_the_macro_document_itself() {
        let p = problems("root:\n  type: loop\n  name: root\nextra: 1\n");
        assert_eq!(
            p,
            vec![
                WireProblem {
                    path: "/extra".into(),
                    message: "unknown key \"extra\"".into()
                },
                WireProblem {
                    path: "/".into(),
                    message: "missing required key \"name\"".into()
                },
            ]
        );
        let p = problems("name: n\nroot: 3\n");
        assert_eq!(p[0].path, "/root");
    }

    #[test]
    fn variable_type_is_checked_not_mistaken_for_an_action_type() {
        let p = problems("name: n\nroot:\n  type: loop\n  name: root\nvariables:\n  - name: v\n    type: color\n");
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].path, "/variables/0/type");
    }

    #[test]
    fn tagged_values_are_checked_by_their_content() {
        assert_eq!(
            problems(&doc("type: imagesearch\n      name: i\n      blur: !px 5")),
            vec![]
        );
        let p = problems(&doc(
            "type: imagesearch\n      name: i\n      blur: !px 500",
        ));
        assert_eq!(p[0].path, "/root/subactions/0/blur");
    }

    #[test]
    fn stops_after_max_problems() {
        let many: String = (0..40).map(|i| format!("\n      k{i}: 1")).collect();
        let p = problems(&doc(&format!("type: wait{many}")));
        assert_eq!(p.len(), MAX_PROBLEMS);
    }
}
