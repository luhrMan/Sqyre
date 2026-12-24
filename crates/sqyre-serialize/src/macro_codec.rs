//! Macro ↔ YAML. A macro in `db.yaml` is an entry under its name, which is
//! its key; a macro document on its own (the YAML Builder, an import)
//! writes the name under `name`, beside the macro's own keys.

use crate::{check_yaml_nesting_depth, Result, SerializeError};
use serde_yaml::{Mapping, Value};
use sqyre_domain::Loop;
use sqyre_domain::{kind, Action, ActionKind, EntityName, Macro};

/// The key a macro document writes its macro's name under.
pub(crate) const NAME: &str = "name";

/// Decode a macro from its entry: its keys, without its name.
pub fn decode_macro_from_map(data: &Value) -> Result<Macro> {
    check_yaml_nesting_depth(data)?;
    if !data.is_mapping() {
        return Err(SerializeError::Message("expected mapping for macro"));
    }
    let mut macro_: Macro = serde_yaml::from_value(data.clone())?;
    // The macro root loop runs its children once, whatever the file says.
    if let ActionKind::Loop(Loop { name, count, .. }) = &mut macro_.root.kind {
        if name == "root" {
            *count = Some(sqyre_domain::Count::Times(1));
        }
    }
    if !matches!(macro_.root.kind, ActionKind::Loop(_)) {
        return Err(SerializeError::RootNotALoop);
    }
    macro_.init_runtime_variables();
    Ok(macro_)
}

/// Encode a macro to its entry (lowercase keys), without its name.
pub fn encode_macro_to_map(macro_: &Macro) -> Result<Mapping> {
    match serde_yaml::to_value(macro_)? {
        Value::Mapping(m) => Ok(m),
        got => Err(SerializeError::NotAMapping { got }),
    }
}

/// Reject absurdly large single-macro YAML documents before parsing.
pub const MAX_MACRO_YAML_BYTES: usize = 4 * 1024 * 1024;

/// Parse pasted or typed YAML, once it is known safe to.
fn parse_guarded(yaml: &str) -> Result<Value> {
    if yaml.len() > MAX_MACRO_YAML_BYTES {
        return Err(SerializeError::TooLarge {
            what: "macro",
            len: yaml.len(),
            max: MAX_MACRO_YAML_BYTES,
        });
    }
    crate::check_yaml_safety(yaml)?;
    Ok(serde_yaml::from_str(yaml)?)
}

/// `actions` as text, for the clipboard: a list of them, without their
/// identities.
pub fn encode_actions(actions: &[&Action]) -> Result<String> {
    Ok(serde_yaml::to_string(actions)?)
}

/// Actions from text: a list of them, or one alone. Each gets an identity
/// of its own.
pub fn decode_actions(yaml: &str) -> Result<Vec<Action>> {
    let value = match parse_guarded(yaml)? {
        one @ Value::Mapping(_) => Value::Sequence(vec![one]),
        value => value,
    };
    check_yaml_nesting_depth(&value)?;
    Ok(serde_yaml::from_value(value)?)
}

/// A macro document: the macro's name and the macro.
pub fn decode_macro_document(yaml: &str) -> Result<(EntityName<kind::Macro>, Macro)> {
    let value = parse_guarded(yaml)?;
    let Value::Mapping(mut map) = value else {
        return Err(SerializeError::NotAMapping { got: value });
    };
    let Some(Value::String(name)) = map.remove(NAME) else {
        return Err(SerializeError::NoName);
    };
    Ok((
        EntityName::new(name),
        decode_macro_from_map(&Value::Mapping(map))?,
    ))
}

