//! The kinds of named entity a program stores.

use crate::AtlasMemberKind;

/// Kind of named entity a program stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProgramEntityKind {
    Item,
    Point,
    SearchArea,
    Mask,
    Atlas,
}

impl ProgramEntityKind {
    /// Every kind, in the order listings walk them.
    pub const ALL: [Self; 5] = [
        Self::Item,
        Self::Point,
        Self::SearchArea,
        Self::Mask,
        Self::Atlas,
    ];

    /// Lowercase noun for messages ("search area").
    pub fn noun(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Point => "point",
            Self::SearchArea => "search area",
            Self::Mask => "mask",
            Self::Atlas => "atlas",
        }
    }

    /// Lowercase plural for messages ("search areas").
    pub fn plural(self) -> &'static str {
        match self {
            Self::Item => "items",
            Self::Point => "points",
            Self::SearchArea => "search areas",
            Self::Mask => "masks",
            Self::Atlas => "atlases",
        }
    }

    /// Title-case name for labels and headings ("Search Area").
    pub fn title(self) -> &'static str {
        match self {
            Self::Item => "Item",
            Self::Point => "Point",
            Self::SearchArea => "Search Area",
            Self::Mask => "Mask",
            Self::Atlas => "Atlas",
        }
    }

    /// Title-case plural for tabs and list headings ("Search Areas").
    pub fn title_plural(self) -> &'static str {
        match self {
            Self::Item => "Items",
            Self::Point => "Points",
            Self::SearchArea => "Search Areas",
            Self::Mask => "Masks",
            Self::Atlas => "Atlases",
        }
    }

    /// Whether this kind is stored per screen resolution.
    pub fn per_resolution(self) -> bool {
        matches!(self, Self::Point | Self::SearchArea)
    }

    /// The atlas member kind naming this entity, when atlases can hold it.
    pub fn atlas_member(self) -> Option<AtlasMemberKind> {
        match self {
            Self::Point => Some(AtlasMemberKind::Point),
            Self::SearchArea => Some(AtlasMemberKind::SearchArea),
            Self::Item | Self::Mask | Self::Atlas => None,
        }
    }
}

impl std::fmt::Display for ProgramEntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.noun())
    }
}
