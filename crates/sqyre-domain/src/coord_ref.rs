//! Point, search-area and mouse-path references: [`CoordRef<K>`].
//!
//! A reference is parsed once, when it is read: the program and the entity
//! are names compared by key, cells are a [`CellSelection`], and the kind is
//! the type's. On the wire it stays one string, `Program~Name`, with
//! `@cells` after a search area, or a whole `{variable}` whose value is such
//! a string when the macro runs.
//!
//! Reading cannot fail: text that is none of these (no program, a variable
//! inside other text, cells on a point) is kept as written in
//! [`CoordRef::Malformed`], and validate reports it.

use crate::{
    kind, varref, CellSelection, EntityChange, EntityName, EntityTarget, Kind, ProgramEntityKind,
    PROGRAM_DELIMITER,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

mod sealed {
    pub trait Sealed {}
    impl Sealed for crate::kind::Point {}
    impl Sealed for crate::kind::SearchArea {}
    impl Sealed for crate::kind::MousePath {}
}

/// A kind of entity a coordinate field names: [`kind::Point`],
/// [`kind::SearchArea`] or [`kind::MousePath`].
pub trait CoordEntity: Kind + sealed::Sealed {
    /// What a reference of this kind names.
    type Target: Clone + fmt::Debug + PartialEq + Eq;
    /// The kind as a program entity kind.
    const ENTITY: ProgramEntityKind;
    /// `rest`, the text after `Program~`, as a target in `program`.
    fn parse_target(program: EntityName<kind::Program>, rest: &str) -> Option<Self::Target>;
    /// The target's wire text.
    fn write_target(target: &Self::Target) -> String;
    /// `target` under `change`: [`Follow::Clear`] when the change deletes
    /// what it names.
    fn follow_target(target: &mut Self::Target, change: &EntityChange) -> Follow;
    /// The program `target` is in.
    fn target_program(target: &Self::Target) -> &EntityName<kind::Program>;
}

/// What a change did to one reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// It does not name the changed entity.
    Untouched,
    /// It now names the entity under its new name.
    Renamed,
    /// It named a deleted entity and must be cleared.
    Clear,
}

/// The reference text of `name` in `program`: `Program~Name`.
pub fn program_ref(program: &EntityName<kind::Program>, name: impl fmt::Display) -> String {
    format!("{program}{PROGRAM_DELIMITER}{name}")
}

/// An entity of kind `K` in a program, both names compared by key.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct EntityRef<K: Kind> {
    pub program: EntityName<kind::Program>,
    pub name: EntityName<K>,
}

impl<K: Kind> EntityRef<K> {
    pub fn new(program: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            program: EntityName::new(program),
            name: EntityName::new(name),
        }
    }

    /// The reference text, `Program~Name`.
    pub fn write(&self) -> String {
        program_ref(&self.program, &self.name)
    }

    /// This reference under `change`, when the change names a program or a
    /// program entity of kind `K`.
    pub(crate) fn follow(&mut self, change: &EntityChange) -> Follow {
        let Some(target) = change.target() else {
            return Follow::Untouched;
        };
        let named = match (target, target.program()) {
            (EntityTarget::Program(program), _) => self.program == *program,
            (_, Some(program)) => {
                target.kind() == K::KIND
                    && self.program == *program
                    && self.name.key() == target.key()
            }
            (_, None) => false,
        };
        if !named {
            return Follow::Untouched;
        }
        let Some(to) = change.renamed_to() else {
            return Follow::Clear;
        };
        let mut name = match target {
            EntityTarget::Program(_) => self.program.as_mut(),
            _ => self.name.as_mut(),
        };
        if name.as_str() == to.name() {
            return Follow::Untouched;
        }
        name.set(to.name());
        Follow::Renamed
    }
}

impl<K: Kind> fmt::Debug for EntityRef<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EntityRef({:?})", self.write())
    }
}

/// What a point field names: a point, or the middle of a search area's
/// first selected cell (a cell picked in a grid).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointTarget {
    Point(EntityRef<kind::Point>),
    Cell {
        area: EntityRef<kind::SearchArea>,
        cells: CellSelection,
    },
}

/// What a search-area field names: a search area, or some of its cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaTarget {
    pub area: EntityRef<kind::SearchArea>,
    pub cells: Option<CellSelection>,
}

impl AreaTarget {
    /// Name `cells` of the area; with none left, the whole of it.
    pub fn set_cells(&mut self, cells: CellSelection) {
        self.cells = Some(cells).filter(|cells| !cells.is_empty());
    }
}

/// `rest` split into an entity name and its parsed `@cells`, if any.
fn split_cells(rest: &str) -> Option<(&str, Option<CellSelection>)> {
    match rest.split_once('@') {
        None => Some((rest, None)),
        Some((name, suffix)) => Some((name, Some(CellSelection::parse_suffix(suffix)?))),
    }
}

