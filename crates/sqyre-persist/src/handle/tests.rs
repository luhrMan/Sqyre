use super::*;
use crate::op::{InItem, InProgram, PngImage, Replace};
use crate::{Draft, Target};
use sqyre_domain::{kind, EntityName, MacroMeta, MousePath, NameKey, PathStep, TrackError};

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

/// What only a macro's row menu sets is saved in a form that loads again
/// (lists.md).
#[test]
fn a_favorite_with_its_hotkey_off_reloads_as_committed() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let live = LiveHolders {
        hotkey_tag_filters: &mut filters,
    };
    let meta = MacroMeta {
        hotkey_off: true,
        favorite: true,
        ..MacroMeta::default()
    };
    let bake = Op::create(EntityName::<kind::Macro>::new("Bake"), meta.clone());
    let writer = handle.writer().unwrap();
    let checked = writer.preview(vec![bake], &live).unwrap();
    checked.commit(live).unwrap();
    let reloaded = Library::load(&data).unwrap();
    let bake = reloaded.macro_(&key("bake")).expect("it loads");
    assert_eq!(bake.meta, meta);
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
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    std::fs::remove_dir_all(data.path()).unwrap();
    std::fs::write(data.path(), "not a folder").unwrap();
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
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

    std::fs::remove_file(data.path()).unwrap();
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

const PROGRAM: &str = "macros: {}\nprograms:\n  Game:\n    items:\n      Bag: {}\n";

fn live(filters: &mut Vec<TagName>) -> LiveHolders<'_> {
    LiveHolders {
        hotkey_tag_filters: filters,
    }
}

/// The op committed, refused never.
fn commit(writer: &mut Writer, filters: &mut Vec<TagName>, ops: Vec<Op>) {
    let held = live(filters);
    writer.preview(ops, &held).unwrap().commit(held).unwrap();
}

/// The item Bag of program Game.
fn bag_of(handle: &LibraryHandle) -> Target<kind::Item> {
    let program = handle.library().programs().id(&key("Game")).unwrap();
    let id = handle
        .library()
        .programs()
        .by_id(program)
        .unwrap()
        .1
        .items
        .id(&key("Bag"))
        .unwrap();
    handle.library().target(id).unwrap()
}

fn variant(library: &Library, item: Target<kind::Item>, name: &str) -> Target<kind::Variant> {
    let id = library.variants(item.id()).unwrap().id(&key(name)).unwrap();
    library.target(id).unwrap()
}

fn new_variant(item: Target<kind::Item>, name: &str, png: &[u8]) -> Op {
    Op::create(
        InItem {
            item,
            name: EntityName::new(name),
            overwrite: false,
        },
        PngImage::png(png.to_vec()),
    )
}

fn content(data: &DataDir, relative: &str) -> Option<Vec<u8>> {
    std::fs::read(data.path().join(relative)).ok()
}

/// Every file under `data`, relative to it, with its bytes: `db.yaml` and
/// `trash/` left out.
fn listing(data: &DataDir) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
        entries.sort_by_key(|entry| entry.path());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if relative == "db.yaml" || relative == "trash" || relative.starts_with("trash/") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(data.path(), data.path(), &mut out);
    out
}

/// Whether a file under this commit's trash has `relative`'s tail and the
/// bytes.
fn trashed(data: &DataDir, relative: &str, bytes: &[u8]) -> bool {
    let Ok(entries) = std::fs::read_dir(data.path().join("trash")) else {
        return false;
    };
    entries
        .filter_map(|entry| entry.ok())
        .any(|entry| std::fs::read(entry.path().join(relative)).is_ok_and(|found| found == bytes))
}

/// An item's first variant is Original, whatever name the New gives; the
/// rest are written under their names. Rename, duplicate and delete move
/// their files, and undo puts each one back.
#[test]
fn a_variants_file_is_written_renamed_duplicated_and_deleted_and_undo_restores_it() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let bag = bag_of(&handle);
    let mut filters = no_live();
    let empty = listing(&data);
    let writer = handle.writer().unwrap();

    commit(writer, &mut filters, vec![new_variant(bag, "Gold", b"one")]);
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Original.png").as_deref(),
        Some(&b"one"[..])
    );
    assert!(writer
        .library()
        .variants(bag.id())
        .unwrap()
        .contains(&key("Original")));
    assert!(!writer
        .library()
        .variants(bag.id())
        .unwrap()
        .contains(&key("Gold")));

    commit(
        writer,
        &mut filters,
        vec![new_variant(bag, "Gold", b"gold")],
    );
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Gold.png").as_deref(),
        Some(&b"gold"[..])
    );

    let gold = variant(writer.library(), bag, "Gold");
    commit(
        writer,
        &mut filters,
        vec![Op::rename(gold, EntityName::new("Shiny"), None)],
    );
    assert!(content(&data, "images/icons/Game/Bag~Gold.png").is_none());
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Shiny.png").as_deref(),
        Some(&b"gold"[..])
    );

    let shiny = variant(writer.library(), bag, "Shiny");
    commit(writer, &mut filters, vec![Op::duplicate(shiny)]);
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Shiny 2.png").as_deref(),
        Some(&b"gold"[..])
    );

    let copy = variant(writer.library(), bag, "Shiny 2");
    commit(writer, &mut filters, vec![Op::delete(copy)]);
    assert!(content(&data, "images/icons/Game/Bag~Shiny 2.png").is_none());
    assert!(trashed(&data, "images/icons/Game/Bag~Shiny 2.png", b"gold"));

    for _ in 0..5 {
        writer.undo(live(&mut filters)).unwrap();
    }
    assert_eq!(listing(&data), empty);
    assert!(writer
        .library()
        .variants(bag.id())
        .is_none_or(|variants| variants.is_empty()));
}

