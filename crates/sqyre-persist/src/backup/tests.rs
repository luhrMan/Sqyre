use super::*;
use sqyre_domain::MacroMeta;
use std::io::Write;
use std::time::Duration;

const EMPTY_DB: &str = "macros: {}\nprograms: {}\n";

fn write(data: &DataDir, file: &str, bytes: &[u8]) {
    let path = data.path().join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn read(data: &DataDir, file: &str) -> Option<String> {
    fs::read_to_string(data.path().join(file)).ok()
}

/// A data folder with one icon, and an archive of `files`.
fn fixture(files: &[(&str, &[u8])]) -> (tempfile::TempDir, DataDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::at(tmp.path().join("data"));
    write(&data, DB_FILE, EMPTY_DB.as_bytes());
    write(&data, "images/icons/Game/Mine~Original.png", b"mine");
    let archive = tmp.path().join("archive.zip");
    let mut zip = ZipWriter::new(File::create(&archive).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    (tmp, data, archive)
}

fn library(names: &[(&str, u32)]) -> Library {
    let mut library = Library::default();
    for (name, delay) in names {
        let mut macro_ = sqyre_domain::Macro::new(0, vec![]);
        macro_.meta = MacroMeta {
            tags: vec![sqyre_domain::TagName::new(format!("d{delay}"))],
            ..MacroMeta::default()
        };
        library
            .macros
            .insert(sqyre_domain::EntityName::new(*name), macro_);
    }
    library
}

#[test]
fn a_backup_holds_the_data_and_none_of_the_folders_that_stay() {
    let (_tmp, data, _) = fixture(&[]);
    for file in [
        "trash/1-a/x",
        "logs/diag.log",
        "parts/font.ttf",
        "mine/zips/old.zip",
    ] {
        write(&data, file, b"x");
    }
    // The user's own backups folder, inside the data folder.
    let chosen = data.path().join("mine/zips");
    let backups = Backups::new(&data, chosen.to_str().unwrap());
    let now = UNIX_EPOCH + Duration::from_secs(1_710_506_096);
    let path = backups.create(now).unwrap();
    assert_eq!(path, chosen.join("sqyre-backup-20240315-123456.zip"));
    let zip = ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let mut names: Vec<String> = zip
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [DB_FILE, "images/icons/Game/Mine~Original.png"]);

    // And the same archive puts everything back, leaving them alone.
    write(&data, DB_FILE, b"macros: [broken");
    write(&data, "images/new.png", b"new");
    let opened = backups.open(&path).unwrap();
    opened.restore(RestoreMode::Overwrite).unwrap();
    assert_eq!(read(&data, DB_FILE).as_deref(), Some(EMPTY_DB));
    assert_eq!(read(&data, "images/new.png"), None);
    assert_eq!(read(&data, "mine/zips/old.zip").as_deref(), Some("x"));
    assert_eq!(read(&data, "logs/diag.log").as_deref(), Some("x"));
    assert_eq!(read(&data, "parts/font.ttf").as_deref(), Some("x"));
}

#[test]
fn only_the_newest_backups_are_kept() {
    let (_tmp, data, _) = fixture(&[]);
    let backups = Backups::new(&data, "  ");
    assert_eq!(backups.folder(), data.path().join("backups"));
    assert!(backups.list().unwrap().is_empty(), "no folder yet");
    for day in 0..4 {
        let now = UNIX_EPOCH + Duration::from_secs(day * 86_400);
        backups.create(now).unwrap();
    }
    write(&data, "backups/notes.txt", b"keep");
    backups.prune(2).unwrap();
    let names: Vec<_> = backups
        .list()
        .unwrap()
        .iter()
        .map(|path| path.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "sqyre-backup-19700104-000000.zip",
            "sqyre-backup-19700103-000000.zip"
        ]
    );
    assert!(read(&data, "backups/notes.txt").is_some());
}

#[test]
fn an_archive_that_is_no_backup_changes_nothing() {
    let cases: [&[(&str, &[u8])]; 5] = [
        &[("settings.yaml", b"")],
        &[(DB_FILE, b"macros: [unterminated")],
        &[
            (DB_FILE, EMPTY_DB.as_bytes()),
            ("settings.yaml", b"a: &x [1]\nb: *x\n"),
        ],
        &[(DB_FILE, EMPTY_DB.as_bytes()), ("../escape", b"x")],
        &[(DB_FILE, EMPTY_DB.as_bytes()), ("/abs", b"x")],
    ];
    for files in cases {
        let (tmp, data, archive) = fixture(files);
        let backups = Backups::new(&data, "");
        assert!(backups.open(&archive).is_err(), "{files:?}");
        assert_eq!(read(&data, DB_FILE).as_deref(), Some(EMPTY_DB));
        assert!(!tmp.path().join("escape").exists());
        let trash = fs::read_dir(data.path().join("trash")).unwrap();
        assert_eq!(trash.count(), 0, "nothing is left unpacked: {files:?}");
    }
    assert!(check_size(MAX_FILES + 1, 0).is_err());
    assert!(check_size(1, MAX_UNPACKED_BYTES + 1).is_err());
}

