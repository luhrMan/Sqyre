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
    check_default::<DetectionBranch>(&["repeatmode"]);
    check_default::<ImageSearchData>(&["name", "searcharea", "tolerance", "repeatmode"]);
    check_default::<OcrData>(&["searcharea", "repeatmode"]);
    check_default::<FindPixelData>(&["searcharea", "repeatmode"]);
    check_default::<ConditionBlock>(&["match"]);
    check_default::<ConditionClause>(&["left", "operator", "right"]);
    check_default::<ListColumn>(&[]);
    check_default::<VariableAssignment>(&["value"]);
    check_default::<PromptQuestion>(&["kind"]);
    check_default::<NavChords>(&[]);
    check_default::<NavOptions>(&[]);
    check_default::<NavSelectAction>(&["selectpressmode"]);
    check_default::<NavInputs>(&[]);
    check_default::<NavOutputs>(&[]);
    check_default::<NavigateSelectData>(&["selectpressmode"]);
    check_default::<VariableDecl>(&["type"]);
}

/// A field emptied by the user is not its default: it is written and read
/// back empty.
#[test]
fn emptied_values_round_trip() {
    let mut ocr = OcrData::default();
    ocr.output_variable.as_mut().set("");
    ocr.detection.coords.output_x_variable.as_mut().set("");
    ocr.detection.coords.output_y_variable.as_mut().set("");
    assert_eq!(round_trip(&ocr), ocr);

    let pixel = FindPixelData {
        target_color: sqyre_next_domain::ColorSource::Unset,
        ..Default::default()
    };
    assert_eq!(round_trip(&pixel), pixel);

    let mut nav = NavigateSelectData::default();
    nav.options.wrap_edges = false;
    nav.options.move_cursor_with_nav = false;
    assert_eq!(round_trip(&nav), nav);

    let set = ActionKind::SetVariable {
        assignments: Vec::new(),
    };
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
    let mut ocr = OcrData::default();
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
