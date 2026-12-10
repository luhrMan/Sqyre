//! The kinds of named entity Sqyre stores, and the facts about each kind.

use crate::CoordKind;

/// What is true of every entity of one kind: how it is named in messages and
/// headings and how it is stored. [`EntityKind::spec`] is the one place these
/// facts are written.
#[derive(Debug, PartialEq, Eq)]
pub struct KindSpec {
    /// Lowercase noun for messages ("search area").
    pub noun: &'static str,
    /// Lowercase plural for messages ("search areas").
    pub plural: &'static str,
    /// Title-case name for labels and headings ("Search Area").
    pub title: &'static str,
    /// Title-case plural for tabs and list headings ("Search Areas").
    pub title_plural: &'static str,
    /// Stored per screen resolution.
    pub per_resolution: bool,
    /// The coordinate kind of this entity (points and search areas; what atlases hold).
    pub coord_kind: Option<CoordKind>,
}

impl KindSpec {
    const fn named(
        noun: &'static str,
        plural: &'static str,
        title: &'static str,
        title_plural: &'static str,
    ) -> Self {
        Self {
            noun,
            plural,
            title,
            title_plural,
            per_resolution: false,
            coord_kind: None,
        }
    }

    const fn coordinate(self, kind: CoordKind) -> Self {
        Self {
            per_resolution: true,
            coord_kind: Some(kind),
            ..self
        }
    }
}

const PROGRAM: KindSpec = KindSpec::named("program", "programs", "Program", "Programs");
const ITEM: KindSpec = KindSpec::named("item", "items", "Item", "Items");
const POINT: KindSpec =
    KindSpec::named("point", "points", "Point", "Points").coordinate(CoordKind::Point);
const SEARCH_AREA: KindSpec =
    KindSpec::named("search area", "search areas", "Search Area", "Search Areas")
        .coordinate(CoordKind::SearchArea);
const MASK: KindSpec = KindSpec::named("mask", "masks", "Mask", "Masks");
const ATLAS: KindSpec = KindSpec::named("atlas", "atlases", "Atlas", "Atlases");
const OVERLAY_BUTTON: KindSpec = KindSpec::named(
    "overlay button",
    "overlay buttons",
    "Overlay Button",
    "Overlay Buttons",
);

/// Kind of named entity a program stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProgramEntityKind {
    Item,
    Point,
    SearchArea,
    Mask,
    Atlas,
    /// An always-on-top button that starts the macro it is named after.
    OverlayButton,
}

impl ProgramEntityKind {
    /// Every kind, in the order listings walk them.
    pub const ALL: [Self; 6] = [
        Self::Item,
        Self::Point,
        Self::SearchArea,
        Self::Mask,
        Self::Atlas,
        Self::OverlayButton,
    ];

    /// The facts about this kind.
    pub const fn spec(self) -> &'static KindSpec {
        match self {
            Self::Item => &ITEM,
            Self::Point => &POINT,
            Self::SearchArea => &SEARCH_AREA,
            Self::Mask => &MASK,
            Self::Atlas => &ATLAS,
            Self::OverlayButton => &OVERLAY_BUTTON,
        }
    }
}

impl std::fmt::Display for ProgramEntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.spec().noun)
    }
}

/// Anything the catalog names: a program, or one of a program's entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Program,
    Of(ProgramEntityKind),
}

impl EntityKind {
    /// The facts about this kind.
    pub const fn spec(self) -> &'static KindSpec {
        match self {
            Self::Program => &PROGRAM,
            Self::Of(kind) => kind.spec(),
        }
    }
}

impl From<ProgramEntityKind> for EntityKind {
    fn from(kind: ProgramEntityKind) -> Self {
        Self::Of(kind)
    }
}

impl std::fmt::Display for EntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.spec().noun)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinate_kinds_are_the_per_resolution_kinds() {
        for kind in ProgramEntityKind::ALL {
            let spec = kind.spec();
            assert_eq!(spec.per_resolution, spec.coord_kind.is_some(), "{kind}");
        }
    }
}