/// `macro_` as a document named `name`, the name first.
pub fn encode_macro_document(name: &EntityName<kind::Macro>, macro_: &Macro) -> Result<String> {
    let mut doc = Mapping::new();
    doc.insert(NAME.into(), name.as_str().into());
    doc.extend(encode_macro_to_map(macro_)?);
    Ok(serde_yaml::to_string(&doc)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sqyre_domain::Millis;
    use sqyre_domain::Move;
    use sqyre_domain::{MouseButton, Press, PressInput, PressState, ScalarValue};

    #[test]
    fn roundtrip_wait_and_press() {
        let mut m = Macro::new(10, vec![sqyre_domain::Key::F1]);
        m.root = sqyre_domain::root_loop(vec![
            Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(5)))),
            Action::new(ActionKind::Press(Press::new(
                PressInput::Button(MouseButton::Left),
                PressState::Down,
            ))),
        ]);
        let map = encode_macro_to_map(&m).unwrap();
        let restored = decode_macro_from_map(&Value::Mapping(map)).unwrap();
        assert_eq!(restored.meta.global_delay, 10);
        assert_eq!(restored.root.children().len(), 2);
    }

    #[test]
    fn copied_actions_come_back_as_new_ones() {
        let inside = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(5))));
        let actions = [sqyre_domain::root_loop(vec![inside.clone()]), inside];
        let text = encode_actions(&actions.each_ref()).unwrap();
        let back = decode_actions(&text).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].children().len(), 1);
        assert_ne!(back[1].id, actions[1].id);
        assert_eq!(
            encode_actions(&back.iter().collect::<Vec<_>>()).unwrap(),
            text
        );
        assert_eq!(decode_actions("type: wait\ntime: 5\n").unwrap().len(), 1);
        for not_actions in ["hello", "- hello", "a: &x [1]\nb: *x\n"] {
            assert!(decode_actions(not_actions).is_err(), "{not_actions:?}");
        }
    }

    #[test]
    fn decode_fixture_macro_shape() {
        let yaml = r#"
name: wait-var
globaldelay: 0
keyboarddelay: 25
mousedelay: 25
hotkey: []
variables:
  delay:
    type: number
    initialvalue: "3"
root:
  type: loop
  name: root
  count: 1
  subactions:
    - type: wait
      time: "{delay}"
    - type: loopjump
      mode: break
"#;
        let (name, m) = decode_macro_document(yaml).unwrap();
        assert_eq!(name.as_str(), "wait-var");
        assert_eq!(m.variable_decls.len(), 1);
        assert_eq!(m.root.children().len(), 2);
    }

    #[test]
    fn rejects_yaml_aliases_and_oversized_input() {
        let err = decode_macro_document("a: &x [1]\nb: *x\n")
            .unwrap_err()
            .to_string();
        assert!(err.contains("aliases"), "{err}");

        let big = format!("name: {}\n", "x".repeat(MAX_MACRO_YAML_BYTES));
        let err = decode_macro_document(&big).unwrap_err().to_string();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn rejects_non_loop_root() {
        let yaml = r#"
name: bad-root
globaldelay: 0
keyboarddelay: 0
mousedelay: 0
hotkey: []
root:
  type: wait
  time: 1
"#;
        let err = decode_macro_document(yaml).unwrap_err().to_string();
        assert!(err.contains("root must be a loop"), "{err}");
    }

    #[test]
    fn root_loop_runs_once_whatever_the_file_says() {
        let yaml = "name: r\nroot:\n  type: loop\n  name: root\n  count: 5\n";
        let (_, m) = decode_macro_document(yaml).unwrap();
        assert!(matches!(
            m.root.kind,
            ActionKind::Loop(Loop {
                count: Some(sqyre_domain::Count::Times(1)),
                ..
            })
        ));
    }

    /// Decode keeps numbers as written; range problems are reported by
    /// `sqyre-validate`, never silently fixed here.
    #[test]
    fn decode_keeps_out_of_range_values_as_written() {
        let yaml = r#"
name: raw
root:
  type: loop
  name: root
  subactions:
  - type: imagesearch
    name: img
    matchscalepercent: 5
  - type: ocr
    blur: 0
  - type: findpixel
    colortolerance: 150
  - type: move
    smoothlow: 0.4
"#;
        let (_, m) = decode_macro_document(yaml).unwrap();
        let kids = m.root.children();
        assert!(
            matches!(&kids[0].kind, ActionKind::ImageSearch(d) if d.match_scale_percent.0 == 5)
        );
        assert!(matches!(&kids[1].kind, ActionKind::Ocr(d) if d.blur == 0));
        assert!(matches!(&kids[2].kind, ActionKind::FindPixel(d) if d.color_tolerance.0 == 150));
        assert!(matches!(
            &kids[3].kind,
            ActionKind::Move(Move { smooth: false, smooth_low, .. }) if (*smooth_low - 0.4).abs() < f64::EPSILON
        ));
    }

    #[test]
    fn rejects_unknown_action_type() {
        let yaml = r#"
name: bad
globaldelay: 0
keyboarddelay: 0
mousedelay: 0
hotkey: []
root:
  type: loop
  name: root
  count: 1
  subactions:
    - type: notarealaction
      time: 1
"#;
        let err = decode_macro_document(yaml).unwrap_err().to_string();
        assert!(
            err.contains("unknown variant `notarealaction`") && err.contains("`wait`"),
            "{err}"
        );
    }

    #[test]
    fn rejects_non_mapping_macro_and_typeless_root() {
        let err = decode_macro_from_map(&Value::Sequence(vec![]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("expected mapping for macro"), "{err}");

        let mut m = Mapping::new();
        m.insert(Value::String("name".into()), Value::String("x".into()));
        m.insert(
            Value::String("root".into()),
            Value::String("not-a-mapping".into()),
        );
        let err = decode_macro_from_map(&Value::Mapping(m))
            .unwrap_err()
            .to_string();
        assert!(err.contains("expected struct Action"), "{err}");

        let mut root = Mapping::new();
        root.insert(Value::String("name".into()), Value::String("root".into()));
        let mut m = Mapping::new();
        m.insert(Value::String("name".into()), Value::String("x".into()));
        m.insert(Value::String("root".into()), Value::Mapping(root));
        let err = decode_macro_from_map(&Value::Mapping(m))
            .unwrap_err()
            .to_string();
        assert!(err.contains("missing field `type`"), "{err}");
    }

    #[test]
    fn rejects_deeply_nested_subactions_in_macro() {
        use crate::MAX_YAML_NESTING_DEPTH;

        fn nested_loop(depth: usize) -> Mapping {
            let mut m = Mapping::new();
            m.insert(Value::String("type".into()), Value::String("loop".into()));
            m.insert(Value::String("name".into()), Value::String("l".into()));
            m.insert(Value::String("count".into()), Value::Number(1.into()));
            let child = if depth > 0 {
                Value::Mapping(nested_loop(depth - 1))
            } else {
                Value::Sequence(vec![])
            };
            m.insert(
                Value::String("subactions".into()),
                if depth > 0 {
                    Value::Sequence(vec![child])
                } else {
                    Value::Sequence(vec![])
                },
            );
            m
        }
        let mut root = nested_loop(MAX_YAML_NESTING_DEPTH + 10);
        root.insert(Value::String("name".into()), Value::String("root".into()));

        let mut macro_map = Mapping::new();
        macro_map.insert(Value::String("name".into()), Value::String("bad".into()));
        macro_map.insert(Value::String("globaldelay".into()), Value::Number(0.into()));
        macro_map.insert(
            Value::String("keyboarddelay".into()),
            Value::Number(0.into()),
        );
        macro_map.insert(Value::String("mousedelay".into()), Value::Number(0.into()));
        macro_map.insert(Value::String("hotkey".into()), Value::Sequence(vec![]));
        macro_map.insert(Value::String("variables".into()), Value::Sequence(vec![]));
        macro_map.insert(Value::String("root".into()), Value::Mapping(root));

        let err = decode_macro_from_map(&Value::Mapping(macro_map))
            .unwrap_err()
            .to_string();
        assert!(err.contains("nesting too deep"), "{err}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        #[test]
        fn yaml_roundtrip_preserves_wait_and_loop_kinds(
            name in "[a-zA-Z][a-zA-Z0-9_ ]{0,24}",
            wait_ms in 0i64..10_000,
            loop_count in 1u32..20,
        ) {
            let name = EntityName::new(name);
            prop_assume!(!name.key().is_empty());
            let mut m = Macro::new(0, vec![]);
            m.root = sqyre_domain::root_loop(vec![
                Action::new( ActionKind::timed_wait(Millis(ScalarValue::Int(wait_ms)))),
                Action::new( ActionKind::Loop(Loop {
                        name: "inner".into(),
                        count: Some(sqyre_domain::Count::Times(loop_count)),
                        condition: None,
                        subactions: vec![Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))))],
                    })),
            ]);
            let yaml = encode_macro_document(&name, &m).expect("encode yaml");
            let (restored_name, restored) = decode_macro_document(&yaml).expect("decode yaml");
            prop_assert_eq!(restored_name.as_str(), name.as_str());
            prop_assert_eq!(&restored.root.children()[0].kind, &m.root.children()[0].kind);
            match (
                &restored.root.children()[1].kind,
                &m.root.children()[1].kind,
            ) {
                (
                    ActionKind::Loop(Loop {
                        name: n1,
                        count: c1,
                        condition: k1,
                        subactions: s1,
                    }),
                    ActionKind::Loop(Loop {
                        name: n2,
                        count: c2,
                        condition: k2,
                        subactions: s2,
                    }),
                ) => {
                    prop_assert_eq!(n1, n2);
                    prop_assert_eq!(c1, c2);
                    prop_assert_eq!(k1, k2);
                    prop_assert_eq!(s1.len(), s2.len());
                    prop_assert_eq!(&s1[0].kind, &s2[0].kind);
                }
                (other, _) => prop_assert!(false, "expected Loop, got {other:?}"),
            }
        }
    }
}
