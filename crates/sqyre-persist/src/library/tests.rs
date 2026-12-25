use super::*;
use crate::{CommitError, EntryError, PersistError};
use sqyre_domain::{kind, EntityName, MacroMeta, NameKey};

/// A macro entry, as `db.yaml` holds it under its name.
const WAIT: &str = concat!(
    "    root:\n",
    "      type: loop\n",
    "      name: root\n",
    "      subactions:\n",
    "      - type: wait\n",
    "        time: 5\n",
    "    globaldelay: 0\n",
);

fn db(macros: &[(&str, &str)], programs: &str) -> String {
    let mut text = String::from("macros:\n");
    for (name, body) in macros {
        text.push_str(&format!("  {name}:\n{body}"));
    }
    text.push_str(programs);
    text
}

fn key(name: &str) -> NameKey {
    NameKey::of(name)
}

#[test]
fn a_missing_or_empty_db_is_an_empty_library() {
    let tmp = tempfile::tempdir().unwrap();
    let library = Library::load(&DataDir::at(tmp.path())).unwrap();
    assert!(library.macros().is_empty() && library.programs().is_empty());
    assert!(Library::from_yaml("").unwrap().macros().is_empty());
}

#[test]
fn a_macro_is_written_under_its_name_only_and_saves_byte_stable() {
    let text = db(&[("Farm", WAIT)], "programs: {}\n");
    let library = Library::from_yaml(&text).unwrap();
    assert_eq!(
        library.macros().name(&key("farm")).unwrap().as_str(),
        "Farm"
    );

    let saved = library.to_yaml().unwrap();
    assert!(!saved.contains("name: Farm"), "{saved}");
    assert_eq!(saved, text);
    assert_eq!(
        Library::from_yaml(&saved).unwrap().to_yaml().unwrap(),
        saved
    );
}

#[test]
fn load_reads_db_yaml_in_the_data_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    std::fs::write(data.db_file(), db(&[("Farm", WAIT)], "")).unwrap();
    assert!(Library::load(&data).unwrap().macro_(&key("FARM")).is_some());
}

#[test]
fn a_macro_that_does_not_load_survives_a_save_as_written() {
    let bad = "    root: { type: not_a_real_action }\n";
    let text = db(&[("Good", WAIT), ("Bad", bad)], "programs: {}\n");
    let library = Library::from_yaml(&text).unwrap();
    assert!(library.macro_(&key("Good")).is_some());
    let [broken] = library.broken_macros() else {
        panic!("one broken entry");
    };
    assert_eq!(broken.name().as_str(), "Bad");
    assert!(
        matches!(broken.error(), EntryError::Schema(_)),
        "{}",
        broken.error()
    );
    assert!(library.macro_holding(&key("bad")).is_some());

    let again = Library::from_yaml(&library.to_yaml().unwrap()).unwrap();
    assert_eq!(again.broken_macros().len(), 1);
    assert!(again.to_yaml().unwrap().contains("not_a_real_action"));
}

/// A macro that does not load keeps its name (entities.md): New takes
/// a counter past it, and renaming onto it is refused until a choice.
#[test]
fn a_macro_that_does_not_load_holds_its_name() {
    let bad = "    root: { type: not_a_real_action }\n";
    let text = db(&[("Good", WAIT), ("Bad", bad)], "programs: {}\n");
    let library = Library::from_yaml(&text).unwrap();

    let created = library
        .preview(&[crate::Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("bad"),
            MacroMeta::default(),
        )])
        .unwrap();
    let names: Vec<String> = created
        .library()
        .macros()
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert!(
        names.iter().any(|n| n == "bad 2"),
        "New counters past the broken name: {names:?}"
    );

    let good = library
        .target(library.macros().id(&key("Good")).unwrap())
        .unwrap();
    let err = library
        .preview(&[crate::Op::rename(
            good,
            EntityName::<kind::Macro>::new("bad"),
            None,
        )])
        .unwrap_err();
    assert!(matches!(err, CommitError::Taken(_)), "{err}");
}

#[test]
fn a_broken_entry_keeps_a_key_that_is_not_text() {
    let library = Library::from_yaml("macros:\n  1:\n    root: 2\n").unwrap();
    assert_eq!(library.broken_macros()[0].name().as_str(), "1");
    let saved = library.to_yaml().unwrap();
    assert!(saved.contains("\n  1:\n"), "{saved}");
}

#[test]
fn a_second_spelling_of_a_taken_name_does_not_load() {
    let text = db(&[("Farm", WAIT), ("farm", WAIT), ("' FARM'", WAIT)], "");
    let library = Library::from_yaml(&text).unwrap();
    assert_eq!(library.macros().len(), 1);
    let names: Vec<_> = library
        .broken_macros()
        .iter()
        .map(|b| b.name().as_str())
        .collect();
    assert_eq!(names, ["farm", " FARM"]);
    for b in library.broken_macros() {
        assert!(
            matches!(b.error(), EntryError::NameTaken { earlier } if earlier == "Farm"),
            "{}",
            b.error()
        );
    }
    let saved = library.to_yaml().unwrap();
    assert_eq!(Library::from_yaml(&saved).unwrap().broken_macros().len(), 2);
}