/// A New under a taken name replaces that variant's image when it says
/// overwrite: the old bytes wait in the trash, and undo brings them back.
#[test]
fn overwriting_a_variants_image_puts_the_old_bytes_in_the_trash_and_undo_restores_them() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let bag = bag_of(&handle);
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    commit(
        writer,
        &mut filters,
        vec![new_variant(bag, "Original", b"one")],
    );

    let overwrite = Op::create(
        InItem {
            item: bag,
            name: EntityName::new("Original"),
            overwrite: true,
        },
        PngImage::png(b"two".to_vec()),
    );
    let checked = writer
        .preview(vec![overwrite], &live(&mut filters))
        .unwrap();
    let goes: Vec<_> = checked.report().files().collect();
    assert_eq!(
        goes,
        [std::path::Path::new("images/icons/Game/Bag~Original.png")]
    );
    checked.commit(live(&mut filters)).unwrap();
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Original.png").as_deref(),
        Some(&b"two"[..])
    );
    assert!(trashed(&data, "images/icons/Game/Bag~Original.png", b"one"));

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Original.png").as_deref(),
        Some(&b"one"[..])
    );

    let taken = writer
        .preview(
            vec![new_variant(bag, "Original", b"three")],
            &live(&mut filters),
        )
        .unwrap_err();
    assert!(matches!(taken, CommitError::Taken(_)), "{taken}");
}

/// A program's process icon is set, replaced and removed through the
/// door beside its binding: the old bytes wait in the trash, undo
/// walks each step back, and a rename afterwards moves what is left.
#[test]
fn a_programs_icon_is_set_replaced_and_removed_and_undo_restores_it() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    let game = writer.library().programs().id(&key("Game")).unwrap();
    let target = writer.library().target(game).unwrap();
    let file = "images/process/Game.png";
    assert!(content(&data, file).is_none(), "no icon yet");

    commit(
        writer,
        &mut filters,
        vec![Op::set_program_icon(
            target,
            Some(PngImage::png(b"one".to_vec())),
        )],
    );
    assert_eq!(content(&data, file).as_deref(), Some(&b"one"[..]));

    commit(
        writer,
        &mut filters,
        vec![Op::set_program_icon(
            target,
            Some(PngImage::png(b"two".to_vec())),
        )],
    );
    assert_eq!(content(&data, file).as_deref(), Some(&b"two"[..]));
    assert!(trashed(&data, file, b"one"), "the replaced bytes wait");

    commit(
        writer,
        &mut filters,
        vec![Op::set_program_icon(target, None)],
    );
    assert!(content(&data, file).is_none(), "removing takes the file");
    assert!(trashed(&data, file, b"two"));

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(
        content(&data, file).as_deref(),
        Some(&b"two"[..]),
        "undo removal"
    );
    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(
        content(&data, file).as_deref(),
        Some(&b"one"[..]),
        "undo replace"
    );
    writer.undo(live(&mut filters)).unwrap();
    assert!(content(&data, file).is_none(), "undo set");
}