#[test]
fn overwriting_keeps_what_it_replaced_in_the_trash_and_this_machines_settings() {
    let settings = b"data:\n  backup_dir: /theirs\n  backup_max_keep: 3\n";
    let (_tmp, data, archive) = fixture(&[
        (DB_FILE, EMPTY_DB.as_bytes()),
        ("settings.yaml", settings),
        ("images/icons/Game/Theirs~Original.png", b"theirs"),
    ]);
    let mut live = Settings::default();
    live.data.last_backup_unix = 7;
    live.save(&data).unwrap();
    let backups = Backups::new(&data, "");
    let opened = backups.open(&archive).unwrap();
    opened.restore(RestoreMode::Overwrite).unwrap();
    assert!(read(&data, "images/icons/Game/Theirs~Original.png").is_some());
    assert!(read(&data, "images/icons/Game/Mine~Original.png").is_none());
    let restored = Settings::load(&data).unwrap().data;
    assert_eq!(restored.backup_max_keep, 3);
    assert_eq!(restored.backup_dir, "");
    assert_eq!(restored.last_backup_unix, 7);
    let trash = fs::read_dir(data.path().join("trash"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let old = trash.join("replaced/images/icons/Game/Mine~Original.png");
    assert_eq!(fs::read(old).unwrap(), b"mine");
}

#[test]
fn merging_prefers_the_archive_and_keeps_the_rest_under_its_own_spelling() {
    let theirs = library(&[("farm", 9), ("New", 1)]).to_yaml().unwrap();
    let (_tmp, data, archive) = fixture(&[
        (DB_FILE, theirs.as_bytes()),
        ("images/icons/game/mine~original.png", b"theirs"),
        ("images/icons/game/other~Original.png", b"other"),
    ]);
    let mine = library(&[("Farm", 1), ("Solo", 2)]).to_yaml().unwrap();
    write(&data, DB_FILE, mine.as_bytes());
    let backups = Backups::new(&data, "");
    let opened = backups.open(&archive).unwrap();
    opened.restore(RestoreMode::Merge).unwrap();
    let merged = Library::load(&data).unwrap();
    let got: Vec<(&str, &str)> = merged
        .macros()
        .iter()
        .map(|(name, macro_)| (name.as_str(), macro_.meta.tags[0].as_str()))
        .collect();
    assert_eq!(got, [("Farm", "d9"), ("New", "d1"), ("Solo", "d2")]);
    let icon = |name: &str| read(&data, &format!("images/icons/Game/{name}"));
    assert_eq!(icon("Mine~Original.png").as_deref(), Some("theirs"));
    assert_eq!(icon("other~Original.png").as_deref(), Some("other"));
}

#[test]
fn merging_brings_the_archives_mouse_paths_and_keeps_the_others() {
    let db = |name: &str| {
        format!("macros: {{}}\nprograms:\n  Game:\n    mousepaths:\n      {name}: {{}}\n")
    };
    let steps: &[u8] = b"ms,dx,dy\n8,3,1\n";
    let theirs = db("Theirs");
    let (_tmp, data, archive) = fixture(&[
        (DB_FILE, theirs.as_bytes()),
        ("paths/Game/Theirs.csv", steps),
    ]);
    write(&data, DB_FILE, db("Mine").as_bytes());
    write(&data, "paths/Game/Mine.csv", steps);
    let opened = Backups::new(&data, "").open(&archive).unwrap();
    opened.restore(RestoreMode::Merge).unwrap();
    let merged = crate::LibraryHandle::load(&data);
    let game = sqyre_domain::NameKey::of("Game");
    let paths = &merged.library().program(&game).unwrap().mouse_paths;
    let read: Vec<_> = paths
        .iter()
        .map(|(name, path)| (name.as_str(), path.track.as_ref().unwrap().len()))
        .collect();
    assert_eq!(read, [("Mine", 1), ("Theirs", 1)]);
}

#[cfg(unix)]
#[test]
fn a_restore_that_cannot_finish_puts_everything_back() {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, data, archive) = fixture(&[(DB_FILE, b"macros: {}\n"), ("locked/a.png", b"theirs")]);
    write(&data, "locked/b.png", b"mine");
    let locked = data.path().join("locked");
    let set = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    set(0o555);
    if fs::write(locked.join("probe"), b"").is_ok() {
        // Root may write anywhere; there is no failure to provoke.
        return;
    }
    let backups = Backups::new(&data, "");
    let result = backups
        .open(&archive)
        .and_then(|opened| opened.restore(RestoreMode::Overwrite));
    set(0o755);
    assert!(result.is_err());
    assert_eq!(read(&data, DB_FILE).as_deref(), Some(EMPTY_DB));
    assert!(read(&data, "images/icons/Game/Mine~Original.png").is_some());
}
