//! Tests of finding and writing one field by its walk segments, over a
//! fixture that nests a leaf in every way a form can.

use sqyre_bridges::ClickTarget;
use sqyre_domain::{
    kind, ColorSource, CoordRef, Entities, EntityKind, EntityName, FieldKind, FieldMut, FieldRef,
    FieldSpec, FieldType, Fields, Key, Unused, Visit,
};
use sqyre_ui::Segment::{self, Field, Index};

use super::*;

/// One field of each kind the functions read and write.
#[derive(Debug, Clone, PartialEq, Fields)]
struct Leaf {
    /// A reference.
    run: EntityName<kind::Macro>,
    /// A key.
    one: Key,
    /// A key that may be unrecorded.
    maybe: Option<Key>,
    /// A chord.
    chord: Vec<Key>,
    /// A point.
    point: CoordRef<kind::Point>,
    /// An area.
    area: CoordRef<kind::SearchArea>,
    /// A color.
    color: ColorSource,
    /// A field with alternatives.
    choice: Choice,
}

impl Unused for Leaf {}

impl FieldType for Leaf {
    const KIND: FieldKind = FieldKind::Nested(Self::FIELDS);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Nested(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Nested(self)
    }
}

impl Default for Leaf {
    fn default() -> Self {
        Self {
            run: EntityName::default(),
            one: Key::Up,
            maybe: None,
            chord: Vec::new(),
            point: CoordRef::Unset,
            area: CoordRef::Unset,
            color: ColorSource::Unset,
            choice: Choice::One(Key::Up),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Fields)]
enum Choice {
    /// A reference.
    Run(EntityName<kind::Macro>),
    /// A key.
    One(Key),
    /// A point.
    Point(CoordRef<kind::Point>),
}

/// A leaf in each kind of field that holds others.
#[derive(Debug, Clone, PartialEq, Fields)]
struct Holder {
    /// Rows.
    rows: Vec<Leaf>,
    /// Rows by name.
    keyed: Entities<kind::Variable, Leaf>,
    /// Fields of its own.
    nested: Leaf,
    /// Fields that are on.
    on: Option<Leaf>,
    /// Fields that are off.
    off: Option<Leaf>,
}

impl Unused for Holder {}

fn holder(leaf: &Leaf) -> Holder {
    Holder {
        rows: vec![Leaf::default(), leaf.clone()],
        keyed: [(EntityName::new("a"), leaf.clone())].into_iter().collect(),
        nested: leaf.clone(),
        on: Some(leaf.clone()),
        off: None,
    }
}

/// Paths to a leaf.
const FOUND: &[&[Segment]] = &[
    &[Field("rows"), Index(1)],
    &[Field("keyed"), Index(0)],
    &[Field("nested")],
    &[Field("on")],
];

/// Paths to no leaf: rows that do not exist, no row named, fields that are
/// off, an unknown field, and a path that starts with a row.
const MISSING: &[&[Segment]] = &[
    &[Field("rows"), Index(2)],
    &[Field("keyed"), Index(1)],
    &[Field("rows")],
    &[Field("off")],
    &[Field("other")],
    &[Index(0)],
];

fn below(path: &[Segment], field: &'static str) -> Vec<Segment> {
    path.iter().cloned().chain([Field(field)]).collect()
}

/// What each reader finds at `path`, as text.
fn read(fields: &dyn Visit, path: &[Segment]) -> [Option<String>; 3] {
    [
        ref_field_at(fields, path).map(|found| format!("{found:?}")),
        key_field_at(fields, path).map(|found| format!("{found:?}")),
        coord_target_at(fields, path).map(|found| format!("{found:?}")),
    ]
}

#[test]
fn each_reader_finds_its_own_kinds_wherever_they_sit() {
    let leaf = Leaf {
        run: "Farm".into(),
        ..Leaf::default()
    };
    let reference = format!("{:?}", (EntityKind::Macro, "Run", "Farm"));
    let target = |target: ClickTarget| Some(format!("{target:?}"));
    let table = [
        ("run", [Some(reference), None, None]),
        ("one", [None, Some("true".into()), None]),
        ("maybe", [None, Some("true".into()), None]),
        ("chord", [None, Some("false".into()), None]),
        ("point", [None, None, target(ClickTarget::Point)]),
        ("area", [None, None, target(ClickTarget::Area)]),
        ("color", [None, None, target(ClickTarget::Color)]),
        ("choice", [None, Some("true".into()), None]),
    ];
    let holder = holder(&leaf);
    for (field, want) in &table {
        for path in FOUND {
            assert_eq!(
                &read(&holder, &below(path, field)),
                want,
                "{path:?} {field}"
            );
        }
        for path in MISSING {
            let none = [None, None, None];
            assert_eq!(read(&holder, &below(path, field)), none, "{path:?} {field}");
        }
    }
    assert_eq!(read(&holder, &[]), [None, None, None]);
}

#[test]
fn a_choice_is_read_and_written_as_what_it_holds_but_never_as_a_reference() {
    let path = [Field("choice")];
    let mut leaf = Leaf {
        choice: Choice::Point(CoordRef::Unset),
        ..Leaf::default()
    };
    assert_eq!(coord_target_at(&leaf, &path), Some(ClickTarget::Point));
    assert_eq!(key_field_at(&leaf, &path), None);
    assert!(!set_key_field(&mut leaf, &path, &[Key::Down]));
    assert!(set_coord_field(&mut leaf, &path, "{spot}"));
    assert_eq!(leaf.choice, Choice::Point(CoordRef::parse("{spot}")));

    leaf.choice = Choice::Run("Farm".into());
    assert_eq!(ref_field_at(&leaf, &path), None);
    assert!(!set_ref_field(&mut leaf, &path, "Mine"));
    assert_eq!(leaf.choice, Choice::Run("Farm".into()));
}

#[test]
fn each_writer_writes_the_one_field_the_path_names() {
    type Write = fn(&mut dyn Visit, &[Segment]) -> bool;
    let table: [(&'static str, Write, Leaf); 7] = [
        (
            "run",
            |fields, path| set_ref_field(fields, path, "Mine"),
            Leaf {
                run: "Mine".into(),
                ..Leaf::default()
            },
        ),
        (
            "one",
            |fields, path| set_key_field(fields, path, &[Key::Down, Key::Left]),
            Leaf {
                one: Key::Down,
                ..Leaf::default()
            },
        ),
        (
            "chord",
            |fields, path| set_key_field(fields, path, &[Key::Down, Key::Left]),
            Leaf {
                chord: vec![Key::Down, Key::Left],
                ..Leaf::default()
            },
        ),
        (
            "choice",
            |fields, path| set_key_field(fields, path, &[Key::Down]),
            Leaf {
                choice: Choice::One(Key::Down),
                ..Leaf::default()
            },
        ),
        (
            "point",
            |fields, path| set_coord_field(fields, path, "{spot}"),
            Leaf {
                point: CoordRef::parse("{spot}"),
                ..Leaf::default()
            },
        ),
        (
            "area",
            |fields, path| set_coord_field(fields, path, "{spot}"),
            Leaf {
                area: CoordRef::parse("{spot}"),
                ..Leaf::default()
            },
        ),
        (
            "color",
            |fields, path| set_coord_field(fields, path, "{spot}"),
            Leaf {
                color: ColorSource::parse("{spot}"),
                ..Leaf::default()
            },
        ),
    ];
    let blank = holder(&Leaf::default());
    for (field, write, want) in &table {
        for (i, path) in FOUND.iter().enumerate() {
            let mut got = blank.clone();
            assert!(write(&mut got, &below(path, field)), "{path:?} {field}");
            let mut wanted = blank.clone();
            match i {
                0 => wanted.rows[1] = want.clone(),
                1 => {
                    wanted.keyed.insert(EntityName::new("a"), want.clone());
                }
                2 => wanted.nested = want.clone(),
                _ => wanted.on = Some(want.clone()),
            }
            assert_eq!(got, wanted, "{path:?} {field}");
        }
        for path in MISSING {
            let mut got = blank.clone();
            assert!(!write(&mut got, &below(path, field)), "{path:?} {field}");
            assert_eq!(got, blank, "{path:?} {field}");
        }
    }
}

#[test]
fn an_empty_chord_clears_what_may_be_empty_and_leaves_a_key() {
    let full = Leaf {
        one: Key::Down,
        maybe: Some(Key::Down),
        chord: vec![Key::Down],
        choice: Choice::One(Key::Down),
        ..Leaf::default()
    };
    let mut leaf = full.clone();
    assert!(!set_key_field(&mut leaf, &[Field("one")], &[]));
    assert!(!set_key_field(&mut leaf, &[Field("choice")], &[]));
    assert_eq!(leaf, full);
    assert!(set_key_field(&mut leaf, &[Field("maybe")], &[]));
    assert!(set_key_field(&mut leaf, &[Field("chord")], &[]));
    assert_eq!((leaf.maybe, leaf.chord), (None, Vec::new()));
}

/// Two values walked as one, so every key comes twice.
#[derive(Debug)]
struct Twice(Holder, Holder);

impl Visit for Twice {
    fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>)) {
        self.0.visit(visitor);
        self.1.visit(visitor);
    }
    fn visit_mut<'a>(&'a mut self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>)) {
        self.0.visit_mut(visitor);
        self.1.visit_mut(visitor);
    }
    fn ignores(&self, _: &FieldSpec) -> bool {
        false
    }
}

#[test]
fn of_two_fields_with_a_key_the_first_that_holds_the_path_is_taken() {
    let blank = holder(&Leaf::default());
    let path = [Field("rows"), Index(1), Field("one")];

    let mut both = Twice(blank.clone(), blank.clone());
    assert!(set_key_field(&mut both, &path, &[Key::Down]));
    assert_eq!((both.0.rows[1].one, &both.1), (Key::Down, &blank));

    let mut short = Twice(blank.clone(), blank);
    short.0.rows.pop();
    assert_eq!(key_field_at(&short, &path), Some(true));
    assert!(set_key_field(&mut short, &path, &[Key::Down]));
    assert_eq!(short.1.rows[1].one, Key::Down);
}
