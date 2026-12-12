//! I20: a field's `Default`, its serde default and its skip predicate are
//! one value, and every value, an emptied one included, round-trips.

use serde::{de::DeserializeOwned, Serialize};
use sqyre_next_domain::*;
use std::fmt::Debug;

fn keys_written<T: Serialize>(value: &T) -> Vec<String> {
    match serde_yaml::to_value(value).unwrap() {
        serde_yaml::Value::Mapping(m) => {
            m.keys().map(|k| k.as_str().unwrap().to_string()).collect()
        }
        other => panic!("not a mapping: {other:?}"),
    }
}

fn round_trip<T: Serialize + DeserializeOwned>(value: &T) -> T {
    serde_yaml::from_str(&serde_yaml::to_string(value).unwrap()).unwrap()
}

/// `T::default()` writes only `always` (the keys with no default), reads
/// back as itself, and is what a mapping holding only those keys decodes to.
fn check_default<T>(always: &[&str])
where
    T: Default + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let default = T::default();
    let name = std::any::type_name::<T>();
    assert_eq!(
        keys_written(&default),
        always,
        "{name}: keys T::default() writes"
    );
    assert_eq!(round_trip(&default), default, "{name}: default round-trip");
    let minimal = serde_yaml::to_string(&default).unwrap();
    let decoded: T = serde_yaml::from_str(&minimal).unwrap();
    assert_eq!(
        decoded, default,
        "{name}: omitted keys decode to the default"
    );
}

#[test]
fn every_default_writes_only_the_keys_without_one() {
    check_default::<WaitTilFoundConfig>(&["repeatmode"]);
    check_default::<CoordinateOutputs>(&[]);
    check_default::<MatchOrder>(&[]);
    check_default::<DetectionBranch>(&["searcharea", "repeatmode"]);
    check_default::<ImageSearch>(&["tolerance", "searcharea", "repeatmode"]);
    check_default::<Ocr>(&["searcharea", "repeatmode"]);
    check_default::<FindPixel>(&["searcharea", "repeatmode"]);
    check_default::<Condition>(&["clauses"]);
    check_default::<ConditionClause>(&["left", "operator", "right"]);
    check_default::<ListColumn>(&[]);
    check_default::<VariableAssignment>(&["value"]);
    check_default::<PromptQuestion>(&["kind"]);
    check_default::<NavChords>(&[]);
    check_default::<NavOptions>(&[]);
    check_default::<Press>(&["button"]);
    check_default::<NavInputs>(&[]);
    check_default::<NavOutputs>(&[]);
    check_default::<NavigateSelect>(&[]);
    check_default::<VariableDecl>(&["type"]);
    check_default::<Program>(&[]);
    check_default::<Coordinates>(&[]);
    check_default::<Point>(&["x", "y"]);
    check_default::<SearchArea>(&["leftx", "topy", "rightx", "bottomy"]);
    check_default::<Item>(&[]);
    check_default::<Mask>(&[]);
    check_default::<Atlas>(&[]);
    check_default::<OverlayButton>(&[]);
    check_default::<ShowWhenFound>(&["showwhenfound"]);
    check_default::<RunOptions>(&[]);
}

/// A field emptied by the user is not its default: it is written and read
/// back empty.
#[test]
fn emptied_values_round_trip() {
    let mut ocr = Ocr::default();
    ocr.output_variable.as_mut().set("");
    ocr.detection.coords.output_x_variable.as_mut().set("");
    ocr.detection.coords.output_y_variable.as_mut().set("");
    assert_eq!(round_trip(&ocr), ocr);

    let pixel = FindPixel {
        target_color: sqyre_next_domain::ColorSource::Unset,
        ..Default::default()
    };
    assert_eq!(round_trip(&pixel), pixel);

    let mut nav = NavigateSelect::default();
    nav.options.wrap_edges = false;
    nav.options.move_cursor_with_nav = false;
    assert_eq!(round_trip(&nav), nav);

    let set = ActionKind::SetVariable(SetVariable {
        assignments: Vec::new(),
    });
    assert_eq!(round_trip(&Action::new(set.clone())).kind, set);
}

/// Every blank action reads back as written.
#[test]
fn every_blank_round_trips() {
    for &t in ActionType::ALL {
        let written = serde_yaml::to_string(&Action::blank(t)).unwrap();
        let read: Action = serde_yaml::from_str(&written).unwrap();
        assert_eq!(
            serde_yaml::to_string(&read).unwrap(),
            written,
            "{}",
            t.key()
        );
    }
}

/// A name that differs from its default only in case is not the default on
/// the wire: it is written and read back as spelled.
#[test]
fn a_default_name_respelled_round_trips_as_spelled() {
    let mut ocr = Ocr::default();
    ocr.output_variable.as_mut().set("OCRTEXT");
    ocr.detection
        .coords
        .output_x_variable
        .as_mut()
        .set("FoundX");
    let back = round_trip(&ocr);
    assert_eq!(back.output_variable.as_str(), "OCRTEXT");
    assert_eq!(back.detection.coords.output_x_variable.as_str(), "FoundX");
}
