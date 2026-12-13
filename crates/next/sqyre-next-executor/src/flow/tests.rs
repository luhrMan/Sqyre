use crate::test_support::{action, failed, Harness};
use crate::ActionError;
use sqyre_next_domain::{
    Action, ActionKind, CoordRef, EntityName, ForEachCell, ForEachRow, ListColumn, ScalarValue,
    SetVariable, VariableAssignment,
};

fn append(name: &str, text: &str) -> Action {
    action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            name,
            ScalarValue::String(text.into()),
        )],
    }))
}

fn column(source: &str, out: &str, is_file: bool, skip_blank_lines: bool) -> ListColumn {
    ListColumn {
        source: source.into(),
        output_var: EntityName::new(out),
        is_file,
        skip_blank_lines,
    }
}

fn rows(sources: Vec<ListColumn>, start: ScalarValue, end: ScalarValue) -> Action {
    action(ActionKind::ForEachRow(ForEachRow {
        name: "rows".into(),
        sources,
        start_row: start,
        end_row: end,
        subactions: vec![append("Seen", "{Seen}{Row}of{RowCount}={A}{B};")],
    }))
}

#[test]
fn for_each_row_writes_each_sources_line_and_the_row_builtins() {
    let h = Harness::new();
    h.run(vec![
        append("Seen", ""),
        rows(
            vec![
                column("x\ny\nz\n\n", "A", false, false),
                column("1\n2\n3\n4", "B", false, false),
            ],
            ScalarValue::Null,
            ScalarValue::String(String::new()),
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("Seen").as_deref(), Some("1of3=x1;2of3=y2;3of3=z3;"));
}

#[test]
fn for_each_row_keeps_its_bounds_inside_the_lines_and_skips_blanks_when_asked() {
    let h = Harness::new();
    h.run(vec![
        append("Seen", ""),
        append("B", "_"),
        rows(
            vec![column("a\n\nb\nc", "A", false, true)],
            ScalarValue::Int(2),
            ScalarValue::Int(99),
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("Seen").as_deref(), Some("2of3=b_;3of3=c_;"));
    h.run(vec![
        append("Seen", "none"),
        rows(
            vec![column("a", "A", false, false)],
            ScalarValue::Int(3),
            ScalarValue::Int(2),
        ),
    ])
    .expect("an empty range runs nothing");
    assert_eq!(h.var("Seen").as_deref(), Some("none"));
}

#[test]
fn for_each_row_reads_files_and_refuses_a_short_source() {
    let dir = tempfile::tempdir().expect("dir");
    std::fs::write(dir.path().join("names.txt"), "Ann\nBo\n").expect("write");
    let mut h = Harness::new();
    h.variables_dir = Some(dir.path().to_path_buf());
    h.run(vec![
        append("Seen", ""),
        append("B", ""),
        rows(
            vec![column("names.txt", "A", true, false)],
            ScalarValue::Null,
            ScalarValue::Null,
        ),
    ])
    .expect("runs");
    assert_eq!(h.var("Seen").as_deref(), Some("1of2=Ann;2of2=Bo;"));
    let err = h
        .run(vec![rows(
            vec![
                column("names.txt", "A", true, false),
                column("only", "B", false, false),
            ],
            ScalarValue::Null,
            ScalarValue::Null,
        )])
        .expect_err("short");
    assert!(
        matches!(
            failed(&err),
            ActionError::ShortRowSource {
                index: 2,
                lines: 1,
                need: 2
            }
        ),
        "{err:?}"
    );
}

#[test]
fn for_each_cell_sets_each_cells_centre_and_edges() {
    let mut h = Harness::new();
    h.program("Game", &[], &[("Bag", (0, 0, 40, 20), (2, 2))]);
    h.run(vec![
        append("Seen", ""),
        action(ActionKind::ForEachCell(ForEachCell {
            name: "cells".into(),
            cells: CoordRef::parse("Game~Bag@1,2+2,1"),
            subactions: vec![append(
                "Seen",
                "{Seen}{CellRow},{CellCol}@{CellX},{CellY}[{CellLeft},{CellTop},{CellRight},{CellBottom}]of{CellCount};",
            )],
        })),
    ])
    .expect("runs");
    assert_eq!(
        h.var("Seen").as_deref(),
        Some("1,2@30,5[20,0,40,10]of2;2,1@10,15[0,10,20,20]of2;")
    );
}