#[test]
fn names_are_looked_up_by_key() {
    let library = Library::from_yaml(&db(&[("Foo", WAIT)], "programs:\n  Game: {}\n")).unwrap();
    for (asked, found) in [("Foo", true), ("foo", true), (" FOO ", true), ("Fo", false)] {
        assert_eq!(library.macro_(&key(asked)).is_some(), found, "{asked:?}");
        assert_eq!(
            library.macro_holding(&key(asked)).is_some(),
            found,
            "{asked:?}"
        );
    }
    assert!(library.program(&key("GAME")).is_some());
    assert_eq!(
        library.program_holding(&key("game")).unwrap().as_str(),
        "Game"
    );
}

#[test]
fn a_name_written_inside_a_macro_entry_does_not_load() {
    let named = format!("    name: Farm\n{WAIT}");
    let library = Library::from_yaml(&db(&[("Farm", &named)], "")).unwrap();
    let EntryError::Schema(report) = library.broken_macros()[0].error() else {
        panic!("{:?}", library.broken_macros()[0].error());
    };
    assert_eq!(report.errors[0].path, "/name", "{}", report.summary());
}

#[test]
fn a_program_that_does_not_load_survives_and_holds_its_name() {
    let text = "macros: {}\nprograms:\n  Game:\n    processpath: /bin/game\n  Broken:\n    unknownkey: 1\n";
    let library = Library::from_yaml(text).unwrap();
    assert_eq!(
        library.program(&key("game")).unwrap().meta.process_path,
        "/bin/game"
    );
    assert_eq!(library.broken_programs()[0].name().as_str(), "Broken");
    assert!(library.program(&key("broken")).is_none());
    assert!(library.program_holding(&key("BROKEN")).is_some());
    let saved = library.to_yaml().unwrap();
    assert!(saved.contains("unknownkey: 1"), "{saved}");
}

#[test]
fn a_program_holding_two_spellings_of_an_item_loads_both() {
    let text = "programs:\n  Game:\n    items:\n      Bag: {}\n      bag: {}\n";
    let library = Library::from_yaml(text).unwrap();
    assert_eq!(
        library.program(&key("game")).unwrap().items.twins().len(),
        1
    );
}

/// Loading reads each item's icon files as its variants: `{item}~{variant}.png`
/// belongs to the item whose key the file's item part has, whatever its
/// spelling; other files are left on disk.
#[test]
fn loading_reads_each_items_icon_variants() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let text = concat!(
        "macros: {}\n",
        "programs:\n",
        "  Game:\n",
        "    items:\n",
        "      Bag: {}\n",
        "      Sword: {}\n",
    );
    std::fs::write(data.db_file(), text).unwrap();
    let folder = data.path().join("images/icons/Game");
    std::fs::create_dir_all(&folder).unwrap();
    for file in [
        "Bag~Original.png",
        "bag~Gold.png",
        "Bag~Gold~2.png",
        "Other.png",
        "Sword~Original.png",
    ] {
        std::fs::write(folder.join(file), b"png").unwrap();
    }

    let mut library = Library::load(&data).unwrap();
    library.scan_variants(&data).unwrap();

    let names = |item: &str| {
        let program = library.program(&key("game")).unwrap();
        let id = program.items.id(&key(item)).unwrap();
        library
            .variants(id)
            .unwrap()
            .iter()
            .map(|(name, ())| name.as_str().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("Bag"), ["Gold", "Original"]);
    assert_eq!(names("Sword"), ["Original"]);
}

