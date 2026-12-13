use super::*;
use crate::test_support::{action, failed, Harness};

use sqyre_next_domain::{ActionKind, EntityName, ScalarValue, SetVariable, VariableAssignment};
use sqyre_next_ports::test_support::Sent;

#[test]
fn a_path_stays_inside_the_variables_folder() {
    let dir = tempfile::tempdir().expect("dir");
    let base = dir.path();
    assert_eq!(
        confine(base, "a/b.txt").expect("inside"),
        base.join("a/b.txt")
    );
    assert_eq!(
        confine(base, "./a.txt").expect("inside"),
        base.join("a.txt")
    );
    assert!(matches!(
        confine(base, "../x"),
        Err(FileError::Outside { .. })
    ));
    assert!(matches!(
        confine(base, "/etc/passwd"),
        Err(FileError::Outside { .. })
    ));
    assert!(matches!(
        confine(base, "  "),
        Err(FileError::Outside { .. })
    ));
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_refused() {
    let dir = tempfile::tempdir().expect("dir");
    let outside = tempfile::tempdir().expect("outside");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).expect("link");
    assert!(matches!(
        confine(dir.path(), "out/x.txt"),
        Err(FileError::Link { .. })
    ));
}

#[test]
fn lines_drop_trailing_blanks_and_carriage_returns() {
    assert_eq!(lines("a\r\n\nb\n \n\n"), ["a", "", "b"]);
    assert!(lines("").is_empty());
}

fn save(destination: &str, append: bool, newline: bool) -> sqyre_next_domain::Action {
    action(ActionKind::SaveVariable(SaveVariable {
        variable_name: EntityName::new("Loot"),
        destination: destination.into(),
        append,
        append_newline: newline,
    }))
}

fn loot(value: &str) -> sqyre_next_domain::Action {
    action(ActionKind::SetVariable(SetVariable {
        assignments: vec![VariableAssignment::new(
            "Loot",
            ScalarValue::String(value.into()),
        )],
    }))
}

#[test]
fn save_variable_writes_the_clipboard_or_a_file_and_never_logs_the_value() {
    let dir = tempfile::tempdir().expect("dir");
    let mut h = Harness::new();
    h.variables_dir = Some(dir.path().to_path_buf());
    let to_clip = save("Clipboard", false, false);
    h.run(vec![
        loot("gold"),
        to_clip.clone(),
        save("out/loot.txt", false, false),
        loot("gem"),
        save("out/loot.txt", true, true),
        save("out/loot.txt", true, true),
    ])
    .expect("runs");
    assert_eq!(h.timeline.sent()[0], Sent::Clipboard("gold".into()));
    assert!(!h.lines(&to_clip).iter().any(|l| l.contains("gold")));
    let text = std::fs::read_to_string(dir.path().join("out/loot.txt")).expect("written");
    assert_eq!(text, "goldgem\ngem\n");
    h.run(vec![loot("new"), save("out/loot.txt", false, true)])
        .expect("overwrites");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out/loot.txt")).expect("written"),
        "new"
    );
}

#[test]
fn save_variable_without_a_folder_or_a_value_fails() {
    let h = Harness::new();
    let err = h
        .run(vec![loot("x"), save("a.txt", false, false)])
        .expect_err("no folder");
    assert!(matches!(
        failed(&err),
        crate::ActionError::File(FileError::NoFolder)
    ));
    let err = h
        .run(vec![save("clipboard", false, false)])
        .expect_err("unset");
    assert!(matches!(failed(&err), crate::ActionError::Unset { .. }));
    let dir = tempfile::tempdir().expect("dir");
    let mut h = Harness::new();
    h.variables_dir = Some(dir.path().to_path_buf());
    let err = h
        .run(vec![loot("x"), save("../a.txt", false, false)])
        .expect_err("outside");
    assert!(err.to_string().contains("Save"), "{err}");
}
