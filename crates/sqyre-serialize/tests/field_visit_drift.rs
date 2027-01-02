//! Locks each field list to serde: on the every-action fixture, every key
//! serde writes for an action is a field it visits, with the same value, and
//! across the fixture each type writes every key its spec lists. The
//! every-entity fixture locks the program's fields the same way. A visit that
//! pairs a spec with the wrong struct field, or a list that misses or adds a
//! key, fails here. On both fixtures every visited value also agrees with
//! its spec's kind, and every field under a list, mapping, choice or toggle
//! is one its kind lists.

use std::collections::{BTreeMap, BTreeSet};

use serde_yaml::{Mapping, Value};
use sqyre_domain::{
    Action, ActionType, EntityKind, FieldKind, FieldRef, FieldSpec, Fields, Macro, NumberRef,
    Program, ProgramEntityKind, Visit,
};
use sqyre_serialize::{decode_macro_from_map, decode_program_from_map};

const EVERY_ACTION: &str = include_str!("fixtures/every_action.yaml");
const EVERY_ENTITY: &str = include_str!("fixtures/every_entity.yaml");

/// The fixture's macro. Not every value in it can run.
fn every_action_macro() -> Macro {
    let entry: Value = serde_yaml::from_str(EVERY_ACTION).expect("YAML");
    decode_macro_from_map(&entry).expect("decode fixture")
}

macro_rules! yaml {
    ($v:expr) => {
        serde_yaml::to_value($v).expect("serialize")
    };
}