fn write_cells(base: String, cells: &CellSelection) -> String {
    format!("{base}@{}", cells.encode_suffix())
}

impl CoordEntity for kind::Point {
    type Target = PointTarget;
    const ENTITY: ProgramEntityKind = ProgramEntityKind::Point;

    fn parse_target(program: EntityName<kind::Program>, rest: &str) -> Option<PointTarget> {
        let (name, cells) = split_cells(rest)?;
        Some(match cells {
            None => PointTarget::Point(EntityRef {
                program,
                name: EntityName::new(name),
            }),
            Some(cells) => PointTarget::Cell {
                area: EntityRef {
                    program,
                    name: EntityName::new(name),
                },
                cells,
            },
        })
    }

    fn write_target(target: &PointTarget) -> String {
        match target {
            PointTarget::Point(point) => point.write(),
            PointTarget::Cell { area, cells } => write_cells(area.write(), cells),
        }
    }

    fn follow_target(target: &mut PointTarget, change: &EntityChange) -> Follow {
        match target {
            PointTarget::Point(point) => point.follow(change),
            PointTarget::Cell { area, .. } => area.follow(change),
        }
    }

    fn target_program(target: &PointTarget) -> &EntityName<kind::Program> {
        match target {
            PointTarget::Point(point) => &point.program,
            PointTarget::Cell { area, .. } => &area.program,
        }
    }
}

impl CoordEntity for kind::SearchArea {
    type Target = AreaTarget;
    const ENTITY: ProgramEntityKind = ProgramEntityKind::SearchArea;

    fn parse_target(program: EntityName<kind::Program>, rest: &str) -> Option<AreaTarget> {
        let (name, cells) = split_cells(rest)?;
        Some(AreaTarget {
            area: EntityRef {
                program,
                name: EntityName::new(name),
            },
            cells,
        })
    }

    fn write_target(target: &AreaTarget) -> String {
        match &target.cells {
            None => target.area.write(),
            Some(cells) => write_cells(target.area.write(), cells),
        }
    }

    fn follow_target(target: &mut AreaTarget, change: &EntityChange) -> Follow {
        target.area.follow(change)
    }

    fn target_program(target: &AreaTarget) -> &EntityName<kind::Program> {
        &target.area.program
    }
}

impl CoordEntity for kind::MousePath {
    type Target = EntityRef<Self>;
    const ENTITY: ProgramEntityKind = ProgramEntityKind::MousePath;

    fn parse_target(program: EntityName<kind::Program>, rest: &str) -> Option<EntityRef<Self>> {
        Some(EntityRef {
            program,
            name: EntityName::new(rest),
        })
    }

    fn write_target(target: &EntityRef<Self>) -> String {
        target.write()
    }

    fn follow_target(target: &mut EntityRef<Self>, change: &EntityChange) -> Follow {
        target.follow(change)
    }

    fn target_program(target: &EntityRef<Self>) -> &EntityName<kind::Program> {
        &target.program
    }
}

/// A saved reference to a point, search area or mouse path (`K`).
#[derive(Clone, PartialEq, Eq, Default)]
pub enum CoordRef<K: CoordEntity> {
    /// Nothing chosen yet.
    #[default]
    Unset,
    /// An entity, by program and name.
    Entity(K::Target),
    /// A whole `{variable}`; its value is parsed as a reference at run time.
    Var(EntityName<kind::Variable>),
    /// Text that is not a reference, kept as written for validate to report.
    Malformed(String),
}

impl<K: CoordEntity> CoordRef<K> {
    /// Tree / editor label when nothing is chosen ([`crate::EMPTY_UNSET`]).
    pub const UNSET_LABEL: &'static str = crate::EMPTY_UNSET;

    /// `text` read as a reference; see the module docs.
    pub fn parse(text: &str) -> Self {
        if text.trim().is_empty() {
            return Self::Unset;
        }
        if let Some(name) = varref::whole(text) {
            return Self::Var(EntityName::<kind::Variable>::new(name));
        }
        if varref::contains(text) {
            return Self::Malformed(text.to_string());
        }
        text.split_once(PROGRAM_DELIMITER)
            .and_then(|(program, rest)| K::parse_target(EntityName::new(program), rest))
            .map_or_else(|| Self::Malformed(text.to_string()), Self::Entity)
    }

    /// An entity in `program`.
    pub fn entity(target: K::Target) -> Self {
        Self::Entity(target)
    }

    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    /// The program this reference reaches into, when it names an
    /// entity; a variable or malformed text names none.
    pub fn program(&self) -> Option<&EntityName<kind::Program>> {
        match self {
            Self::Entity(target) => Some(K::target_program(target)),
            Self::Unset | Self::Var(_) | Self::Malformed(_) => None,
        }
    }

