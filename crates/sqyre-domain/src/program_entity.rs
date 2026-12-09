//! The kinds of named entity a program stores.

use crate::CoordKind;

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

    /// Lowercase noun for messages ("search area").
    pub fn noun(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Point => "point",
            Self::SearchArea => "search area",
            Self::Mask => "mask",
            Self::Atlas => "atlas",
            Self::OverlayButton => "overlay button",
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
            Self::OverlayButton => "overlay buttons",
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
            Self::OverlayButton => "Overlay Button",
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
            Self::OverlayButton => "Overlay Buttons",
        }
    }

    /// Whether this kind is stored per screen resolution.
    pub fn per_resolution(self) -> bool {
        matches!(self, Self::Point | Self::SearchArea)
    }

    /// The coordinate kind of this entity (points and search areas; what atlases hold).
    pub fn coord_kind(self) -> Option<CoordKind> {
        match self {
            Self::Point => Some(CoordKind::Point),
            Self::SearchArea => Some(CoordKind::SearchArea),
            Self::Item | Self::Mask | Self::Atlas | Self::OverlayButton => None,
        }
    }
}

impl std::fmt::Display for ProgramEntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.noun())
    }
}
