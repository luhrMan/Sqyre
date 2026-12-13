use super::*;
use crate::op::Replace;
use sqyre_next_domain::{kind, EntityName, MacroMeta, NameKey};

const DB: &str = r#"macros:
  Farm:
    root:
      type: loop
      name: root
programs:
  Game:
    tags: [Game/raid]
"#;

fn key(name: &str) -> NameKey {
    NameKey::of(name)
}

fn data_with(text: &str) -> (tempfile::TempDir, DataDir) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    data.create().unwrap();
    std::fs::write(data.db_file(), text).unwrap();
    (tmp, data)
}

fn new_macro(name: &str) -> Op {
    Op::create(EntityName::<kind::Macro>::new(name), MacroMeta::default())
}

fn no_live() -> Vec<TagName> {
    Vec::new()
}

#[test]
fn a_commit_saves_db_yaml_and_the_library_reloads_as_committed() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let checked = writer.preview(vec![new_macro("Bake")], &live).unwrap();
    assert!(checked.report().changes().is_empty());
    checked.commit(live).unwrap();
    assert!(handle.library().macro_(&key("bake")).is_some());
    let reloaded = Library::load(&data).unwrap();
    assert!(reloaded.macro_(&key("bake")).is_some());
    assert_eq!(
        reloaded.to_yaml().unwrap(),
        handle.library().to_yaml().unwrap()
    );
}

#[test]
fn a_preview_changes_nothing_until_it_is_committed() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let writer = handle.writer().unwrap();
    let checked = writer.preview(vec![new_macro("Bake")], &live).unwrap();
    assert!(checked.library().macro_(&key("bake")).is_some());
    drop(checked);
    assert!(handle.library().macro_(&key("bake")).is_none());
    assert_eq!(std::fs::read_to_string(data.db_file()).unwrap(), DB);
}

#[test]
fn a_refused_op_commits_nothing() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let farm = handle.library().macros().id(&key("Farm")).unwrap();
    let farm = handle.library().target(farm).unwrap();
    let mut filters = no_live();
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let writer = handle.writer().unwrap();
    let err = writer
        .preview(
            vec![
                new_macro("Bake"),
                Op::rename(farm, EntityName::new("bake"), None),
            ],
            &live,
        )
        .unwrap_err();
    assert!(matches!(err, CommitError::Taken(_)), "{err}");
    assert!(handle.library().macro_(&key("bake")).is_none());
}

#[test]
fn when_the_save_fails_nothing_changes_and_the_failure_is_kept_until_a_save_succeeds() {
    let (tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let blocked = DataDir::at(tmp.path().join("a-file"));
    std::fs::write(blocked.path(), "not a folder").unwrap();
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    writer.set_saves(Saves::To(blocked));
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let err = writer
        .preview(vec![new_macro("Bake")], &live)
        .unwrap()
        .commit(live)
        .unwrap_err();
    assert!(
        err.to_string().starts_with("the library was not saved"),
        "{err}"
    );
    assert!(writer.save_error().is_some());
    assert!(
        writer.library().macro_(&key("bake")).is_none(),
        "nothing changed"
    );

    writer.set_saves(Saves::To(data.clone()));
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    writer
        .preview(vec![new_macro("Bake")], &live)
        .unwrap()
        .commit(live)
        .unwrap();
    assert!(writer.save_error().is_none());
    assert!(writer.library().macro_(&key("bake")).is_some());
}

#[test]
fn a_library_that_did_not_load_has_no_writer_and_is_not_saved_over() {
    let (_tmp, data) = data_with("macros: [not, a, mapping]\n");
    let mut handle = LibraryHandle::load(&data);
    assert!(handle.load_error().is_some());
    assert!(handle.writer().is_none());
    assert!(handle.library().macros().is_empty());
    assert_eq!(
        std::fs::read_to_string(data.db_file()).unwrap(),
        "macros: [not, a, mapping]\n"
    );
}

#[test]
fn live_tag_filters_follow_a_program_rename_and_show_in_its_preview() {
    let library = Library::from_yaml(DB).unwrap();
    let mut handle = LibraryHandle::writable(library, Saves::Never);
    let game = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().target(game).unwrap();
    let mut filters = vec![TagName::new("game/raid"), TagName::new("Other")];
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let writer = handle.writer().unwrap();
    let checked = writer
        .preview(
            vec![Op::rename(
                game,
                EntityName::new("Quest"),
                Some(Replace::Clear),
            )],
            &live,
        )
        .unwrap();
    let lines: Vec<String> = checked
        .report()
        .edits()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        lines,
        [
            "program “Quest” — tag “Game/raid”",
            "hotkey tag filters — tag “game/raid”",
        ]
    );
    checked.commit(live).unwrap();
    assert_eq!(filters, [TagName::new("Quest/raid"), TagName::new("Other")]);
}