    /// The wire text; empty when unset.
    pub fn to_wire(&self) -> String {
        match self {
            Self::Unset => String::new(),
            Self::Entity(target) => K::write_target(target),
            Self::Var(name) => format!("{{{}}}", name.as_str()),
            Self::Malformed(text) => text.clone(),
        }
    }

    /// The label a tree row or pill shows.
    pub fn display_label(&self) -> String {
        match self {
            Self::Unset => Self::UNSET_LABEL.to_string(),
            _ => self.to_wire(),
        }
    }

    /// Follow `change`: rename what the reference names, or clear it when
    /// the change deletes it. A variable or malformed text names nothing.
    pub fn follow(&mut self, change: &EntityChange) -> Follow {
        let Self::Entity(target) = self else {
            return Follow::Untouched;
        };
        let follow = K::follow_target(target, change);
        if follow == Follow::Clear {
            *self = Self::Unset;
        }
        follow
    }
}

impl CoordRef<kind::Point> {
    /// A point in `program`.
    pub fn point(program: impl Into<String>, name: impl Into<String>) -> Self {
        Self::Entity(PointTarget::Point(EntityRef::new(program, name)))
    }
}

impl CoordRef<kind::SearchArea> {
    /// A whole search area in `program`.
    pub fn area(program: impl Into<String>, name: impl Into<String>) -> Self {
        Self::Entity(AreaTarget {
            area: EntityRef::new(program, name),
            cells: None,
        })
    }

    /// Cells of a search area in `program`.
    pub fn cells(
        program: impl Into<String>,
        name: impl Into<String>,
        cells: CellSelection,
    ) -> Self {
        Self::Entity(AreaTarget {
            area: EntityRef::new(program, name),
            cells: Some(cells),
        })
    }
}

impl<K: CoordEntity> fmt::Debug for CoordRef<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unset => f.write_str("CoordRef::Unset"),
            Self::Entity(_) => write!(f, "CoordRef({:?})", self.to_wire()),
            Self::Var(name) => write!(f, "CoordRef::Var({:?})", name.as_str()),
            Self::Malformed(text) => write!(f, "CoordRef::Malformed({text:?})"),
        }
    }
}

impl<K: CoordEntity> Serialize for CoordRef<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Unset => serializer.serialize_none(),
            _ => serializer.serialize_str(&self.to_wire()),
        }
    }
}

