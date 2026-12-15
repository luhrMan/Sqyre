//! Encode/decode a single action (and subtree) to/from YAML mappings.

use crate::{check_yaml_nesting_depth, Result, SerializeError};
use serde_yaml::{Mapping, Value};
use sqyre_next_domain::Action;

/// Encode an action (and subtree) to a YAML mapping.
pub fn action_to_map(action: &Action) -> Result<Mapping> {
    value_as_mapping(serde_yaml::to_value(action)?)
}

/// Decode an action from a YAML mapping. Each action decoded is a new one,
/// with a new identity.
pub fn action_from_map(raw: &Mapping) -> Result<Action> {
    let type_name = raw
        .get(Value::String("type".into()))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if type_name.is_empty() {
        return Err(SerializeError::Message("missing field \"type\""));
    }
    let value = Value::Mapping(raw.clone());
    check_yaml_nesting_depth(&value)?;
    Ok(serde_yaml::from_value(value)?)
}

fn value_as_mapping(v: Value) -> Result<Mapping> {
    match v {
        Value::Mapping(m) => Ok(m),
        got => Err(SerializeError::NotAMapping { got }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sqyre_next_domain::Conditional;
    use sqyre_next_domain::FocusWindow;
    use sqyre_next_domain::Millis;
    use sqyre_next_domain::NavigateKey;
    use sqyre_next_domain::{
        ActionKind, CoordRef, CoordinateOutputs, DetectionBranch, NavigateSelect, ScalarValue,
    };

    #[test]
    fn disabled_and_hidden_else_roundtrip() {
        let mut action = Action::new(ActionKind::Conditional(Conditional {
            name: String::new(),
            condition: sqyre_next_domain::Condition::default(),
            subactions: Vec::new(),
            else_actions: vec![Action::new(ActionKind::timed_wait(Millis(
                ScalarValue::Int(5),
            )))],
        }));
        action.flags.disabled = true;
        action.flags.else_enabled = Some(false);
        let encoded = action_to_map(&action).unwrap();
        assert!(encoded.get(Value::String("disabled".into())).is_some());
        assert!(encoded.get(Value::String("elseenabled".into())).is_some());
        let decoded = action_from_map(&encoded).unwrap();
        assert!(decoded.flags.disabled);
        assert_eq!(decoded.flags.else_enabled, Some(false));
        assert!(!decoded.else_folder_visible());
        assert_eq!(decoded.else_children().unwrap().len(), 1);

        let plain = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
        let plain_map = action_to_map(&plain).unwrap();
        assert!(plain_map.get(Value::String("disabled".into())).is_none());
        assert!(plain_map.get(Value::String("elseenabled".into())).is_none());
    }

    #[test]
    fn each_decode_is_a_new_action() {
        let mut m = Mapping::new();
        m.insert(Value::String("type".into()), Value::String("wait".into()));
        m.insert(Value::String("time".into()), Value::Number(1.into()));
        assert_ne!(
            action_from_map(&m).unwrap().id,
            action_from_map(&m).unwrap().id
        );
    }

    #[test]
    fn value_as_mapping_rejects_non_mapping() {
        let err = value_as_mapping(Value::Null).unwrap_err().to_string();
        assert!(err.contains("expected mapping"), "{err}");
    }

    #[test]
    fn navigate_select_with_key_branch_roundtrips() {
        let kid = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
        let branch = Action::new(ActionKind::NavigateKey(NavigateKey {
            name: "Inspect".into(),
            chord: vec![sqyre_next_domain::Key::I],
            exit: true,
            subactions: vec![kid],
        }));
        let nav = Action::new(ActionKind::NavigateSelect(Box::new(NavigateSelect {
            program: "P".into(),
            atlas: "inventory".into(),
            chords: sqyre_next_domain::NavChords {
                up: vec![sqyre_next_domain::Key::Up],
                down: vec![sqyre_next_domain::Key::Down],
                left: vec![],
                right: vec![],
                select: vec![sqyre_next_domain::Key::Enter],
                back: vec![sqyre_next_domain::Key::Esc],
            },
            options: sqyre_next_domain::NavOptions {
                wrap_edges: true,
                move_cursor_with_nav: true,
                smooth: false,
                hold_repeat: true,
            },
            select: sqyre_next_domain::Press::default(),
            inputs: sqyre_next_domain::NavInputs::default(),
            outputs: sqyre_next_domain::NavOutputs {
                output_ref: "ref".into(),
                output_atlas: Default::default(),
                output_row: "r".into(),
                output_col: "c".into(),
                output_collection: Default::default(),
            },
            subactions: vec![branch],
        })));
        let m = action_to_map(&nav).unwrap();
        let restored = action_from_map(&m).unwrap();
        assert!(restored.is_branch());
        match &restored.kind {
            ActionKind::NavigateSelect(data) => {
                assert_eq!(data.program.as_str(), "P");
                assert!(data.options.wrap_edges);
                assert!(data.options.hold_repeat);
                assert_eq!(data.subactions.len(), 1);
                match &data.subactions[0].kind {
                    ActionKind::NavigateKey(NavigateKey {
                        name,
                        chord,
                        exit,
                        subactions: kids,
                    }) => {
                        assert_eq!(name, "Inspect");
                        assert_eq!(chord, &vec![sqyre_next_domain::Key::I]);
                        assert!(*exit);
                        assert_eq!(kids.len(), 1);
                    }
                    other => panic!("expected NavigateKey, got {other:?}"),
                }
            }
            other => panic!("expected NavigateSelect, got {other:?}"),
        }
    }

    /// The action as written: its identities are never saved, so two
    /// decodes of one action compare equal here.
    fn kind_ignoring_ids(a: Action) -> Mapping {
        action_to_map(&a).unwrap()
    }

    #[test]
    fn blank_action_kinds_roundtrip_encode_decode() {
        use sqyre_next_domain::{action_type_table, ACTION_KIND_COUNT};
        let table = action_type_table();
        assert_eq!(
            table.len(),
            ACTION_KIND_COUNT,
            "bump ACTION_KIND_COUNT when adding a kind"
        );
        for tmpl in table {
            let action = Action::blank(tmpl.action_type);
            assert_eq!(action.action_type(), tmpl.action_type);
            let encoded = action_to_map(&action).unwrap();
            let decoded = action_from_map(&encoded).unwrap();
            assert_eq!(
                decoded.action_type(),
                tmpl.action_type,
                "type mismatch for {:?}",
                tmpl.action_type
            );
            let reencoded = action_to_map(&decoded).unwrap();
            let redecoded = action_from_map(&reencoded).unwrap();
            assert_eq!(
                kind_ignoring_ids(decoded),
                kind_ignoring_ids(redecoded),
                "encode/decode not idempotent for {:?}",
                tmpl.action_type
            );
        }
    }

    #[test]
    fn decode_rejects_missing_type() {
        let mut m = Mapping::new();
        m.insert(Value::String("name".into()), Value::String("x".into()));
        let err = action_from_map(&m).unwrap_err();
        assert!(err.to_string().contains("type"), "{err}");
    }

    #[test]
    fn decode_rejects_unknown_type() {
        let mut m = Mapping::new();
        m.insert(
            Value::String("type".into()),
            Value::String("notarealaction".into()),
        );
        let err = action_from_map(&m).unwrap_err();
        assert!(
            err.to_string().to_ascii_lowercase().contains("unknown")
                || err.to_string().contains("notarealaction"),
            "{err}"
        );
    }

    #[test]
    fn decode_rejects_deeply_nested_subactions() {
        use crate::MAX_YAML_NESTING_DEPTH;

        fn nested_loop(depth: usize) -> Mapping {
            let mut m = Mapping::new();
            m.insert(Value::String("type".into()), Value::String("loop".into()));
            m.insert(Value::String("name".into()), Value::String("l".into()));
            m.insert(Value::String("count".into()), Value::Number(1.into()));
            if depth > 0 {
                m.insert(
                    Value::String("subactions".into()),
                    Value::Sequence(vec![Value::Mapping(nested_loop(depth - 1))]),
                );
            } else {
                m.insert(Value::String("subactions".into()), Value::Sequence(vec![]));
            }
            m
        }
        let deeply_nested = nested_loop(MAX_YAML_NESTING_DEPTH + 10);
        let err = action_from_map(&deeply_nested).unwrap_err();
        assert!(err.to_string().contains("nesting too deep"), "{err}");
    }

    #[test]
    fn image_search_populated_fields_roundtrip() {
        use sqyre_next_domain::{MatchGrouping, MatchOrder, RepeatMode, WaitTilFoundConfig};
        let action = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                name: "find sword".into(),
                targets: vec![
                    sqyre_next_domain::ItemRef::parse("Game~Sword"),
                    sqyre_next_domain::ItemRef::parse("Game~Shield"),
                ],
                tolerance: 0.87,
                blur: 3,
                detection: DetectionBranch {
                    search_area: CoordRef::area("Game", "Arena"),
                    wait: WaitTilFoundConfig {
                        repeat_mode: RepeatMode::WaitUntilFound,
                        wait_til_found_seconds: sqyre_next_domain::Seconds(Some(1.5)),
                        wait_til_found_interval_ms: sqyre_next_domain::Millis(
                            std::num::NonZeroU32::new(100),
                        ),
                        max_iterations: None,
                    },
                    coords: CoordinateOutputs {
                        output_x_variable: "sx".into(),
                        output_y_variable: "sy".into(),
                    },
                    order: MatchOrder {
                        grouping: MatchGrouping::Row,
                        horizontal: sqyre_next_domain::HorizontalOrder::RightToLeft,
                        vertical: sqyre_next_domain::VerticalOrder::BottomToTop,
                    },
                    subactions: vec![Action::new(ActionKind::timed_wait(Millis(
                        ScalarValue::Int(1),
                    )))],
                    else_actions: vec![Action::new(ActionKind::timed_wait(Millis(
                        ScalarValue::Int(2),
                    )))],
                },
                ..Default::default()
            },
        )));
        let map = action_to_map(&action).unwrap();
        assert!(
            !map.contains_key(Value::String("detection".into())),
            "detection must be flattened"
        );
        assert_eq!(
            map.get(Value::String("repeatmode".into()))
                .and_then(|v| v.as_str()),
            Some("waituntilfound")
        );
        let restored = action_from_map(&map).unwrap();
        assert_eq!(kind_ignoring_ids(restored), kind_ignoring_ids(action));
    }

    #[test]
    fn while_found_preserves_max_iterations() {
        use sqyre_next_domain::{RepeatMode, WaitTilFoundConfig};
        let action = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                name: "x".into(),
                targets: vec![sqyre_next_domain::ItemRef::parse("t")],
                blur: 5,
                detection: DetectionBranch {
                    wait: WaitTilFoundConfig {
                        repeat_mode: RepeatMode::RepeatWhileFound,
                        max_iterations: std::num::NonZeroU32::new(42),
                        ..Default::default()
                    },
                    coords: CoordinateOutputs::default(),
                    ..Default::default()
                },
                ..Default::default()
            },
        )));
        let map = action_to_map(&action).unwrap();
        let restored = action_from_map(&map).unwrap();
        match restored.kind {
            ActionKind::ImageSearch(d) => {
                assert_eq!(
                    d.detection.wait.max_iterations,
                    std::num::NonZeroU32::new(42)
                );
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    #[test]
    fn image_search_targets_roundtrip() {
        let yaml = r#"
type: imagesearch
name: find
targets: [Game~Sword]
searcharea: Game~Arena
tolerance: 0.5
blur: 5
"#;
        let value: Value = serde_yaml::from_str(yaml).unwrap();
        let map = value.as_mapping().unwrap();
        let action = action_from_map(map).unwrap();
        match action.kind {
            ActionKind::ImageSearch(d) => {
                assert_eq!(
                    d.targets,
                    vec![sqyre_next_domain::ItemRef::item("Game", "Sword")]
                );
                assert_eq!(d.detection.search_area.to_wire(), "Game~Arena");
                assert_eq!(d.sort_by, sqyre_next_domain::ItemSortBy::Name);
                assert_eq!(d.sort_then, sqyre_next_domain::ItemSortThen::NameAsc);
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    /// No interval or limit is a stand-in 0 (waiting-actions.md): a
    /// saved 0 interval or 0 max-iterations does not load, while the
    /// same keys at 5 do.
    #[test]
    fn a_saved_zero_interval_or_max_iterations_does_not_load() {
        for key in ["waittilfoundintervalms", "maxiterations"] {
            let yaml =
                format!("type: imagesearch\nname: find\nrepeatmode: repeatuntilfound\n{key}: 5\n");
            let value: Value = serde_yaml::from_str(&yaml).unwrap();
            action_from_map(value.as_mapping().unwrap())
                .unwrap_or_else(|e| panic!("{key}: 5 loads: {e}"));

            let yaml =
                format!("type: imagesearch\nname: find\nrepeatmode: repeatuntilfound\n{key}: 0\n");
            let value: Value = serde_yaml::from_str(&yaml).unwrap();
            let err = action_from_map(value.as_mapping().unwrap()).unwrap_err();
            assert!(
                err.to_string().contains("nonzero") || err.to_string().contains(key),
                "{key}: 0 refused because: {err}"
            );
        }
    }

    #[test]
    fn image_search_sorting_and_tag_priority_roundtrip() {
        let yaml = r#"
type: imagesearch
name: find
targets: [Game~Sword, Game~Shield]
searcharea: Game~Arena
sortby: tags
sortthen: name_asc
tagpriority: [rare, heal]
"#;
        let value: Value = serde_yaml::from_str(yaml).unwrap();
        let map = value.as_mapping().unwrap();
        let action = action_from_map(map).unwrap();
        match &action.kind {
            ActionKind::ImageSearch(d) => {
                let (sort_by, sort_then, tag_priority) =
                    (&d.sort_by, &d.sort_then, &d.tag_priority);
                assert_eq!(*sort_by, sqyre_next_domain::ItemSortBy::Tags);
                assert_eq!(*sort_then, sqyre_next_domain::ItemSortThen::NameAsc);
                let spelled: Vec<&str> = tag_priority.iter().map(|t| t.as_str()).collect();
                assert_eq!(spelled, ["rare", "heal"]);
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        let map = action_to_map(&action).unwrap();
        assert_eq!(
            map.get(Value::String("sortby".into()))
                .and_then(|v| v.as_str()),
            Some("tags")
        );
        let restored = action_from_map(&map).unwrap();
        match restored.kind {
            ActionKind::ImageSearch(d) => {
                assert_eq!(d.sort_by, sqyre_next_domain::ItemSortBy::Tags);
                assert_eq!(d.sort_then, sqyre_next_domain::ItemSortThen::NameAsc);
                let spelled: Vec<&str> = d.tag_priority.iter().map(|t| t.as_str()).collect();
                assert_eq!(spelled, ["rare", "heal"]);
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    #[test]
    fn image_search_target_tags_roundtrip() {
        let yaml = r#"
type: imagesearch
name: find
targettags: ["+weapon", "-holy", heal]
searcharea: Game~Arena
"#;
        let value: Value = serde_yaml::from_str(yaml).unwrap();
        let map = value.as_mapping().unwrap();
        let action = action_from_map(map).unwrap();
        match &action.kind {
            ActionKind::ImageSearch(d) => {
                assert!(d.targets.is_empty());
                let spelled: Vec<&str> = d.target_tags.iter().map(|t| t.as_str()).collect();
                assert_eq!(spelled, ["+weapon", "-holy", "heal"]);
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        let map = action_to_map(&action).unwrap();
        let tags = map
            .get(Value::String("targettags".into()))
            .and_then(|v| v.as_sequence())
            .expect("targettags serialized");
        assert_eq!(
            tags.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>(),
            vec!["+weapon", "-holy", "heal"]
        );
        let restored = action_from_map(&map).unwrap();
        match restored.kind {
            ActionKind::ImageSearch(d) => {
                let spelled: Vec<&str> = d.target_tags.iter().map(|t| t.as_str()).collect();
                assert_eq!(spelled, ["+weapon", "-holy", "heal"]);
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    #[test]
    fn focus_window_previous_roundtrip() {
        let value: Value = serde_yaml::from_str("type: focuswindow\nprevious: true\n").unwrap();
        let action = action_from_map(value.as_mapping().unwrap()).unwrap();
        assert_eq!(
            action.kind,
            ActionKind::FocusWindow(FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: true,
            })
        );
        let map = action_to_map(&action).unwrap();
        assert_eq!(
            map.get(Value::String("previous".into()))
                .and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(action_from_map(&map).unwrap().kind, action.kind);

        let named = action_to_map(&sqyre_next_domain::Action::blank(
            sqyre_next_domain::ActionType::FocusWindow,
        ))
        .unwrap();
        assert!(named.get(Value::String("previous".into())).is_none());
    }

    #[test]
    fn image_search_wait_seconds_accepts_float_yaml() {
        let yaml = r#"
type: imagesearch
name: find
targets: [Game~Sword]
searcharea: Game~Arena
repeatmode: waituntilfound
waittilfoundseconds: 0.25
"#;
        let value: Value = serde_yaml::from_str(yaml).unwrap();
        let map = value.as_mapping().unwrap();
        let action = action_from_map(map).unwrap();
        match action.kind {
            ActionKind::ImageSearch(d) => {
                assert_eq!(d.detection.wait.wait_til_found_seconds.0, Some(0.25));
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn blank_templates_encode_decode_idempotent(idx in 0usize..64) {
            use sqyre_next_domain::action_type_table;
            let table = action_type_table();
            let tmpl = &table[idx % table.len()];
            let action = Action::blank(tmpl.action_type);
            let encoded = action_to_map(&action).expect("encode");
            let decoded = action_from_map(&encoded).expect("decode");
            prop_assert_eq!(decoded.action_type(), tmpl.action_type);
            let reencoded = action_to_map(&decoded).expect("re-encode");
            let redecoded = action_from_map(&reencoded).expect("re-decode");
            prop_assert_eq!(kind_ignoring_ids(decoded), kind_ignoring_ids(redecoded));
        }
    }
}
