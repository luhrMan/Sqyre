//! What an action and everything under it is written as, and what reads back,
//! through the clipboard's text.

use serde_yaml::Mapping;
use sqyre_domain::Action;
use sqyre_domain::Conditional;
use sqyre_domain::FocusWindow;
use sqyre_domain::Millis;
use sqyre_domain::NavigateKey;
use sqyre_domain::{
    ActionKind, CoordRef, CoordinateOutputs, DetectionBranch, NavigateSelect, ScalarValue,
};
use sqyre_serialize::{decode_actions, encode_actions, MAX_YAML_NESTING_DEPTH};

/// `action` as text.
fn text(action: &Action) -> String {
    encode_actions(&[action]).unwrap()
}

/// `action`'s keys as written.
fn written(action: &Action) -> Mapping {
    let [map]: [Mapping; 1] = serde_yaml::from_str(&text(action)).unwrap();
    map
}

/// The one action in `yaml`.
fn read(yaml: &str) -> Action {
    let mut actions = decode_actions(yaml).unwrap();
    assert_eq!(actions.len(), 1, "{yaml}");
    actions.remove(0)
}

#[test]
fn disabled_and_hidden_else_roundtrip() {
    let mut action = Action::new(ActionKind::Conditional(Conditional {
        name: String::new(),
        condition: sqyre_domain::Condition::default(),
        subactions: Vec::new(),
        else_actions: vec![Action::new(ActionKind::timed_wait(Millis(
            ScalarValue::Int(5),
        )))],
    }));
    action.flags.disabled = true;
    action.flags.else_enabled = Some(false);
    let encoded = written(&action);
    assert!(encoded.get("disabled").is_some());
    assert!(encoded.get("elseenabled").is_some());
    let decoded = read(&text(&action));
    assert!(decoded.flags.disabled);
    assert_eq!(decoded.flags.else_enabled, Some(false));
    assert!(!decoded.else_folder_visible());
    assert_eq!(decoded.else_children().unwrap().len(), 1);

    let plain = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
    let plain_map = written(&plain);
    assert!(plain_map.get("disabled").is_none());
    assert!(plain_map.get("elseenabled").is_none());
}

/// An identity is never written, so each read of one action is new.
#[test]
fn each_decode_is_a_new_action() {
    assert_ne!(
        read("type: wait\ntime: 1\n").id,
        read("type: wait\ntime: 1\n").id
    );
}

#[test]
fn text_that_is_no_action_is_refused() {
    for (yaml, says) in [
        ("name: x\n".to_string(), "missing field `type`"),
        ("type: notarealaction\n".to_string(), "notarealaction"),
        (
            nested_loops(MAX_YAML_NESTING_DEPTH + 10),
            "nesting too deep",
        ),
    ] {
        let err = decode_actions(&yaml).unwrap_err().to_string();
        assert!(err.contains(says), "{err}");
    }
}

/// A loop holding a loop, `depth` times over.
fn nested_loops(depth: usize) -> String {
    let open = "{ type: loop, name: l, subactions: [";
    format!("{}{}", open.repeat(depth), "] }".repeat(depth))
}

#[test]
fn navigate_select_with_key_branch_roundtrips() {
    let kid = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
    let branch = Action::new(ActionKind::NavigateKey(NavigateKey {
        name: "Inspect".into(),
        chord: vec![sqyre_domain::Key::I],
        exit: true,
        subactions: vec![kid],
    }));
    let nav = Action::new(ActionKind::NavigateSelect(Box::new(NavigateSelect {
        program: "P".into(),
        atlas: "inventory".into(),
        chords: sqyre_domain::NavChords {
            up: vec![sqyre_domain::Key::Up],
            down: vec![sqyre_domain::Key::Down],
            left: vec![],
            right: vec![],
            select: vec![sqyre_domain::Key::Enter],
            back: vec![sqyre_domain::Key::Esc],
        },
        options: sqyre_domain::NavOptions {
            wrap_edges: true,
            move_cursor_with_nav: true,
            smooth: false,
            hold_repeat: true,
        },
        select: sqyre_domain::Press::default(),
        inputs: sqyre_domain::NavInputs::default(),
        outputs: sqyre_domain::NavOutputs {
            output_ref: "ref".into(),
            output_atlas: Default::default(),
            output_row: "r".into(),
            output_col: "c".into(),
            output_collection: Default::default(),
        },
        subactions: vec![branch],
    })));
    let restored = read(&text(&nav));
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
                    assert_eq!(chord, &vec![sqyre_domain::Key::I]);
                    assert!(*exit);
                    assert_eq!(kids.len(), 1);
                }
                other => panic!("expected NavigateKey, got {other:?}"),
            }
        }
        other => panic!("expected NavigateSelect, got {other:?}"),
    }
}

#[test]
fn blank_action_kinds_roundtrip_encode_decode() {
    use sqyre_domain::{action_type_table, ACTION_KIND_COUNT};
    let table = action_type_table();
    assert_eq!(
        table.len(),
        ACTION_KIND_COUNT,
        "bump ACTION_KIND_COUNT when adding a kind"
    );
    for tmpl in table {
        let action = Action::blank(tmpl.action_type);
        assert_eq!(action.action_type(), tmpl.action_type);
        let encoded = text(&action);
        let decoded = read(&encoded);
        assert_eq!(decoded.action_type(), tmpl.action_type);
        assert_eq!(text(&decoded), encoded, "{:?}", tmpl.action_type);
    }
}

