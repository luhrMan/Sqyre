//! One program's named entities as pickers, suggestions and the AI prompt list them.

use sqyre_domain::ProgramEntityKind;
use sqyre_persist::ProgramData;
use std::collections::BTreeMap;

/// How the UI names each [`ProgramEntityKind`].
pub(crate) trait EntityKindText {
    /// Singular label ("Search Area").
    fn label(self) -> &'static str;
    /// Plural label ("Search areas").
    fn plural(self) -> &'static str;
}

impl EntityKindText for ProgramEntityKind {
    fn label(self) -> &'static str {
        match self {
            Self::Item => "Item",
            Self::Point => "Point",
            Self::SearchArea => "Search Area",
            Self::Mask => "Mask",
            Self::Atlas => "Atlas",
        }
    }

    fn plural(self) -> &'static str {
        match self {
            Self::Item => "Items",
            Self::Point => "Points",
            Self::SearchArea => "Search areas",
            Self::Mask => "Masks",
            Self::Atlas => "Atlases",
        }
    }
}

/// One named entity: the map `key` it is stored under and the label shown for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CatalogEntity<'a> {
    pub(crate) key: &'a str,
    pub(crate) label: &'a str,
}

/// `name` unless blank, else the map `key` the entity is stored under.
pub(crate) fn entity_label<'a>(name: &'a str, key: &'a str) -> &'a str {
    if name.trim().is_empty() {
        key
    } else {
        name
    }
}

/// `prog`'s entities of `kind` in key order; points and search areas come from
/// resolution bucket `res` (see [`ProgramData::points_for`]).
pub(crate) fn program_entities<'a>(
    prog: &'a ProgramData,
    res: &str,
    kind: ProgramEntityKind,
) -> Vec<CatalogEntity<'a>> {
    fn list<'a, T>(
        map: Option<&'a BTreeMap<String, T>>,
        name: impl Fn(&'a T) -> &'a str,
    ) -> Vec<CatalogEntity<'a>> {
        map.into_iter()
            .flatten()
            .map(|(key, v)| CatalogEntity {
                key,
                label: entity_label(name(v), key),
            })
            .collect()
    }
    match kind {
        ProgramEntityKind::Item => list(Some(&prog.items), |v| &v.name),
        ProgramEntityKind::Point => list(prog.points_for(res), |v| &v.name),
        ProgramEntityKind::SearchArea => list(prog.search_areas_for(res), |v| &v.name),
        ProgramEntityKind::Mask => list(Some(&prog.masks), |v| &v.name),
        ProgramEntityKind::Atlas => list(Some(&prog.atlases), |v| &v.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_persist::{ProgramItem, ProgramPoint};

    #[test]
    fn blank_names_fall_back_to_the_key() {
        assert_eq!(entity_label("  ", "key"), "key");
        assert_eq!(entity_label("Name", "key"), "Name");
    }

    #[test]
    fn program_entities_lists_one_kind_in_key_order() {
        let mut prog = ProgramData::default();
        for (key, name) in [("b", ""), ("a", "Apple")] {
            prog.items.insert(
                key.into(),
                ProgramItem {
                    name: name.into(),
                    ..ProgramItem::default()
                },
            );
        }
        prog.points.entry("1x1".into()).or_default().insert(
            "p".into(),
            ProgramPoint {
                name: "Pt".into(),
                ..ProgramPoint::default()
            },
        );
        let items = program_entities(&prog, "1x1", ProgramEntityKind::Item);
        assert_eq!(
            items,
            [
                CatalogEntity {
                    key: "a",
                    label: "Apple"
                },
                CatalogEntity {
                    key: "b",
                    label: "b"
                },
            ]
        );
        let points = program_entities(&prog, "9x9", ProgramEntityKind::Point);
        assert_eq!(
            points,
            [CatalogEntity {
                key: "p",
                label: "Pt"
            }]
        );
        assert!(program_entities(&prog, "1x1", ProgramEntityKind::Mask).is_empty());
    }
}