/// A mouse path's steps are its file, and `db.yaml` holds its name alone.
/// The file follows the path through every change, and undo puts it back.
#[test]
fn a_mouse_paths_file_follows_it_and_undo_restores_it() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let empty = listing(&data);
    let writer = handle.writer().unwrap();
    let game = writer.library().programs().id(&key("Game")).unwrap();
    let path = |ms| MousePath {
        track: Ok([PathStep { ms, dx: 3, dy: -1 }].into()),
    };
    let named = |library: &Library, name: &str| {
        let paths = &library.program(&key("Game")).unwrap().mouse_paths;
        library.target(paths.id(&key(name)).unwrap()).unwrap()
    };
    let place = InProgram {
        program: writer.library().target(game).unwrap(),
        at: (),
        name: EntityName::new("Open"),
    };
    commit(writer, &mut filters, vec![Op::create(place, path(8))]);
    let text = |name: &str| {
        content(&data, &format!("paths/Game/{name}.csv")).map(|b| String::from_utf8(b).unwrap())
    };
    assert_eq!(text("Open").as_deref(), Some("ms,dx,dy\n8,3,-1\n"));

    let open = named(writer.library(), "Open");
    let mut draft = writer.library().draft::<MousePath>(open).unwrap();
    draft.value = path(9);
    commit(writer, &mut filters, vec![Op::update(draft)]);
    assert_eq!(text("Open").as_deref(), Some("ms,dx,dy\n9,3,-1\n"));
    assert!(trashed(&data, "paths/Game/Open.csv", b"ms,dx,dy\n8,3,-1\n"));

    commit(writer, &mut filters, vec![Op::duplicate(open)]);
    assert_eq!(text("Open 2"), text("Open"));
    let rename = Op::rename(open, EntityName::new("Shut"), None);
    commit(writer, &mut filters, vec![rename]);
    assert_eq!(text("Open"), None);

    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(!saved.contains("track"), "{saved}");
    let reloaded = LibraryHandle::load(&data);
    for name in ["Shut", "Open 2"] {
        let target = named(reloaded.library(), name);
        let read = reloaded.library().draft::<MousePath>(target).unwrap();
        assert_eq!(read.value, path(9), "{name}");
    }

    let shut = named(writer.library(), "Shut");
    commit(writer, &mut filters, vec![Op::delete(shut)]);
    assert_eq!(text("Shut"), None);
    for _ in 0..5 {
        writer.undo(live(&mut filters)).unwrap();
    }
    assert_eq!(listing(&data), empty);
}

/// A path whose file gives no steps says why, the rest loads, and saving the
/// path leaves the file as it is.
#[test]
fn a_mouse_path_without_a_readable_file_says_why_and_keeps_the_file() {
    let db = "macros: {}\nprograms:\n  Game:\n    mousepaths:\n      Bad: {}\n      Gone: {}\n";
    let (_tmp, data) = data_with(db);
    let bad = data.path().join("paths/Game/Bad.csv");
    std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
    std::fs::write(&bad, "ms,dx,dy\n1,2\n").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let writer = handle.writer().unwrap();
    let paths = &writer.library().program(&key("Game")).unwrap().mouse_paths;
    let track = |name: &str| paths.get(&key(name)).unwrap().track.clone();
    assert_eq!(track("Bad"), Err(TrackError::Line { line: 2 }));
    assert_eq!(track("Gone"), Err(TrackError::Missing));

    let target = paths.id(&key("Bad")).unwrap();
    let target = writer.library().target(target).unwrap();
    let draft = writer.library().draft::<MousePath>(target).unwrap();
    commit(writer, &mut no_live(), vec![Op::update(draft)]);
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "ms,dx,dy\n1,2\n");
}

/// Original can't be renamed or deleted, and an item keeps its last variant,
/// loaded from disk without one.
#[test]
fn original_is_fixed_and_an_items_last_variant_is_kept() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let bag = bag_of(&handle);
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    commit(
        writer,
        &mut filters,
        vec![new_variant(bag, "Original", b"one")],
    );

    let original = variant(writer.library(), bag, "Original");
    let err = writer
        .preview(vec![Op::delete(original)], &live(&mut filters))
        .unwrap_err();
    assert!(matches!(err, CommitError::Fixed(_)), "{err}");

    let (_tmp2, only_gold) = data_with(PROGRAM);
    let icons = only_gold.path().join("images/icons/Game");
    std::fs::create_dir_all(&icons).unwrap();
    std::fs::write(icons.join("Bag~Gold.png"), b"gold").unwrap();
    let mut handle = LibraryHandle::load(&only_gold);
    let only_gold_bag = bag_of(&handle);
    let gold = variant(handle.library(), only_gold_bag, "Gold");
    let writer = handle.writer().unwrap();
    let err = writer
        .preview(vec![Op::delete(gold)], &live(&mut filters))
        .unwrap_err();
    assert!(matches!(err, CommitError::LastVariant(_)), "{err}");
}

/// Renaming a program moves its icon folders and its process icon; undo
/// moves them back.
#[test]
fn renaming_a_program_moves_its_icons_and_process_icon_and_undo_moves_them_back() {
    let (_tmp, data) = data_with(PROGRAM);
    std::fs::create_dir_all(data.path().join("images/icons/Game")).unwrap();
    std::fs::write(
        data.path().join("images/icons/Game/Bag~Original.png"),
        b"one",
    )
    .unwrap();
    std::fs::create_dir_all(data.path().join("images/process")).unwrap();
    std::fs::write(data.path().join("images/process/Game.png"), b"icon").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let game = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().target(game).unwrap();
    let mut filters = no_live();
    let before = listing(&data);
    let writer = handle.writer().unwrap();

    commit(
        writer,
        &mut filters,
        vec![Op::rename(game, EntityName::new("Quest"), None)],
    );
    assert_eq!(
        content(&data, "images/icons/Quest/Bag~Original.png").as_deref(),
        Some(&b"one"[..])
    );
    assert_eq!(
        content(&data, "images/process/Quest.png").as_deref(),
        Some(&b"icon"[..])
    );
    assert!(content(&data, "images/icons/Game/Bag~Original.png").is_none());

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(listing(&data), before);
}

