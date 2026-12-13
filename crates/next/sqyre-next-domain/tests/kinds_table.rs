//! The Kinds table in `docs/examples/ui/entities.md` and
//! `EntityKind::ALL` name the same kinds, in the same order, with the
//! same owners and the same changes. Headless: reads only repo files.

use sqyre_next_domain::{EntityKind, KindSpec};
use std::path::Path;

/// One row of the table under `heading`, its cells keyed by column header.
struct Row(Vec<(String, String)>);

impl Row {
    fn cell(&self, column: &str) -> &str {
        self.0
            .iter()
            .find(|(header, _)| header == column)
            .map(|(_, cell)| cell.as_str())
            .unwrap_or_else(|| panic!("the Kinds table has a {column} column"))
    }
}

fn cells(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
    trimmed.split('|').map(|c| c.trim().to_string()).collect()
}

fn table(map: &str, heading: &str) -> Vec<Row> {
    let mut lines = map
        .split(heading)
        .nth(1)
        .unwrap_or_else(|| panic!("entities.md has a {heading} section"))
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'));
    let headers = cells(lines.next().expect("a header row"));
    lines
        .skip(1) // separator
        .map(|line| Row(headers.iter().cloned().zip(cells(line)).collect()))
        .collect()
}

/// Whether a row's "Belongs to" cell reads as `spec` says.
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

fn rows() -> Vec<Row> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/examples/ui/entities.md");
    let map = std::fs::read_to_string(&path).expect("read entities.md");
    table(&map, "### Kinds")
}

#[test]
fn the_kinds_table_lists_every_entity_kind_with_its_owner() {
    let rows = rows();
    let titles: Vec<&str> = rows.iter().map(|row| row.cell("Kind")).collect();
    let expected: Vec<&str> = EntityKind::ALL.iter().map(|k| k.spec().title).collect();
    assert_eq!(titles, expected, "Kinds table rows vs EntityKind::ALL");
    for (row, kind) in rows.iter().zip(EntityKind::ALL) {
        let owner = row.cell("Belongs to");
        assert!(
            owner_cell_matches(kind.spec(), owner),
            "{kind}: belongs to {owner:?}, spec owner {:?}",
            kind.spec().owner
        );
    }
}

#[test]
fn the_kinds_table_lists_the_changes_each_kind_allows() {
    for (row, kind) in rows().iter().zip(EntityKind::ALL) {
        let expected: Vec<&str> = kind.ops().iter().map(|op| op.label()).collect();
        assert_eq!(row.cell("Changes"), expected.join(", "), "{kind}");
    }
}