/// Puts a visited field into `map` under each key it is written under: an
/// one-of under its alternative's key, a toggle's fields (when on) beside the others.
fn insert_visited(map: &mut Mapping, spec: &FieldSpec, v: FieldRef<'_>) {
    let (key, value) = match v {
        FieldRef::OneOf(chosen) => {
            let (alt, v) = chosen.chosen();
            (alt.key, visited_value(v))
        }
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

/// A number as its wire value.
fn number(n: NumberRef) -> Value {
    match n {
        NumberRef::Int(n) => Value::from(n),
        NumberRef::Float(n) => Value::from(n),
        NumberRef::Byte(n) => Value::from(n),
        NumberRef::Positive(n) => Value::from(n),
        NumberRef::OptionalPositive(n) => yaml!(n),
        NumberRef::OptionalFloat(n) => yaml!(n),
    }
}

fn visited_value(v: FieldRef<'_>) -> Value {
    match v {
        FieldRef::Text(s) | FieldRef::Name(s) | FieldRef::Ref(s, _) | FieldRef::Output(s, _) => {
            Value::from(s)
        }
        FieldRef::Bool(b) => Value::from(b),
        FieldRef::Number(n) | FieldRef::Bounded(n, _) => number(n),
        FieldRef::Value(s) | FieldRef::NumberExpr(s) => yaml!(s),
        FieldRef::Point(c) => yaml!(c),
        FieldRef::Area(c) => yaml!(c),
        FieldRef::Path(c) => yaml!(c),
        FieldRef::Color(c) => yaml!(c),
        FieldRef::Count(c) => yaml!(c),
        FieldRef::ItemRefs(t) => yaml!(&t),
        FieldRef::Tags(t) => yaml!(&t),
        FieldRef::TagFilters(t) => yaml!(&t),
        FieldRef::Enum(e) => Value::from(e.wire()),
        FieldRef::Key(k) => yaml!(&k),
        FieldRef::OptionalKey(k) => yaml!(&k),
        FieldRef::Keys(k) => yaml!(&k),
        FieldRef::Positive(n) => Value::from(n),
        FieldRef::Monitor(m) => yaml!(&m),
        FieldRef::OptionalPositive(n) => yaml!(n),
        FieldRef::FixedColor(c) => yaml!(&c),
        FieldRef::HexColor(s) => Value::from(s),
        FieldRef::Keyed(rows) => Value::Mapping(
            (0..rows.len())
                .map(|i| {
                    (
                        Value::from(rows.key(i)),
                        Value::Mapping(visited_map(rows.row(i))),
                    )
                })
                .collect(),
        ),
        FieldRef::OneOf(_) | FieldRef::Toggle(_) => {
            unreachable!("insert_visited writes these under their own keys")
        }
        FieldRef::Nested(fields) => Value::Mapping(visited_map(fields)),
        FieldRef::Rows(rows) => Value::Sequence(
            (0..rows.len())
                .map(|i| Value::Mapping(visited_map(rows.row(i))))
                .collect(),
        ),
        FieldRef::OptionalBool(b) => yaml!(&b),
        FieldRef::Action(a) => yaml!(a),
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
    action.kind.visit(&mut |_, v| {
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
    let macro_ = every_action_macro();
    let mut actions = Vec::new();
    walk(&macro_.root, &mut actions);
    let mut written_keys: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for action in actions {
        let ty = action.kind.type_key();
        let Value::Mapping(mut written) = yaml!(action) else {
            panic!("{ty}: not a mapping");
        };
        written.remove("type");
        let mut visited = visited_map(&action.flags);
        action
            .kind
            .visit(&mut |spec, v| insert_visited(&mut visited, spec, v));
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

/// Every key under every mapping in `v`, names and resolutions included.
fn keys_in(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Mapping(m) => {
            for (k, v) in m {
                out.extend(k.as_str().map(str::to_string));
                keys_in(v, out);
            }
        }
        Value::Sequence(s) => s.iter().for_each(|v| keys_in(v, out)),
        _ => {}
    }
}

/// Every wire key of `fields` and of the fields under them.
fn spec_keys(fields: &[FieldSpec], out: &mut BTreeSet<&'static str>) {
    for f in fields {
        out.extend(f.wire_keys());
        if let Some(inner) = f.kind.inner() {
            spec_keys(inner, out);
        }
    }
}

#[test]
fn every_written_program_key_is_a_visited_field_with_its_value() {
    let program =
        decode_program_from_map(&serde_yaml::from_str(EVERY_ENTITY).expect("fixture is YAML"))
            .expect("decode fixture");
    let Value::Mapping(written) = yaml!(&program) else {
        panic!("a program is a mapping");
    };
    assert_written_matches(&visited_map(&program), &written, "program");
    let mut written_keys = BTreeSet::new();
    keys_in(&Value::Mapping(written), &mut written_keys);
    let mut listed = BTreeSet::new();
    spec_keys(<Program as Fields>::FIELDS, &mut listed);
    let missing: Vec<_> = listed
        .into_iter()
        .filter(|k| !written_keys.contains(*k))
        .collect();
    assert!(
        missing.is_empty(),
        "fixtures/every_entity.yaml never writes these keys; set them to non-defaults: {}",
        missing.join(", ")
    );
}

/// What [`agrees`] saw, so a fixture that stops reaching a kind of value
/// fails instead of passing on nothing.
#[derive(Default)]
struct Seen {
    fields: usize,
    under: BTreeSet<&'static str>,
}

/// `value` is what `spec.kind` says; the fields under it are ones its kind
/// lists, each agreeing in turn.
fn agrees(spec: &FieldSpec, value: FieldRef<'_>, seen: &mut Seen) {
    seen.fields += 1;
    let kind = spec.kind;
    let under = |inner: &'static [FieldSpec], fields: &dyn Visit, seen: &mut Seen| {
        fields.visit(&mut |s, v| {
            assert!(
                inner.contains(s),
                "{}: {} is not one of its kind's fields",
                spec.key,
                s.key
            );
            agrees(s, v, seen);
        });
    };
    let item = EntityKind::Of(ProgramEntityKind::Item);
    let fits = match (value, kind) {
        (FieldRef::Text(_) | FieldRef::Name(_), FieldKind::Text)
        | (FieldRef::Bool(_) | FieldRef::OptionalBool(_), FieldKind::Bool)
        | (FieldRef::Number(_), FieldKind::Number)
        | (FieldRef::Positive(_) | FieldRef::OptionalPositive(_), FieldKind::Positive)
        | (FieldRef::Monitor(_), FieldKind::Monitor)
        | (FieldRef::Value(_), FieldKind::Value)
        | (FieldRef::NumberExpr(_), FieldKind::NumberExpr)
        | (FieldRef::Point(_), FieldKind::Coord(ProgramEntityKind::Point))
        | (FieldRef::Area(_), FieldKind::Coord(ProgramEntityKind::SearchArea))
        | (FieldRef::Path(_), FieldKind::Coord(ProgramEntityKind::MousePath))
        | (FieldRef::Color(_), FieldKind::Color)
        | (FieldRef::Count(_), FieldKind::Count)
        | (FieldRef::Tags(_), FieldKind::Tags(_))
        | (FieldRef::TagFilters(_), FieldKind::TagFilters)
        | (FieldRef::Key(_) | FieldRef::OptionalKey(_), FieldKind::Key)
        | (FieldRef::Keys(_), FieldKind::Keys)
        | (FieldRef::FixedColor(_), FieldKind::FixedColor)
        | (FieldRef::HexColor(_), FieldKind::HexColor)
        | (FieldRef::Action(_), FieldKind::Action)
        | (FieldRef::Actions(_), FieldKind::Actions) => true,
        (FieldRef::ItemRefs(_), FieldKind::Refs(k)) => k == item,
        (FieldRef::Ref(_, k), FieldKind::Ref(spec_k)) => k == spec_k,
        (FieldRef::Output(_, role), FieldKind::Output(spec_role)) => role == spec_role,
        (FieldRef::Bounded(_, range), FieldKind::Bounded(spec_range)) => range == spec_range,
        (FieldRef::Enum(e), FieldKind::Enum(choices)) => e.choices() == choices,
        (FieldRef::OneOf(chosen), FieldKind::OneOf(inner)) => {
            let (alt, v) = chosen.chosen();
            assert!(
                inner.contains(alt),
                "{}: {} is not an alternative",
                spec.key,
                alt.key
            );
            agrees(alt, v, seen);
            seen.under.insert("one-of");
            true
        }
        (FieldRef::Toggle(on), FieldKind::Toggle(inner)) => {
            if let Some(fields) = on {
                under(inner, fields, seen);
                seen.under.insert("toggle");
            }
            true
        }
        (FieldRef::Nested(fields), FieldKind::Nested(inner)) => {
            under(inner, fields, seen);
            seen.under.insert("nested");
            true
        }
        (FieldRef::Rows(rows), FieldKind::Rows(inner)) => {
            for i in 0..rows.len() {
                under(inner, rows.row(i), seen);
                seen.under.insert("rows");
            }
            true
        }
        (FieldRef::Keyed(rows), FieldKind::Keyed(_, inner)) => {
            for i in 0..rows.len() {
                under(inner, rows.row(i), seen);
                seen.under.insert("keyed");
            }
            true
        }
        _ => false,
    };
    assert!(
        fits,
        "{}: its kind is {kind:?} but it holds {value:?}",
        spec.key
    );
}

#[test]
fn every_visited_value_agrees_with_its_spec_kind() {
    let macro_ = every_action_macro();
    let mut actions = Vec::new();
    walk(&macro_.root, &mut actions);
    let mut seen = Seen::default();
    for action in actions {
        action
            .flags
            .visit(&mut |spec, v| agrees(spec, v, &mut seen));
        action.kind.visit(&mut |spec, v| agrees(spec, v, &mut seen));
    }
    let program =
        decode_program_from_map(&serde_yaml::from_str(EVERY_ENTITY).expect("fixture is YAML"))
            .expect("decode fixture");
    program.visit(&mut |spec, v| agrees(spec, v, &mut seen));
    assert!(seen.fields > 100, "checked only {} fields", seen.fields);
    let under: Vec<_> = seen.under.into_iter().collect();
    assert_eq!(under, ["keyed", "nested", "one-of", "rows", "toggle"]);
}