impl<'de, K: CoordEntity> Deserialize<'de> for CoordRef<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = Option::<String>::deserialize(deserializer)?;
        Ok(Self::parse(text.as_deref().unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Point = CoordRef<kind::Point>;
    type Area = CoordRef<kind::SearchArea>;

    #[test]
    fn references_parse_once_into_their_parts() {
        assert_eq!(Point::parse(""), Point::Unset);
        assert_eq!(Point::parse("  "), Point::Unset);
        assert_eq!(Point::parse("Game~Spot"), Point::point("Game", "Spot"));
        assert_eq!(
            Point::parse("{Target}"),
            Point::Var(EntityName::<kind::Variable>::new("Target"))
        );
        let cells = CellSelection::from_range(1, 1, 2, 2);
        assert_eq!(
            Point::parse("Game~Grid@1,1-2,2"),
            Point::Entity(PointTarget::Cell {
                area: EntityRef::new("Game", "Grid"),
                cells: cells.clone(),
            })
        );
        assert_eq!(
            Area::parse("Game~Grid@1,1-2,2"),
            Area::cells("Game", "Grid", cells)
        );
        assert_eq!(Area::parse("Game~Grid"), Area::area("Game", "Grid"));
    }

    #[test]
    fn only_an_entity_reference_names_its_program() {
        let game = Some(EntityName::<kind::Program>::new("Game"));
        assert_eq!(Point::parse("Game~Spot").program(), game.as_ref());
        assert_eq!(Point::parse("Game~Grid@1,1-2,2").program(), game.as_ref());
        assert_eq!(Area::parse("Game~Grid@1,1-2,2").program(), game.as_ref());
        assert_eq!(Area::parse("Game~Grid").program(), game.as_ref());
        assert_eq!(Point::parse("{Target}").program(), None);
        assert_eq!(Point::parse("Spot").program(), None);
        assert_eq!(Point::Unset.program(), None);
    }

    #[test]
    fn text_that_is_not_a_reference_is_kept_as_written() {
        for text in [
            "Spot",
            "Game~{name}",
            "x{Target}",
            "Game~Grid@0,1-1,1",
            "Game~Grid@",
        ] {
            assert_eq!(Point::parse(text), Point::Malformed(text.into()), "{text}");
            assert_eq!(Point::parse(text).to_wire(), text);
        }
    }

    #[test]
    fn names_compare_by_key_and_keep_their_spelling() {
        let r = Point::parse("game~spot");
        assert_eq!(r, Point::point("Game", "SPOT"));
        assert_eq!(r.to_wire(), "game~spot");
    }

    #[test]
    fn wire_round_trip() {
        for text in ["Game~Spot", "Game~Grid@1,1+2,2", "{Target}", "Spot"] {
            let yaml = serde_yaml::to_string(text).unwrap();
            let r: Point = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(serde_yaml::to_string(&r).unwrap(), yaml);
        }
        assert_eq!(serde_yaml::to_string(&Point::Unset).unwrap().trim(), "null");
        assert_eq!(serde_yaml::from_str::<Point>("null").unwrap(), Point::Unset);
        assert_eq!(serde_yaml::from_str::<Point>("''").unwrap(), Point::Unset);
    }

    #[test]
    fn labels_and_debug() {
        assert_eq!(Point::Unset.display_label(), crate::EMPTY_UNSET);
        assert_eq!(Point::point("Game", "Spot").display_label(), "Game~Spot");
        assert_eq!(format!("{:?}", Point::Unset), "CoordRef::Unset");
        assert_eq!(format!("{:?}", Point::point("G", "S")), "CoordRef(\"G~S\")");
        assert_eq!(format!("{:?}", Point::parse("{v}")), "CoordRef::Var(\"v\")");
        assert_eq!(
            format!("{:?}", Point::parse("S")),
            "CoordRef::Malformed(\"S\")"
        );
        assert_eq!(
            format!("{:?}", EntityRef::<kind::Point>::new("G", "S")),
            "EntityRef(\"G~S\")"
        );
        assert!(Point::default().is_unset());
    }

    fn renamed(target: EntityTarget, new_name: &str) -> EntityChange {
        EntityChange::renamed(target, new_name)
    }

    #[test]
    fn a_reference_follows_its_entity_and_program_by_key() {
        let point = |name| EntityTarget::of(ProgramEntityKind::Point, "Game", name);
        let area = |name| EntityTarget::of(ProgramEntityKind::SearchArea, "Game", name);

        let mut r = Point::parse("game~spot");
        assert_eq!(r.follow(&renamed(point("Spot"), "Mark")), Follow::Renamed);
        assert_eq!(r.to_wire(), "game~Mark");
        assert_eq!(r.follow(&renamed(area("Mark"), "X")), Follow::Untouched);
        assert_eq!(r.follow(&renamed(point("Mark"), "Mark")), Follow::Untouched);
        assert_eq!(
            r.follow(&renamed(
                EntityTarget::Program(EntityName::new("GAME")),
                "Farm"
            )),
            Follow::Renamed
        );
        assert_eq!(r.to_wire(), "Farm~Mark");
        assert_eq!(
            r.follow(&EntityChange::Deleted(point("Spot"))),
            Follow::Untouched
        );
        assert_eq!(
            r.follow(&EntityChange::Deleted(EntityTarget::Program(
                EntityName::new("farm")
            ))),
            Follow::Clear
        );
        assert_eq!(r, Point::Unset);

        let mut cell = Point::parse("Game~Grid@1,1-2,2");
        assert_eq!(cell.follow(&renamed(point("Grid"), "X")), Follow::Untouched);
        assert_eq!(
            cell.follow(&renamed(area("grid"), "Board")),
            Follow::Renamed
        );
        assert_eq!(cell.to_wire(), "Game~Board@1,1-2,2");

        let mut cells = Area::parse("Game~Grid@1,1+2,2");
        assert_eq!(
            cells.follow(&renamed(area("Grid"), "Board")),
            Follow::Renamed
        );
        assert_eq!(cells.to_wire(), "Game~Board@1,1+2,2");
        assert_eq!(
            cells.follow(&EntityChange::Deleted(area("BOARD"))),
            Follow::Clear
        );

        for mut r in [Point::parse("{v}"), Point::parse("Spot"), Point::Unset] {
            assert_eq!(
                r.follow(&EntityChange::Deleted(point("Spot"))),
                Follow::Untouched
            );
        }
        let mut r = Point::point("Game", "Spot");
        let macro_ = EntityTarget::Macro(EntityName::new("Spot"));
        assert_eq!(r.follow(&EntityChange::Deleted(macro_)), Follow::Untouched);
        let tag = EntityChange::TagRenamed {
            from: "Game".into(),
            to: "Quest".into(),
        };
        assert_eq!(r.follow(&tag), Follow::Untouched, "a tag is no program");
    }
}