/// Duplicating a program copies its icon folders and its process icon;
/// undo takes the copies away.
#[test]
fn duplicating_a_program_copies_its_files_and_undo_takes_them_away() {
    let (_tmp, data) = data_with(PROGRAM);
    let files = [
        ("images/icons/Game/Bag~Original.png", "one"),
        ("images/process/Game.png", "icon"),
    ];
    for (file, bytes) in files {
        let path = data.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let mut handle = LibraryHandle::load(&data);
    let game = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().target(game).unwrap();
    let mut filters = no_live();
    let before = listing(&data);
    let writer = handle.writer().unwrap();

    commit(writer, &mut filters, vec![Op::duplicate(game)]);
    let copy = writer
        .library()
        .programs()
        .iter()
        .map(|(name, _)| name.as_str())
        .find(|name| *name != "Game")
        .unwrap()
        .to_string();
    for (file, bytes) in files {
        assert_eq!(content(&data, file).as_deref(), Some(bytes.as_bytes()));
        let copied = file.replace("Game", &copy);
        assert_eq!(content(&data, &copied).as_deref(), Some(bytes.as_bytes()));
    }

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(listing(&data), before);
}

/// Renaming an item moves its variant files; undo moves them back.
#[test]
fn renaming_an_item_moves_its_variant_files_and_undo_moves_them_back() {
    let (_tmp, data) = data_with(PROGRAM);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let bag = bag_of(&handle);
    let writer = handle.writer().unwrap();
    commit(
        writer,
        &mut filters,
        vec![new_variant(bag, "Gold", b"gold")],
    );
    let before = listing(&data);

    commit(
        writer,
        &mut filters,
        vec![Op::rename(bag, EntityName::new("Sack"), None)],
    );
    assert_eq!(
        content(&data, "images/icons/Game/Sack~Original.png").as_deref(),
        Some(&b"gold"[..]),
        "the variant file followed the item"
    );
    assert!(content(&data, "images/icons/Game/Bag~Original.png").is_none());

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(listing(&data), before);
}

/// A search area's image follows its rename and delete (delete to the
/// trash); undo restores it. An image an older version kept for a mask
/// is left where it is.
#[test]
fn a_search_areas_image_follows_rename_delete_and_undo_and_a_masks_stays() {
    let text = "macros: {}\nprograms:\n  Game:\n    masks:\n      Round: {}\n    coordinates:\n      1920x1080:\n        searchareas:\n          Inv: { leftx: 0, topy: 0, rightx: 10, bottomy: 10 }\n";
    let (_tmp, data) = data_with(text);
    let old = "images/masks/Game/Round.png";
    std::fs::create_dir_all(data.path().join("images/masks/Game")).unwrap();
    std::fs::write(data.path().join(old), b"mask").unwrap();
    std::fs::create_dir_all(data.path().join("images/SearchAreas/Game")).unwrap();
    std::fs::write(data.path().join("images/SearchAreas/Game/Inv.png"), b"area").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let game_id = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().program(&key("Game")).unwrap().clone();
    let mask_id = game.masks.id(&key("Round")).unwrap();
    let mask = handle.library().target(mask_id).unwrap();
    let area_id = game
        .coordinates
        .values()
        .next()
        .unwrap()
        .search_areas
        .id(&key("Inv"))
        .unwrap();
    let area = handle.library().target(area_id).unwrap();
    let mut filters = no_live();
    let before = listing(&data);
    let writer = handle.writer().unwrap();

    commit(
        writer,
        &mut filters,
        vec![
            Op::rename(area, EntityName::new("Bank"), None),
            Op::rename(mask, EntityName::new("Oval"), None),
        ],
    );
    let image = "images/SearchAreas/Game/Bank.png";
    assert_eq!(content(&data, image).as_deref(), Some(&b"area"[..]));

    commit(
        writer,
        &mut filters,
        vec![Op::delete(area), Op::delete(mask)],
    );
    assert!(content(&data, image).is_none());
    assert!(trashed(&data, image, b"area"));

    let game = writer.library().target(game_id).unwrap();
    commit(writer, &mut filters, vec![Op::delete(game)]);
    assert_eq!(content(&data, old).as_deref(), Some(&b"mask"[..]));

    for _ in 0..3 {
        writer.undo(live(&mut filters)).unwrap();
    }
    assert_eq!(listing(&data), before);
}

/// Deleting a program trashes its folders and process icon; undo
/// brings them back.
#[test]
fn deleting_a_program_trashes_its_files_and_undo_restores_them() {
    let (_tmp, data) = data_with(PROGRAM);
    std::fs::create_dir_all(data.path().join("images/icons/Game")).unwrap();
    std::fs::write(
        data.path().join("images/icons/Game/Bag~Original.png"),
        b"one",
    )
    .unwrap();
    std::fs::create_dir_all(data.path().join("images/process")).unwrap();
    std::fs::write(data.path().join("images/process/Game.png"), b"icon").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let game = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().target(game).unwrap();
    let mut filters = no_live();
    let before = listing(&data);
    let writer = handle.writer().unwrap();

    commit(writer, &mut filters, vec![Op::delete(game)]);
    assert!(content(&data, "images/icons/Game/Bag~Original.png").is_none());
    assert!(content(&data, "images/process/Game.png").is_none());
    assert!(trashed(&data, "images/icons/Game/Bag~Original.png", b"one"));
    assert!(trashed(&data, "images/process/Game.png", b"icon"));

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(listing(&data), before);
}

/// A file step that fails changes nothing: the folder moves before it are
/// undone, `db.yaml` is untouched and the library does not change.
#[test]
fn a_failed_file_step_moves_every_file_back_and_saves_nothing() {
    let (_tmp, data) = data_with(PROGRAM);
    std::fs::create_dir_all(data.path().join("images/icons/Game")).unwrap();
    std::fs::write(
        data.path().join("images/icons/Game/Bag~Original.png"),
        b"one",
    )
    .unwrap();
    std::fs::create_dir_all(data.path().join("images/process")).unwrap();
    std::fs::write(data.path().join("images/process/Game.png"), b"icon").unwrap();
    let db = std::fs::read(data.db_file()).unwrap();
    let mut handle = LibraryHandle::load(&data);
    let game = handle.library().programs().id(&key("Game")).unwrap();
    let game = handle.library().target(game).unwrap();
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    // `images/icons/Quest` is a file: the folder move cannot take the name.
    std::fs::write(data.path().join("images/icons/Quest"), b"in the way").unwrap();
    let before = listing(&data);

    let err = writer
        .preview(
            vec![Op::rename(
                game,
                EntityName::new("Quest"),
                Some(Replace::Clear),
            )],
            &live(&mut filters),
        )
        .unwrap()
        .commit(live(&mut filters))
        .unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(listing(&data), before);
    assert_eq!(std::fs::read(data.db_file()).unwrap(), db);
    assert!(writer.library().program(&key("quest")).is_none());
}

/// A `db.yaml` save that fails after the files moved puts them back.
#[test]
fn a_failed_save_after_the_files_moved_puts_them_back() {
    let (_tmp, data) = data_with(PROGRAM);
    let icons = data.path().join("images/icons/Game");
    std::fs::create_dir_all(&icons).unwrap();
    std::fs::write(icons.join("Bag~Original.png"), b"one").unwrap();
    std::fs::write(icons.join("Bag~Gold.png"), b"gold").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let bag = bag_of(&handle);
    let gold = variant(handle.library(), bag, "Gold");
    let mut filters = no_live();
    let writer = handle.writer().unwrap();

    // `db.yaml` is a folder: the save cannot replace it.
    std::fs::remove_file(data.db_file()).unwrap();
    std::fs::create_dir_all(data.db_file()).unwrap();

    let err = writer
        .preview(
            vec![Op::rename(gold, EntityName::new("Shiny"), None)],
            &live(&mut filters),
        )
        .unwrap()
        .commit(live(&mut filters))
        .unwrap_err();
    assert!(
        err.to_string().starts_with("the library was not saved"),
        "{err}"
    );
    assert_eq!(
        content(&data, "images/icons/Game/Bag~Gold.png").as_deref(),
        Some(&b"gold"[..])
    );
    assert!(content(&data, "images/icons/Game/Bag~Shiny.png").is_none());
    assert!(writer
        .library()
        .variants(bag.id())
        .unwrap()
        .contains(&key("Gold")));
}

/// A broken macro is deleted through the door by name, as one undoable
/// commit; a name no broken entry holds is refused in preview.
#[test]
fn a_broken_macro_deletes_by_name_through_the_door() {
    let (_tmp, data) = data_with(
        "macros:\n  Good:\n    root:\n      type: loop\n      name: root\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
    );
    let mut handle = LibraryHandle::load(&data);
    assert_eq!(handle.library().broken_macros().len(), 1);
    let mut filters: Vec<TagName> = Vec::new();
    let held = live(&mut filters);
    let writer = handle.writer().unwrap();
    let checked = writer
        .preview(vec![Op::delete_broken_macro(EntityName::new("Bad"))], &held)
        .unwrap();
    assert_eq!(checked.report().changes().len(), 1);
    checked.commit(held).unwrap();
    assert!(handle.library().broken_macros().is_empty());
    assert!(handle.library().macro_(&key("Good")).is_some());
    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(!saved.contains("not_a_real_action"), "{saved}");
    // Undo brings the broken entry back, as written.
    let held = live(&mut filters);
    handle.writer().unwrap().undo(held).unwrap();
    assert_eq!(handle.library().broken_macros().len(), 1);
    // A loaded macro is not deleted by the broken door.
    let held = live(&mut filters);
    assert!(handle
        .writer()
        .unwrap()
        .preview(
            vec![Op::delete_broken_macro(EntityName::new("Good"))],
            &held,
        )
        .is_err());
}

/// A broken program is deleted by name like a broken macro, and undo brings
/// it back; a loaded program's name is refused.
#[test]
fn a_broken_program_deletes_by_name_through_the_door() {
    let (_tmp, data) = data_with(
        "macros: {}\nprograms:\n  Good:\n    processpath: /bin/good\n  Bad:\n    unknownkey: 1\n",
    );
    let mut handle = LibraryHandle::load(&data);
    assert_eq!(handle.library().broken_programs().len(), 1);
    let mut filters: Vec<TagName> = Vec::new();
    let held = live(&mut filters);
    let delete = |name: &str| vec![Op::delete_broken_program(EntityName::new(name))];
    let writer = handle.writer().unwrap();
    assert!(writer.preview(delete("Good"), &held).is_err());
    let checked = writer.preview(delete("Bad"), &held).unwrap();
    checked.commit(held).unwrap();
    assert!(handle.library().broken_programs().is_empty());
    assert!(handle.library().program(&key("Good")).is_some());
    let held = live(&mut filters);
    handle.writer().unwrap().undo(held).unwrap();
    assert_eq!(handle.library().broken_programs().len(), 1);
}

const LOOP: &str = "{ root: { type: loop, name: root } }";

/// Farm, which Caller runs, beside entries whose names are other spellings
/// of its own.
fn twins() -> String {
    format!(
        "macros:\n  Caller:\n    root:\n      type: loop\n      name: root\n      subactions:\n      - type: runmacro\n        macroname: Farm\n  Farm: {LOOP}\n  farm: {LOOP}\n  FARM: {LOOP}\nprograms: {{}}\n"
    )
}

fn broken_names(library: &Library) -> Vec<&str> {
    let broken = library.broken_macros().iter();
    broken.map(|b| b.name().as_str()).collect()
}

#[test]
fn a_twin_that_does_not_load_goes_alone_and_stays_when_the_other_goes() {
    let (_tmp, data) = data_with(&twins());
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    assert_eq!(broken_names(handle.library()), ["farm", "FARM"]);
    let writer = &mut handle.writer().unwrap();
    let delete = Op::delete_broken_macro(EntityName::new("FARM"));
    commit(writer, &mut filters, vec![delete]);
    assert_eq!(broken_names(writer.library()), ["farm"]);
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(saved.contains("macroname: Farm"), "{saved}");

    let farm = writer.library().target::<kind::Macro>(farm).unwrap();
    commit(writer, &mut filters, vec![Op::delete(farm)]);
    assert_eq!(broken_names(writer.library()), ["farm"]);
    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(saved.contains("\n  farm:"), "{saved}");
    assert!(!saved.contains("macroname: Farm"), "{saved}");
}

#[test]
fn a_program_twin_that_does_not_load_goes_without_the_others_files() {
    let (_tmp, data) = data_with("macros: {}\nprograms:\n  Game: {}\n  game: {}\n");
    let icon = data.path().join("images/icons/game/Bag~Original.png");
    std::fs::create_dir_all(icon.parent().unwrap()).unwrap();
    std::fs::write(&icon, b"bag").unwrap();
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let writer = &mut handle.writer().unwrap();
    let delete = Op::delete_broken_program(EntityName::new("game"));
    commit(writer, &mut filters, vec![delete]);
    assert!(writer.library().broken_programs().is_empty());
    assert!(writer.library().program(&key("Game")).is_some());
    assert!(icon.exists());
}

/// `db.yaml` holds one entry under each key, so a rename to the very
/// spelling of an entry that does not load asks before it takes its place.
#[test]
fn a_rename_onto_a_twins_spelling_asks_first() {
    let (_tmp, data) = data_with(&twins());
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let writer = &mut handle.writer().unwrap();
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let farm = writer.library().target::<kind::Macro>(farm).unwrap();
    let rename = |replace| vec![Op::rename(farm, EntityName::new("farm"), replace)];
    let held = live(&mut filters);
    assert!(matches!(
        writer.preview(rename(None), &held),
        Err(CommitError::Taken(_))
    ));
    commit(writer, &mut filters, rename(Some(Replace::Overwrite)));
    assert_eq!(broken_names(writer.library()), ["FARM"]);
    let again = LibraryHandle::load(&data);
    assert!(again.library().macro_(&key("farm")).is_some());
    assert_eq!(again.library().macros().len(), 2);
}

/// Saving a macro's document leaves its twins, and keeps its name.
#[test]
fn a_document_replaces_only_the_entry_it_was_read_from() {
    let document = |from: &str, to: &str| {
        vec![Op::replace_macro_document(
            Some(EntityName::new(from)),
            EntityName::new(to),
            sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )]
    };
    for (from, to, names, broken) in [
        ("Farm", "Farm", vec!["Caller", "Farm"], vec!["farm", "FARM"]),
        ("farm", "Barn", vec!["Barn", "Caller", "Farm"], vec!["FARM"]),
    ] {
        let (_tmp, data) = data_with(&twins());
        let mut handle = LibraryHandle::load(&data);
        let mut filters = no_live();
        let writer = &mut handle.writer().unwrap();
        commit(writer, &mut filters, document(from, to));
        let library = writer.library();
        let found: Vec<&str> = library.macros().iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(found, names, "{from}");
        assert_eq!(broken_names(library), broken, "{from}");
        let saved = std::fs::read_to_string(data.db_file()).unwrap();
        assert!(saved.contains("macroname: Farm"), "{saved}");
    }
}

/// A whole-document replace repairs a broken macro in one commit:
/// the broken entry goes, the fixed macro loads, undo restores it.
#[test]
fn a_broken_macro_is_replaced_by_its_document() {
    let (_tmp, data) =
        data_with("macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n");
    let mut handle = LibraryHandle::load(&data);
    assert_eq!(handle.library().broken_macros().len(), 1);
    let fixed = sqyre_domain::Macro::with_meta(MacroMeta::default());
    let mut filters: Vec<TagName> = Vec::new();
    let held = live(&mut filters);
    handle
        .writer()
        .unwrap()
        .preview(
            vec![Op::replace_macro_document(
                Some(EntityName::new("Bad")),
                EntityName::new("Bad"),
                fixed,
            )],
            &held,
        )
        .unwrap()
        .commit(held)
        .unwrap();
    assert!(handle.library().broken_macros().is_empty());
    let id = handle.library().macros().id(&key("Bad")).unwrap();
    assert!(
        matches!(handle.library().runnable(id), Some(Ok(_))),
        "the fixed macro runs"
    );
    let held = live(&mut filters);
    handle.writer().unwrap().undo(held).unwrap();
    assert_eq!(
        handle.library().broken_macros().len(),
        1,
        "undo restores the broken entry as written"
    );
}

/// Replacing under a new name renames like a rename: references follow.
#[test]
fn a_document_replace_under_a_new_name_follows_references() {
    let (_tmp, data) = data_with(
        "macros:\n  Good:\n    root:\n      type: loop\n      name: root\n  Caller:\n    root:\n      type: loop\n      name: root\n      subactions:\n      - type: runmacro\n        macroname: Good\nprograms: {}\n",
    );
    let mut handle = LibraryHandle::load(&data);
    assert!(handle.library().macro_(&key("Caller")).is_some());
    let mut filters: Vec<TagName> = Vec::new();
    let held = live(&mut filters);
    handle
        .writer()
        .unwrap()
        .preview(
            vec![Op::replace_macro_document(
                Some(EntityName::new("Good")),
                EntityName::new("Great"),
                sqyre_domain::Macro::with_meta(MacroMeta::default()),
            )],
            &held,
        )
        .unwrap()
        .commit(held)
        .unwrap();
    assert!(handle.library().macro_(&key("Good")).is_none());
    assert!(handle.library().macro_(&key("Great")).is_some());
    let saved = std::fs::read_to_string(data.db_file()).unwrap();
    assert!(saved.contains("macroname: Great"), "{saved}");
    assert!(!saved.contains("macroname: Good"), "{saved}");
}

/// An import (no replaced macro) uniquifies a taken name free.
#[test]
fn a_document_import_uniquifies_a_taken_name() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let mut filters: Vec<TagName> = Vec::new();
    let held = live(&mut filters);
    handle
        .writer()
        .unwrap()
        .preview(
            vec![Op::replace_macro_document(
                None,
                EntityName::new("Farm"),
                sqyre_domain::Macro::with_meta(MacroMeta::default()),
            )],
            &held,
        )
        .unwrap()
        .commit(held)
        .unwrap();
    assert!(handle.library().macro_(&key("Farm")).is_some());
    let imported: Vec<String> = handle
        .library()
        .macros()
        .entries()
        .map(|(_, name, _)| name.as_str().to_string())
        .filter(|name| name != "Farm")
        .collect();
    assert_eq!(imported.len(), 1, "one uniquified import: {imported:?}");
}