#[test]
fn image_search_populated_fields_roundtrip() {
    use sqyre_domain::{MatchGrouping, MatchOrder, RepeatMode, WaitTilFoundConfig};
    let action = Action::new(ActionKind::ImageSearch(Box::new(
        sqyre_domain::ImageSearch {
            name: "find sword".into(),
            targets: vec![
                sqyre_domain::ItemRef::parse("Game~Sword"),
                sqyre_domain::ItemRef::parse("Game~Shield"),
            ],
            tolerance: 0.87,
            blur: 3,
            detection: DetectionBranch {
                search_area: CoordRef::area("Game", "Arena"),
                wait: WaitTilFoundConfig {
                    repeat_mode: RepeatMode::WaitUntilFound,
                    wait_til_found_seconds: sqyre_domain::Seconds(Some(1.5)),
                    wait_til_found_interval_ms: sqyre_domain::Millis(std::num::NonZeroU32::new(
                        100,
                    )),
                    max_iterations: None,
                },
                coords: CoordinateOutputs {
                    output_x_variable: "sx".into(),
                    output_y_variable: "sy".into(),
                },
                order: MatchOrder {
                    grouping: MatchGrouping::Row,
                    horizontal: sqyre_domain::HorizontalOrder::RightToLeft,
                    vertical: sqyre_domain::VerticalOrder::BottomToTop,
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
    let map = written(&action);
    assert!(
        !map.contains_key("detection"),
        "detection must be flattened"
    );
    assert_eq!(
        map.get("repeatmode").and_then(|v| v.as_str()),
        Some("waituntilfound")
    );
    let restored = read(&text(&action));
    assert_eq!(text(&restored), text(&action));
}

#[test]
fn while_found_preserves_max_iterations() {
    use sqyre_domain::{RepeatMode, WaitTilFoundConfig};
    let action = Action::new(ActionKind::ImageSearch(Box::new(
        sqyre_domain::ImageSearch {
            name: "x".into(),
            targets: vec![sqyre_domain::ItemRef::parse("t")],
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
    let restored = read(&text(&action));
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
    let action = read(yaml);
    match action.kind {
        ActionKind::ImageSearch(d) => {
            assert_eq!(
                d.targets,
                vec![sqyre_domain::ItemRef::item("Game", "Sword")]
            );
            assert_eq!(d.detection.search_area.to_wire(), "Game~Arena");
            assert_eq!(d.sort_by, sqyre_domain::ItemSortBy::Name);
            assert_eq!(d.sort_then, sqyre_domain::ItemSortThen::NameAsc);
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
        decode_actions(&yaml).unwrap_or_else(|e| panic!("{key}: 5 loads: {e}"));

        let yaml =
            format!("type: imagesearch\nname: find\nrepeatmode: repeatuntilfound\n{key}: 0\n");
        let err = decode_actions(&yaml).unwrap_err();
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
    let action = read(yaml);
    match &action.kind {
        ActionKind::ImageSearch(d) => {
            let (sort_by, sort_then, tag_priority) = (&d.sort_by, &d.sort_then, &d.tag_priority);
            assert_eq!(*sort_by, sqyre_domain::ItemSortBy::Tags);
            assert_eq!(*sort_then, sqyre_domain::ItemSortThen::NameAsc);
            let spelled: Vec<&str> = tag_priority.iter().map(|t| t.as_str()).collect();
            assert_eq!(spelled, ["rare", "heal"]);
        }
        other => panic!("expected ImageSearch, got {other:?}"),
    }
    let map = written(&action);
    assert_eq!(map.get("sortby").and_then(|v| v.as_str()), Some("tags"));
    let restored = read(&text(&action));
    match restored.kind {
        ActionKind::ImageSearch(d) => {
            assert_eq!(d.sort_by, sqyre_domain::ItemSortBy::Tags);
            assert_eq!(d.sort_then, sqyre_domain::ItemSortThen::NameAsc);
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
    let action = read(yaml);
    match &action.kind {
        ActionKind::ImageSearch(d) => {
            assert!(d.targets.is_empty());
            let spelled: Vec<&str> = d.target_tags.iter().map(|t| t.as_str()).collect();
            assert_eq!(spelled, ["+weapon", "-holy", "heal"]);
        }
        other => panic!("expected ImageSearch, got {other:?}"),
    }
    let map = written(&action);
    let tags = map
        .get("targettags")
        .and_then(|v| v.as_sequence())
        .expect("targettags serialized");
    assert_eq!(
        tags.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>(),
        vec!["+weapon", "-holy", "heal"]
    );
    let restored = read(&text(&action));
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
    let action = read("type: focuswindow\nprevious: true\n");
    assert_eq!(
        action.kind,
        ActionKind::FocusWindow(FocusWindow {
            process_path: String::new(),
            window_title: String::new(),
            previous: true,
        })
    );
    let map = written(&action);
    assert_eq!(map.get("previous").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(read(&text(&action)).kind, action.kind);

    let named = written(&sqyre_domain::Action::blank(
        sqyre_domain::ActionType::FocusWindow,
    ));
    assert!(named.get("previous").is_none());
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
    let action = read(yaml);
    match action.kind {
        ActionKind::ImageSearch(d) => {
            assert_eq!(d.detection.wait.wait_til_found_seconds.0, Some(0.25));
        }
        other => panic!("expected ImageSearch, got {other:?}"),
    }
}
