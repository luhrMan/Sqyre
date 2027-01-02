use super::*;
use std::collections::BTreeMap;

fn program(name: &str) -> EntityName<kind::Program> {
    EntityName::new(name)
}

fn data() -> (tempfile::TempDir, DataDir) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    data.create().unwrap();
    (tmp, data)
}

/// Every file and folder under `root`, with file contents, the trash
/// folder left out.
fn listing(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let dir = root.join(at);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let rel = at.join(&name);
            if rel.components().next()
                == Some(Component::Normal(std::ffi::OsStr::new(TRASH_FOLDER)))
            {
                continue;
            }
            let path = root.join(&rel);
            if path.is_dir() {
                out.insert(rel.clone(), None);
                walk(root, &rel, out);
            } else {
                out.insert(rel, Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, Path::new(""), &mut out);
    out
}

fn write(data: &DataDir, path: &str, bytes: &[u8]) {
    let path = data.path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn trash(data: &DataDir) -> TrashDir {
    TrashDir::for_commit(data)
}

#[test]
fn every_kind_has_the_file_its_layout_names() {
    let game = program("Game");
    let expected: [(EntityKind, &str, Option<&str>); 12] = [
        (EntityKind::Macro, "Inv", None),
        (EntityKind::Action, "Inv", None),
        (EntityKind::Variable, "Inv", None),
        (EntityKind::Program, "Game", Some("images/process/Game.png")),
        (EntityKind::Of(ProgramEntityKind::Item), "Inv", None),
        (EntityKind::Of(ProgramEntityKind::Point), "Inv", None),
        (
            EntityKind::Of(ProgramEntityKind::SearchArea),
            "Inv",
            Some("images/SearchAreas/Game/Inv.png"),
        ),
        (
            EntityKind::Of(ProgramEntityKind::MousePath),
            "Inv",
            Some("paths/Game/Inv.csv"),
        ),
        (EntityKind::Of(ProgramEntityKind::Mask), "Mask", None),
        (EntityKind::Of(ProgramEntityKind::Atlas), "Inv", None),
        (
            EntityKind::Of(ProgramEntityKind::OverlayButton),
            "Inv",
            None,
        ),
        (EntityKind::Variant, "Inv", None),
    ];
    for (kind, name, path) in expected {
        assert_eq!(
            entity_file(kind, &game, name).as_deref(),
            path.map(Path::new),
            "{kind}"
        );
    }
    assert_eq!(
        variant_file(&game, "Bag", "Gold"),
        Path::new("images/icons/Game/Bag~Gold.png")
    );
    assert_eq!(
        program_files(&game),
        [
            PathBuf::from("images/icons/Game"),
            PathBuf::from("images/SearchAreas/Game"),
            PathBuf::from("paths/Game"),
            PathBuf::from("images/process/Game.png"),
        ]
    );
}

#[test]
fn an_unsafe_path_component_is_refused() {
    let base = Path::new("/data");
    for bad in ["../x", "/x", "a/../b", ""] {
        assert!(
            matches!(
                confined_join(base, Path::new(bad)),
                Err(FileError::Unsafe { .. })
            ),
            "{bad:?}"
        );
    }
    assert_eq!(
        confined_join(base, Path::new("images/SearchAreas/Game/M.png")).unwrap(),
        Path::new("/data/images/SearchAreas/Game/M.png")
    );
}

#[test]
fn each_step_kind_moves_and_reversing_the_moves_puts_the_folder_back() {
    let (_tmp, data) = data();
    write(&data, "images/icons/Game/Bag~Original.png", b"bag");
    write(&data, "images/SearchAreas/Game/Inv.png", b"area");
    write(&data, "images/process/Game.png", b"icon");
    let before = listing(data.path());
    let steps = [
        FileStep::Move {
            from: PathBuf::from("images/SearchAreas/Game/Inv.png"),
            to: PathBuf::from("images/SearchAreas/Game/Bank.png"),
            required: true,
        },
        FileStep::Move {
            from: PathBuf::from("images/icons/Game"),
            to: PathBuf::from("images/icons/Quest"),
            required: false,
        },
        FileStep::Write {
            to: PathBuf::from("images/icons/Quest/Sword~Original.png"),
            bytes: Arc::from(&b"sword"[..]),
        },
        FileStep::Copy {
            from: PathBuf::from("images/process/Game.png"),
            to: PathBuf::from("images/process/Quest.png"),
            required: true,
        },
        FileStep::Trash {
            path: PathBuf::from("images/process/Game.png"),
            required: true,
        },
    ];
    let moved = carry_out(&data, &trash(&data), &steps).unwrap();
    assert!(!data.path().join("images/process/Game.png").exists());
    assert_eq!(
        std::fs::read(data.path().join("images/icons/Quest/Bag~Original.png")).unwrap(),
        b"bag"
    );
    assert_eq!(
        std::fs::read(data.path().join("images/icons/Quest/Sword~Original.png")).unwrap(),
        b"sword"
    );
    reverse_moves(&moved).unwrap();
    assert_eq!(listing(data.path()), before);
}

#[test]
fn a_failing_step_puts_back_what_the_earlier_ones_moved() {
    let (_tmp, data) = data();
    write(&data, "images/SearchAreas/Game/Inv.png", b"area");
    write(&data, "images/SearchAreas/Game/not-a-folder", b"file");
    let before = listing(data.path());
    let steps = [
        FileStep::Move {
            from: PathBuf::from("images/SearchAreas/Game/Inv.png"),
            to: PathBuf::from("images/SearchAreas/Game/Bank.png"),
            required: true,
        },
        FileStep::Move {
            from: PathBuf::from("images/SearchAreas/Game/Bank.png"),
            to: PathBuf::from("images/SearchAreas/Game/not-a-folder/Bank.png"),
            required: true,
        },
    ];
    assert!(carry_out(&data, &trash(&data), &steps).is_err());
    assert_eq!(listing(data.path()), before);
}

#[test]
fn a_required_move_of_a_missing_file_fails_and_an_optional_one_is_skipped() {
    let (_tmp, data) = data();
    let missing = || FileStep::Move {
        from: PathBuf::from("images/SearchAreas/Game/Missing.png"),
        to: PathBuf::from("images/SearchAreas/Game/Other.png"),
        required: true,
    };
    assert!(matches!(
        carry_out(&data, &trash(&data), &[missing()]),
        Err(FileError::Missing { .. })
    ));
    assert!(carry_out(
        &data,
        &trash(&data),
        &[FileStep::Move {
            from: PathBuf::from("images/SearchAreas/Game/Missing.png"),
            to: PathBuf::from("images/SearchAreas/Game/Other.png"),
            required: false,
        }]
    )
    .unwrap()
    .is_empty());
    assert!(matches!(
        carry_out(
            &data,
            &trash(&data),
            &[FileStep::Trash {
                path: PathBuf::from("images/SearchAreas/Game/Missing.png"),
                required: true,
            }]
        ),
        Err(FileError::Missing { .. })
    ));
}

#[test]
fn a_case_only_rename_works() {
    let (_tmp, data) = data();
    write(&data, "images/icons/Game/Bag~Original.png", b"bag");
    let before = listing(data.path());
    let steps = [FileStep::Move {
        from: PathBuf::from("images/icons/Game"),
        to: PathBuf::from("images/icons/game"),
        required: false,
    }];
    let moved = carry_out(&data, &trash(&data), &steps).unwrap();
    // Windows would find the file under either spelling, so the names are listed.
    let renamed: Vec<PathBuf> = listing(data.path())
        .into_keys()
        .filter(|path| path.starts_with("images/icons/game"))
        .collect();
    assert_eq!(
        renamed,
        [
            PathBuf::from("images/icons/game"),
            PathBuf::from("images/icons/game/Bag~Original.png"),
        ]
    );
    reverse_moves(&moved).unwrap();
    assert_eq!(listing(data.path()), before);
}

/// Where the file system tells capitals apart, the other spelling is
/// another file.
#[test]
fn a_case_only_rename_onto_another_file_is_refused() {
    let (_tmp, data) = data();
    write(&data, "images/icons/Game/Bag~Gold.png", b"bright");
    write(&data, "images/icons/Game/Bag~gold.png", b"dull");
    let before = listing(data.path());
    let files = before.keys().filter(|path| path.extension().is_some());
    if files.count() < 2 {
        // One file under both spellings: nothing to lose.
        return;
    }
    let steps = [FileStep::Move {
        from: PathBuf::from("images/icons/Game/Bag~Gold.png"),
        to: PathBuf::from("images/icons/Game/Bag~gold.png"),
        required: true,
    }];
    assert!(matches!(
        carry_out(&data, &trash(&data), &steps),
        Err(FileError::Exists { .. })
    ));
    assert_eq!(listing(data.path()), before);
}

#[test]
fn a_write_onto_a_taken_path_is_refused() {
    let (_tmp, data) = data();
    write(&data, "images/icons/Game/Bag~Original.png", b"bag");
    let steps = [FileStep::Write {
        to: PathBuf::from("images/icons/Game/Bag~Original.png"),
        bytes: Arc::from(&b"new"[..]),
    }];
    assert!(matches!(
        carry_out(&data, &trash(&data), &steps),
        Err(FileError::Exists { .. })
    ));
    assert_eq!(
        std::fs::read(data.path().join("images/icons/Game/Bag~Original.png")).unwrap(),
        b"bag"
    );
}

#[test]
fn prune_keeps_recent_trash_removes_old_and_ignores_what_is_not_a_stamp() {
    let (_tmp, data) = data();
    let now = UNIX_EPOCH + std::time::Duration::from_secs(40 * SECONDS_PER_DAY);
    let old = data.path().join(TRASH_FOLDER).join(format!(
        "{}-old",
        40 * SECONDS_PER_DAY - 31 * SECONDS_PER_DAY
    ));
    let recent = data.path().join(TRASH_FOLDER).join(format!(
        "{}-recent",
        40 * SECONDS_PER_DAY - 29 * SECONDS_PER_DAY
    ));
    let other = data.path().join(TRASH_FOLDER).join("notastamp");
    for path in [&old, &recent, &other] {
        std::fs::create_dir_all(path).unwrap();
    }
    assert_eq!(prune_trash(&data, now).unwrap(), 1);
    assert!(!old.exists() && recent.exists() && other.exists());
    assert_eq!(
        prune_trash(&DataDir::at(data.path().join("none")), now).unwrap(),
        0
    );
}