const DB_GENERAL: &str = r#"macros:
  Farm:
    root:
      type: loop
      name: root
programs:
  General: {}
"#;

#[test]
fn ensure_quick_access_hub_creates_repairs_and_then_leaves_it_alone() {
    let (_tmp, data) = data_with(DB_GENERAL);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let hub_key = key("Quick Access Hub");

    let writer = handle.writer().unwrap();
    assert!(
        writer.ensure_quick_access_hub(live(&mut filters)).unwrap(),
        "first ensure creates the hub"
    );
    let hub = writer
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .get(&hub_key)
        .expect("hub seeded")
        .clone();
    assert_eq!(hub.icon, "sqyre-brand");
    assert!(!writer.ensure_quick_access_hub(live(&mut filters)).unwrap());

    // A tampered face is repaired through the door.
    let target = writer
        .library()
        .target(
            writer
                .library()
                .program(&key("General"))
                .unwrap()
                .overlay_buttons
                .id(&hub_key)
                .unwrap(),
        )
        .unwrap();
    let mut draft: crate::Draft<sqyre_domain::OverlayButton> =
        writer.library().draft(target).unwrap();
    draft.value.icon = "play".into();
    writer
        .preview(vec![Op::update(draft)], &live(&mut filters))
        .unwrap()
        .commit(live(&mut filters))
        .unwrap();
    assert!(writer.ensure_quick_access_hub(live(&mut filters)).unwrap());
    let hub = writer
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .get(&hub_key)
        .unwrap();
    assert_eq!(hub.icon, "sqyre-brand", "locked face repaired");
    assert!(!writer.ensure_quick_access_hub(live(&mut filters)).unwrap());

    // A failed save reports as SeedHubError::Save and changes nothing.
    let mut tampered: crate::Draft<sqyre_domain::OverlayButton> =
        writer.library().draft(target).unwrap();
    tampered.value.icon = "play".into();
    writer
        .preview(vec![Op::update(tampered)], &live(&mut filters))
        .unwrap()
        .commit(live(&mut filters))
        .unwrap();
    std::fs::remove_dir_all(data.path()).unwrap();
    std::fs::write(data.path(), "not a folder").unwrap();
    let err = writer
        .ensure_quick_access_hub(live(&mut filters))
        .unwrap_err();
    assert!(matches!(err, SeedHubError::Save(_)), "{err}");
    let hub = writer
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .get(&hub_key)
        .unwrap();
    assert_eq!(hub.icon, "play", "a failed save changes nothing");
}