/// The layout's public answers: an item's variant files under the
/// data dir in name order, and a mask's image when it is on disk.
#[test]
fn variant_files_and_mask_file_answer_the_layout() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let text = concat!(
        "macros: {}\n",
        "programs:\n",
        "  Game:\n",
        "    items:\n",
        "      Bag: {}\n",
        "    masks:\n",
        "      Shade: {}\n",
        "      Blank: {}\n",
        "    coordinates:\n",
        "      1920x1080:\n",
        "        searchareas:\n",
        "          Inv: { leftx: 0, topy: 0, rightx: 10, bottomy: 10 }\n",
    );
    std::fs::write(data.db_file(), text).unwrap();
    let icons = data.path().join("images/icons/Game");
    std::fs::create_dir_all(&icons).unwrap();
    for file in ["Bag~Original.png", "Bag~Gold.png"] {
        std::fs::write(icons.join(file), b"png").unwrap();
    }
    let masks = data.path().join("images/masks/Game");
    std::fs::create_dir_all(&masks).unwrap();
    std::fs::write(masks.join("Shade.png"), b"png").unwrap();

    let mut library = Library::load(&data).unwrap();
    library.scan_variants(&data).unwrap();

    let program = library.program(&key("game")).unwrap();
    let bag = program.items.id(&key("Bag")).unwrap();
    assert_eq!(
        library.variant_files(&data, bag),
        [
            data.path().join("images/icons/Game/Bag~Gold.png"),
            data.path().join("images/icons/Game/Bag~Original.png"),
        ]
    );
    assert_eq!(
        library.mask_file(&data, &key("game"), &key("Shade")),
        Some(data.path().join("images/masks/Game/Shade.png"))
    );
    assert_eq!(
        library.mask_file(&data, &key("game"), &key("Blank")),
        None,
        "a mask with no image on disk has no file"
    );
    assert_eq!(
        library.mask_file(&data, &key("game"), &key("Nope")),
        None,
        "an unknown mask has no file"
    );
    assert_eq!(
        library.process_icon_file(&data, &key("game")),
        None,
        "a program with no saved icon has no file"
    );
    let process = data.path().join("images/process");
    std::fs::create_dir_all(&process).unwrap();
    std::fs::write(process.join("Game.png"), b"png").unwrap();
    assert_eq!(
        library.process_icon_file(&data, &key("GAME")),
        Some(data.path().join("images/process/Game.png"))
    );
    assert_eq!(
        library.process_icon_file(&data, &key("Nope")),
        None,
        "an unknown program has no process icon"
    );
    assert_eq!(
        library.search_area_file(&data, &key("game"), &key("inv")),
        None,
        "a search area with no example image has no file"
    );
    let areas = data.path().join("images/SearchAreas/Game");
    std::fs::create_dir_all(&areas).unwrap();
    std::fs::write(areas.join("Inv.png"), b"png").unwrap();
    assert_eq!(
        library.search_area_file(&data, &key("game"), &key("inv")),
        Some(areas.join("Inv.png"))
    );
    assert_eq!(
        library.search_area_file(&data, &key("game"), &key("Nope")),
        None,
        "an unknown search area has no file"
    );
}

/// Two files naming one variant in two spellings: the first in sorted
/// order is the variant, and the other stays on disk.
#[test]
fn two_spellings_of_one_variant_load_the_first_in_sorted_order() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    let text = "macros: {}\nprograms:\n  Game:\n    items:\n      Bag: {}\n";
    std::fs::write(data.db_file(), text).unwrap();
    let folder = data.path().join("images/icons/Game");
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["Bag~gold.png", "Bag~Gold.png"] {
        std::fs::write(folder.join(file), file).unwrap();
    }

    let mut library = Library::load(&data).unwrap();
    library.scan_variants(&data).unwrap();

    let program = library.program(&key("game")).unwrap();
    let id = program.items.id(&key("bag")).unwrap();
    let names: Vec<_> = library
        .variants(id)
        .unwrap()
        .iter()
        .map(|(name, ())| name.as_str().to_string())
        .collect();
    assert_eq!(names, ["Gold"]);
    assert!(folder.join("Bag~gold.png").exists());
}

#[test]
fn a_db_that_is_not_a_db_does_not_load() {
    let not_a_db = [
        "macros: [unterminated",
        "- a list",
        "macros: [Farm]\n",
        "programs: Game\n",
        "macros: {}\nsettings: {}\n",
        "macros:\n  a: &x [1, 2, 3]\n  b: *x\n",
    ];
    for text in not_a_db {
        assert!(Library::from_yaml(text).is_err(), "{text:?} loaded");
    }
    let mut huge = String::from("macros: {}\n#");
    huge.push_str(&"x".repeat(crate::MAX_DB_YAML_BYTES));
    assert!(matches!(
        Library::from_yaml(&huge),
        Err(DbError::TooLarge { .. })
    ));
}

#[test]
fn a_db_that_cannot_be_read_names_its_file() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path());
    std::fs::create_dir(data.db_file()).unwrap();
    let err = Library::load(&data).unwrap_err();
    assert!(
        matches!(&err, PersistError::Io { path, .. } if *path == data.db_file()),
        "{err}"
    );
}

/// A macro that loads but fails its check (a Move with no point) is held,
/// and listed as unrunnable beside the broken entries.
#[test]
fn a_macro_that_loads_invalid_is_listed_as_unrunnable() {
    let nowhere = WAIT.replace("type: wait\n        time: 5", "type: move");
    let text = db(&[("Farm", WAIT), ("Nowhere", &nowhere)], "");
    let library = Library::from_yaml(&text).unwrap();

    let farm = library.macros().id(&key("farm")).unwrap();
    assert!(matches!(library.runnable(farm), Some(Ok(_))));
    let unrunnable: Vec<_> = library.unrunnable().collect();
    assert_eq!(unrunnable.len(), 1);
    let (name, error) = unrunnable[0];
    assert!(library.broken_macros().is_empty(), "it loaded");
    assert_eq!(name.as_str(), "Nowhere");
    assert_eq!(error.to_string(), "Mouse Move: set Point");
}
