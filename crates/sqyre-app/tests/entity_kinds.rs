//! The Kinds table in `docs/examples/ui/entities.md` and
//! `sqyre_domain::EntityKind::ALL` name the same kinds, in the same order,
//! with the same owners. Headless: reads only repo files.

use sqyre_domain::{EntityKind, KindSpec};
use std::fs;
use std::path::Path;

/// `(kind, belongs to)` cells of each row of the map's Kinds table.
fn kinds_table() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/ui/entities.md");
    let map = fs::read_to_string(&path).expect("read entities.md");
    let table = map
        .split("### Kinds")
        .nth(1)
        .expect("entities.md has a Kinds section");
    table
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2) // header and separator
        .map(|row| {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            (cells[1].to_string(), cells[2].to_string())
        })
        .collect()
}

/// What the spec says a row's "Belongs to" cell must read as.
fn owner_cell_matches(spec: &KindSpec, cell: &str) -> bool {
    let per_resolution = cell.ends_with(", per screen resolution");
    let owner = cell.trim_end_matches(", per screen resolution");
    let expected = match spec.owner {
        None => "—".to_string(),
        Some(owner) => {
            let noun = owner.spec().noun;
            let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            format!("{article} {noun}")
        }
    };
    owner == expected && per_resolution == spec.per_resolution
}

#[test]
fn the_kinds_table_lists_every_entity_kind_with_its_owner() {
    let rows = kinds_table();
    let titles: Vec<&str> = rows.iter().map(|(kind, _)| kind.as_str()).collect();
    let expected: Vec<&str> = EntityKind::ALL.iter().map(|k| k.spec().title).collect();
    assert_eq!(titles, expected, "Kinds table rows vs EntityKind::ALL");
    for ((title, owner), kind) in rows.iter().zip(EntityKind::ALL) {
        assert!(
            owner_cell_matches(kind.spec(), owner),
            "{title}: belongs to {owner:?}, spec owner {:?}, per resolution {}",
            kind.spec().owner,
            kind.spec().per_resolution
        );
    }
}
