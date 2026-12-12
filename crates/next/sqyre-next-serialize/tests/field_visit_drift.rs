//! Locks each field list to serde: on the every-action fixture, every key
//! serde writes for an action is a field it visits, with the same value, and
//! across the fixture each type writes every key its spec lists. A visit that
//! pairs a spec with the wrong struct field, or a list that misses or adds a
//! key, fails here.

use std::collections::{BTreeMap, BTreeSet};

use serde_yaml::{Mapping, Value};
use sqyre_next_domain::{
    Action, ActionType, FieldRef, FieldSpec, PressInput, Visit, ACTION_COMMON_FIELDS,
};
use sqyre_next_serialize::decode_macro_from_yaml;

const EVERY_ACTION: &str = include_str!("fixtures/every_action.yaml");

macro_rules! yaml {
    ($v:expr) => {
        serde_yaml::to_value($v).expect("serialize")
    };
}

/// Puts a visited field into `map` under each key it is written under: an
/// input under its own key, a toggle's fields (when on) beside the others.
fn insert_visited(map: &mut Mapping, spec: &FieldSpec, v: FieldRef<'_>) {
    let (key, value) = match v {
        FieldRef::Input(PressInput::Key(k)) => ("key", yaml!(&k)),
        FieldRef::Input(PressInput::Button(b)) => ("button", Value::from(b.as_str())),
        FieldRef::Toggle(on) => {
            if let Some(fields) = on {
                fields.visit(&mut |inner, v| insert_visited(map, inner, v));
            }
            return;
        }
        other => (spec.key, visited_value(other)),
    };
    assert!(
        spec.wire_keys().contains(&key),
        "{} is written as {key}, which its spec does not list",
        spec.key
    );
    assert!(
        map.insert(key.into(), value).is_none(),
        "{key} visited twice"
    );
}

fn visited_value(v: FieldRef<'_>) -> Value {
    match v {
        FieldRef::Text(s) => Value::from(s),
        FieldRef::Bool(b) => Value::from(b),
        FieldRef::Int(n) => Value::from(n),
        FieldRef::Float(n) => Value::from(n),
        FieldRef::Scalar(s) => yaml!(s),
        FieldRef::Point(c) => yaml!(c),
        FieldRef::Area(c) => yaml!(c),
        FieldRef::Color(c) => yaml!(c),
        FieldRef::Count(c) => yaml!(c),
        FieldRef::Strings(s) => yaml!(&s),
        FieldRef::Tags(t) => yaml!(&t),
        FieldRef::TagFilters(t) => yaml!(&t),
        FieldRef::Enum(e) => Value::from(e.wire()),
        FieldRef::Key(k) => yaml!(&k),
        FieldRef::Keys(k) => yaml!(&k),
        FieldRef::Input(_) | FieldRef::Toggle(_) => {
            unreachable!("insert_visited writes these under their own keys")
        }
        FieldRef::Nested(fields) => Value::Mapping(visited_map(fields)),
        FieldRef::Rows(rows) => Value::Sequence(
            (0..rows.len())
                .map(|i| Value::Mapping(visited_map(rows.row(i))))
                .collect(),
        ),
        FieldRef::Actions(a) => yaml!(&a),
    }
}

fn visited_map(row: &dyn Visit) -> Mapping {
    let mut map = Mapping::new();
    row.visit(&mut |spec, v| insert_visited(&mut map, spec, v));
    map
}

/// `action` and every action under it.
fn walk<'a>(action: &'a Action, out: &mut Vec<&'a Action>) {
    out.push(action);
    action.kind.visit(|_, v| {
        if let FieldRef::Actions(children) = v {
            for child in children {
                walk(child, out);
            }
        }
    });
}

/// Each key of `written` must be in `visited` with the same value; rows are
/// compared the same way, row by row.
fn assert_written_matches(visited: &Mapping, written: &Mapping, at: &str) {
    for (key, w) in written {
        let k = key.as_str().expect("text key");
        let Some(v) = visited.get(key) else {
            panic!("{at}: serde writes {k}, which no field visits");
        };
        match (v, w) {
            (Value::Mapping(v), Value::Mapping(w)) => {
                assert_written_matches(v, w, &format!("{at}/{k}"))
            }
            (Value::Sequence(vs), Value::Sequence(ws)) if vs.len() == ws.len() => {
                for (i, (v, w)) in vs.iter().zip(ws).enumerate() {
                    match (v, w) {
                        (Value::Mapping(v), Value::Mapping(w)) => {
                            assert_written_matches(v, w, &format!("{at}/{k}/{i}"))
                        }
                        _ => assert_eq!(v, w, "{at}/{k}/{i}"),
                    }
                }
            }
            _ => assert_eq!(v, w, "{at}/{k}"),
        }
    }
}

#[test]
fn every_written_key_is_a_visited_field_with_its_value() {
    let macro_ = decode_macro_from_yaml(EVERY_ACTION).expect("decode fixture");
    let mut actions = Vec::new();
    walk(&macro_.root, &mut actions);
    let mut written_keys: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for action in actions {
        let ty = action.kind.type_key();
        let Value::Mapping(mut written) = yaml!(action) else {
            panic!("{ty}: not a mapping");
        };
        written.remove("type");
        for common in ACTION_COMMON_FIELDS {
            written.remove(common.key);
        }
        let mut visited = Mapping::new();
        action
            .kind
            .visit(|spec, v| insert_visited(&mut visited, spec, v));
        assert_written_matches(&visited, &written, ty);
        written_keys.entry(ty).or_default().extend(
            written
                .keys()
                .filter_map(|k| k.as_str())
                .map(str::to_string),
        );
    }
    let missing: Vec<String> = ActionType::ALL
        .iter()
        .filter_map(|t| {
            let written = written_keys.remove(t.key()).unwrap_or_default();
            let missing: Vec<_> = t
                .fields()
                .iter()
                .flat_map(FieldSpec::wire_keys)
                .filter(|k| !written.contains(*k))
                .collect();
            (!missing.is_empty()).then(|| format!("{}: {}", t.key(), missing.join(", ")))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "fixtures/every_action.yaml never writes these keys; set them to non-defaults:\n{}",
        missing.join("\n")
    );
}