#[test]
fn seed_hub_errors_keep_their_causes() {
    let preview: SeedHubError = CommitError::NotFound(sqyre_domain::EntityKind::Program).into();
    assert!(matches!(preview, SeedHubError::Preview(_)));
    assert!(
        preview.to_string().contains("not in the library"),
        "{preview}"
    );
}

#[test]
fn ensure_quick_access_hub_without_general_is_a_no_op() {
    let (_tmp, data) = data_with(DB);
    let mut handle = LibraryHandle::load(&data);
    let mut filters = no_live();
    let writer = handle.writer().unwrap();
    assert!(!writer.ensure_quick_access_hub(live(&mut filters)).unwrap());
    assert!(writer.library().program(&key("General")).is_none());
}

/// A save writes only what changed anew, and the file is still the one the
/// whole library gives, whatever YAML has to quote or break into lines.
#[test]
fn a_save_after_each_change_is_the_whole_library_written_anew() {
    let long = "x".repeat(200);
    let typed = |text: &str| {
        let text = serde_yaml::to_string(text).unwrap();
        let text = text.trim_end().replace('\n', "\n          ");
        format!("\n    root:\n      type: loop\n      name: root\n      subactions:\n      - type: type\n        text: {text}\n")
    };
    let mut db = String::from("macros:\n");
    for (name, text) in [
        ("Farm", "a\n\n"),
        ("'12'", "- # not a comment\n  indented"),
        ("'yes'", "  leading\nlines \n"),
        ("'a: b'", "\n"),
        (long.as_str(), "é “quoted” \t"),
    ] {
        db.push_str(&format!("  {name}:{}", typed(text)));
    }
    db.push_str("  Bad: { root: { type: nothing, text: \"a\\n\\n\" } }\n");
    db.push_str("programs:\n  Game:\n    tags: [Game/raid]\n    items:\n      Bag: {}\n");
    let (_tmp, data) = data_with(&db);
    let mut handle = LibraryHandle::load(&data);
    assert_eq!(handle.library().macros().len(), 5);
    assert_eq!(handle.library().broken_macros().len(), 1);
    let check = |writer: &Writer, after: &str| {
        let saved = std::fs::read_to_string(data.db_file()).unwrap();
        assert_eq!(saved, writer.library().to_yaml().unwrap(), "{after}");
        let whole: serde_yaml::Value = serde_yaml::from_str(&saved).unwrap();
        assert_eq!(saved, serde_yaml::to_string(&whole).unwrap(), "{after}");
    };
    let bag = bag_of(&handle);
    let mut filters = no_live();
    let writer = &mut handle.writer().unwrap();
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let farm = writer.library().target::<kind::Macro>(farm).unwrap();
    let mut meta: Draft<MacroMeta> = writer.library().draft(farm).unwrap();
    meta.value.mouse_delay = 7;
    for (after, op) in [
        ("edit", Op::update(meta)),
        ("add", new_macro("Another")),
        ("item", Op::rename(bag, EntityName::new("Sack"), None)),
        ("case", Op::rename(farm, EntityName::new("FARM"), None)),
        ("delete", Op::delete(farm)),
        ("broken", Op::delete_broken_macro(EntityName::new("Bad"))),
    ] {
        commit(writer, &mut filters, vec![op]);
        check(writer, after);
    }
    for _ in 0..6 {
        writer.undo(live(&mut filters)).unwrap();
        check(writer, "undo");
    }
    assert_eq!(writer.library().broken_macros().len(), 1);
    for _ in 0..6 {
        writer.redo(live(&mut filters)).unwrap();
        check(writer, "redo");
    }
}
