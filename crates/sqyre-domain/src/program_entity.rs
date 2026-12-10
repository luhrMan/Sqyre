//! The kinds of named entity Sqyre stores, and the facts about each kind.

use crate::{CoordKind, QUICK_ACCESS_HUB_NAME, TEMPORARY_PROGRAM};

/// How a name of a kind is checked (`sqyre_validate::validate_name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRule {
    /// A single safe file-name component without the `~` catalog delimiter:
    /// the name may become a file or folder under `images/`.
    FileName,
    /// Any non-empty name: the entity is named after another (an overlay
    /// button after its macro).
    NamedAfterAnother,
}

/// A name no user may give an entity of a kind: Sqyre creates the entity
/// that holds it.
#[derive(Debug, PartialEq, Eq)]
pub struct ReservedName {
    pub name: &'static str,
    /// What holds the name, for messages ("the Quick Access hub").
    pub held_by: &'static str,
}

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
    /// The kind an entity of this kind belongs to; `None` for top-level kinds.
    pub owner: Option<EntityKind>,
    /// How a name is checked.
    pub name_rule: NameRule,
    /// Names only Sqyre gives.
    pub reserved: &'static [ReservedName],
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
            owner: None,
            name_rule: NameRule::FileName,
            reserved: &[],
        }
    }

    const fn reserving(self, reserved: &'static [ReservedName]) -> Self {
        Self { reserved, ..self }
    }

    const fn named_after_another(self) -> Self {
        Self {
            name_rule: NameRule::NamedAfterAnother,
            ..self
        }
    }

    /// The reservation holding `name`, if any.
    pub fn reservation(&self, name: &str) -> Option<&'static ReservedName> {
        self.reserved.iter().find(|r| r.name == name)
    }

    const fn of(self, owner: EntityKind) -> Self {
        Self {
            owner: Some(owner),
            ..self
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

const IN_PROGRAM: EntityKind = EntityKind::Program;

/// Overlay buttons are named after their macro, and the hub's button holds
/// this name, so no macro may take it.
const MACRO: KindSpec =
    KindSpec::named("macro", "macros", "Macro", "Macros").reserving(&[ReservedName {
        name: QUICK_ACCESS_HUB_NAME,
        held_by: "the Quick Access hub",
    }]);
const PROGRAM: KindSpec =
    KindSpec::named("program", "programs", "Program", "Programs").reserving(&[ReservedName {
        name: TEMPORARY_PROGRAM,
        held_by: "recording",
    }]);
const ITEM: KindSpec = KindSpec::named("item", "items", "Item", "Items").of(IN_PROGRAM);
const POINT: KindSpec = KindSpec::named("point", "points", "Point", "Points")
    .of(IN_PROGRAM)
    .coordinate(CoordKind::Point);
const SEARCH_AREA: KindSpec =
    KindSpec::named("search area", "search areas", "Search Area", "Search Areas")
        .of(IN_PROGRAM)
        .coordinate(CoordKind::SearchArea);
const MASK: KindSpec = KindSpec::named("mask", "masks", "Mask", "Masks").of(IN_PROGRAM);
const ATLAS: KindSpec = KindSpec::named("atlas", "atlases", "Atlas", "Atlases").of(IN_PROGRAM);
const OVERLAY_BUTTON: KindSpec = KindSpec::named(
    "overlay button",
    "overlay buttons",
    "Overlay Button",
    "Overlay Buttons",
)
.of(IN_PROGRAM)
.named_after_another();
const VARIANT: KindSpec = KindSpec::named(
    "icon variant",
    "icon variants",
    "Icon Variant",
    "Icon Variants",
)
.of(EntityKind::Of(ProgramEntityKind::Item));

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

/// Anything Sqyre stores under a name: a macro, a program, one of a
/// program's entities, or an item's icon variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Macro,
    Program,
    Of(ProgramEntityKind),
    /// One image of an item; the item's files are its variants.
    Variant,
}

impl EntityKind {
    /// Every kind, in the order the Example Map's Kinds table lists them.
    pub const ALL: [Self; 9] = [
        Self::Macro,
        Self::Program,
        Self::Of(ProgramEntityKind::Item),
        Self::Of(ProgramEntityKind::Point),
        Self::Of(ProgramEntityKind::SearchArea),
        Self::Of(ProgramEntityKind::Mask),
        Self::Of(ProgramEntityKind::Atlas),
        Self::Of(ProgramEntityKind::OverlayButton),
        Self::Variant,
    ];

    /// The facts about this kind.
    pub const fn spec(self) -> &'static KindSpec {
        match self {
            Self::Macro => &MACRO,
            Self::Program => &PROGRAM,
            Self::Of(kind) => kind.spec(),
            Self::Variant => &VARIANT,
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
    fn all_lists_every_program_entity_kind_once() {
        for kind in ProgramEntityKind::ALL {
            let n = EntityKind::ALL
                .iter()
                .filter(|k| **k == EntityKind::Of(kind))
                .count();
            assert_eq!(n, 1, "{kind}");
        }
    }

    #[test]
    fn coordinate_kinds_are_the_per_resolution_kinds() {
        for kind in ProgramEntityKind::ALL {
            let spec = kind.spec();
            assert_eq!(spec.per_resolution, spec.coord_kind.is_some(), "{kind}");
        }
    }
}
