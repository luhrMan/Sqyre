use super::*;
use crate::{PersistError, ProgramItem, ProgramPoint};
use sqyre_domain::{
    root_loop, Action, ActionKind, CoordinateRef, EntityKind, EntityTarget, ProgramEntityKind,
};

fn move_to(point: &str) -> Action {
    Action::new(ActionKind::Move {
        point: CoordinateRef(point.into()),
        smooth: false,
        smooth_low: 0.0,
        smooth_high: 0.0,
        smooth_delay_ms: 0,
    })
}

/// A library whose macro "Farm" moves to point "Game~Spot", with item
/// "Potion" (variants Original and Shiny) and its icon files under `root`.
fn library(root: &std::path::Path) -> Library {
    let mut catalog = ProgramCatalog::default();
    catalog.set_images_root(Some(root.to_path_buf()));
    catalog.set_resolution_key("1920x1080");
    catalog.create_program("Game").unwrap();
    catalog
        .upsert_entity(
            "Game",
            ProgramPoint {
                name: "Spot".into(),
                ..Default::default()
            },
        )
        .unwrap();
    catalog
        .upsert_entity(
            "Game",
            ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )
        .unwrap();
    let icons = catalog.icons_dir("Game");
    std::fs::create_dir_all(&icons).unwrap();
    for v in ["Original", "Shiny"] {
        std::fs::write(icons.join(format!("Potion~{v}.png")), v).unwrap();
    }
    let mut farm = Macro::new("Farm", 0, Vec::new());
    farm.root = root_loop(vec![move_to("Game~Spot")]);
    Library::new(vec![farm], BTreeMap::new(), catalog)
}

fn spot() -> EntityTarget {
    EntityTarget::of(ProgramEntityKind::Point, "Game", "Spot")
}

fn rename_spot() -> EntityOp {
    EntityOp::Rename {
        target: spot(),
        new_name: "Spawn".into(),
        replace: None,
    }
}

fn farm_point(lib: &Library) -> String {
    let mut point = String::new();
    lib.macros()[0].root.walk(&mut |a| {
        if let ActionKind::Move { point: p, .. } = &a.kind {
            point = p.as_str().to_string();
        }
    });
    point
}

#[test]
fn a_rename_follows_its_references_and_reports_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let before = lib.catalog().generation();
    let report = lib.commit(&[rename_spot()], &mut [], |_| Ok(())).unwrap();
    assert_eq!(farm_point(&lib), "Game~Spawn");
    assert_eq!(report.changes.len(), 1);
    assert_eq!(report.edits.len(), 1, "{:?}", report.edits);
    assert!(lib
        .catalog()
        .has_entity(ProgramEntityKind::Point, "Game", "Spawn"));
    assert!(
        lib.catalog().generation() > before,
        "list caches see the change"
    );
}

#[test]
fn a_failed_save_leaves_the_entity_its_references_and_the_list_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let before = format!("{lib:?}");
    let shiny = EntityTarget::Variant {
        program: "Game".into(),
        item: "Potion".into(),
        name: "Shiny".into(),
    };
    let ops = [
        rename_spot(),
        EntityOp::Rename {
            target: shiny,
            new_name: "Glint".into(),
            replace: None,
        },
    ];
    let err = lib
        .commit(&ops, &mut [], |_| {
            Err(PersistError::Message("disk full".into()))
        })
        .unwrap_err();
    assert!(matches!(err, PersistError::Message(_)));
    assert_eq!(format!("{lib:?}"), before);
    let icons = lib.catalog().icons_dir("Game");
    assert!(
        icons.join("Potion~Shiny.png").is_file(),
        "the variant file is back"
    );
    assert!(!icons.join("Potion~Glint.png").exists());
}

/// Updating a macro entry that did not load replaces it with the macro,
/// under its name.
#[test]
fn an_update_repairs_a_broken_macro_entry() {
    let dir = tempfile::tempdir().unwrap();
    let lib = library(dir.path());
    let broken = BTreeMap::from([(
        "Broken".to_string(),
        crate::BrokenEntry {
            key: serde_yaml::Value::String("Broken".into()),
            yaml: serde_yaml::Value::Null,
            error: "bad".into(),
        },
    )]);
    let mut lib = Library::new(lib.macros().to_vec(), broken, lib.catalog().clone());
    let ops = [EntityOp::Update {
        target: EntityTarget::Macro("Broken".into()),
        value: EntityValue::Macro(Box::new(Macro::new("ignored", 0, Vec::new()))),
    }];
    lib.commit(&ops, &mut [], |_| Ok(())).unwrap();
    assert!(lib.broken().is_empty());
    let names: Vec<_> = lib.macros().iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Broken", "Farm"]);
}

#[test]
fn preview_reports_what_commit_does_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let before = format!("{lib:?}");
    let preview = lib.preview(&[rename_spot()], &[]).unwrap();
    assert_eq!(format!("{lib:?}"), before);
    let report = lib.commit(&[rename_spot()], &mut [], |_| Ok(())).unwrap();
    assert_eq!(preview, report);
}

#[test]
fn one_commit_creates_an_item_and_its_first_variant() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let ops = [
        EntityOp::Create {
            kind: EntityKind::Of(ProgramEntityKind::Item),
            owner: Some(EntityTarget::Program("Game".into())),
            preferred: "Potion".into(),
            value: None,
        },
        EntityOp::Create {
            kind: EntityKind::Variant,
            owner: Some(EntityTarget::of(
                ProgramEntityKind::Item,
                "Game",
                "Potion 2",
            )),
            preferred: sqyre_domain::ORIGINAL_VARIANT.into(),
            value: Some(EntityValue::Variant(b"png".to_vec())),
        },
    ];
    let report = lib.commit(&ops, &mut [], |_| Ok(())).unwrap();
    assert_eq!(
        report.created[0],
        EntityTarget::of(ProgramEntityKind::Item, "Game", "Potion 2"),
        "the name counts past the taken one"
    );
    let file = lib
        .catalog()
        .icons_dir("Game")
        .join("Potion 2~Original.png");
    assert_eq!(std::fs::read(file).unwrap(), b"png");
}

#[test]
fn a_variant_file_that_cannot_be_written_stops_the_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    // A folder where the variant's file would go makes the write fail.
    let icons = lib.catalog().icons_dir("Game");
    std::fs::create_dir_all(icons.join("Potion~Blocked.png")).unwrap();
    let before = format!("{lib:?}");
    let ops = [
        rename_spot(),
        EntityOp::Create {
            kind: EntityKind::Variant,
            owner: Some(EntityTarget::of(ProgramEntityKind::Item, "Game", "Potion")),
            preferred: "Blocked".into(),
            value: Some(EntityValue::Variant(b"png".to_vec())),
        },
    ];
    assert!(lib.commit(&ops, &mut [], |_| Ok(())).is_err());
    assert_eq!(format!("{lib:?}"), before);
}

/// A mask's image is written and removed by a change, undone when the save
/// fails, and refused for a kind that keeps no single image.
#[test]
fn an_entity_image_is_set_and_removed_through_commit() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let mask = EntityOp::create_in(
        "Game",
        crate::ProgramMask {
            name: "Ring".into(),
            ..Default::default()
        },
    );
    lib.commit(&[mask], &mut [], |_| Ok(())).unwrap();
    let ring = EntityTarget::of(ProgramEntityKind::Mask, "Game", "Ring");
    let file = lib.catalog().mask_image_path("Game", "Ring");
    let set = |png: Option<&[u8]>| EntityOp::SetImage {
        target: ring.clone(),
        png: png.map(<[u8]>::to_vec),
    };
    lib.commit(&[set(Some(b"one"))], &mut [], |_| Ok(()))
        .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"one");
    let failed = lib.commit(&[set(Some(b"two"))], &mut [], |_| {
        Err(PersistError::UnsafePath("save failed".into()))
    });
    assert!(failed.is_err());
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"one",
        "a failed save puts it back"
    );
    lib.commit(&[set(None)], &mut [], |_| Ok(())).unwrap();
    assert!(!file.exists());
    let point = EntityOp::SetImage {
        target: spot(),
        png: Some(b"x".to_vec()),
    };
    assert!(matches!(
        lib.commit(&[point], &mut [], |_| Ok(())),
        Err(PersistError::NoImage(_))
    ));
}

/// A program's process icon is its image: set through a change, and
/// removed by the update that unbinds the program.
#[test]
fn a_process_icon_is_set_and_dropped_through_commit() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let game = EntityTarget::Program("Game".into());
    let file = lib.catalog().process_icon_path("Game");
    let bound = |path: &str| {
        EntityOp::update_program(
            "Game",
            ProgramFields {
                process_path: path.into(),
                ..Default::default()
            },
        )
    };
    let set_icon = EntityOp::SetImage {
        target: game,
        png: Some(b"icon".to_vec()),
    };

    lib.commit(&[bound("/bin/game"), set_icon], &mut [], |_| Ok(()))
        .unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"icon");

    lib.commit(&[bound("")], &mut [], |_| Ok(())).unwrap();
    assert!(!file.exists(), "an unbound program keeps no icon");
}

/// One subject per kind, referenced from macros and the catalog, and a
/// second entity of that kind holding a taken name.
fn potion() -> EntityTarget {
    EntityTarget::of(ProgramEntityKind::Item, "Game", "Potion")
}

fn create_item(preferred: &str) -> EntityOp {
    EntityOp::Create {
        kind: EntityKind::Of(ProgramEntityKind::Item),
        owner: Some(EntityTarget::Program("Game".into())),
        preferred: preferred.into(),
        value: None,
    }
}

fn read(path: std::path::PathBuf) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// New with a blank name takes the kind's "New ‹Kind›", counting past
/// names taken; a typed name is kept.
#[test]
fn a_blank_new_name_is_the_kinds_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let mut created = Vec::new();
    for preferred in [" ", "", "Elixir"] {
        let report = lib
            .commit(&[create_item(preferred)], &mut [], |_| Ok(()))
            .unwrap();
        created.extend(report.created.iter().map(|t| t.name().to_string()));
    }
    assert_eq!(created, ["New Item", "New Item 2", "Elixir"]);
}

/// A deleted item's icons move to the program's screen-cap trash; another
/// item's stay.
#[test]
fn a_deleted_items_icons_move_to_the_trash() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let icons = lib.catalog().icons_dir("Game");
    std::fs::write(icons.join("Elixir~Original.png"), "keep").unwrap();
    let delete = EntityOp::Delete { target: potion() };
    lib.commit(&[delete], &mut [], |_| Ok(())).unwrap();
    let trash = lib.catalog().screen_cap_trash_dir("Game");
    for v in ["Original", "Shiny"] {
        let file = format!("Potion~{v}.png");
        assert_eq!(read(icons.join(&file)), None, "{file}");
        assert_eq!(read(trash.join(&file)).as_deref(), Some(v), "{file}");
    }
    assert_eq!(
        read(icons.join("Elixir~Original.png")).as_deref(),
        Some("keep")
    );
}

/// An item saved over another under Overwrite leaves only its own icons
/// under that name; the replaced item's go to the trash.
#[test]
fn an_overwritten_item_leaves_only_the_takers_icons() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let icons = lib.catalog().icons_dir("Game");
    lib.commit(&[create_item("Elixir")], &mut [], |_| Ok(()))
        .unwrap();
    std::fs::write(icons.join("Elixir~Original.png"), "elixir").unwrap();
    let overwrite = EntityOp::Rename {
        target: EntityTarget::of(ProgramEntityKind::Item, "Game", "Elixir"),
        new_name: "Potion".into(),
        replace: Some(Replace::Overwrite),
    };
    lib.commit(&[overwrite], &mut [], |_| Ok(())).unwrap();
    assert_eq!(
        read(icons.join("Potion~Original.png")).as_deref(),
        Some("elixir")
    );
    assert_eq!(read(icons.join("Potion~Shiny.png")), None);
    assert_eq!(read(icons.join("Elixir~Original.png")), None);
    let trash = lib.catalog().screen_cap_trash_dir("Game");
    assert_eq!(
        read(trash.join("Potion~Shiny.png")).as_deref(),
        Some("Shiny")
    );
}

/// When an icon can't take the new name the item is still renamed, the
/// report warns, and the icon stays where it was.
#[test]
fn an_icon_that_cannot_move_warns_and_the_rename_stands() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let icons = lib.catalog().icons_dir("Game");
    // A directory where the renamed icon would go makes the move fail.
    std::fs::create_dir_all(icons.join("Elixir~Original.png")).unwrap();
    let rename = EntityOp::Rename {
        target: potion(),
        new_name: "Elixir".into(),
        replace: None,
    };
    let report = lib.commit(&[rename], &mut [], |_| Ok(())).unwrap();
    assert!(lib
        .catalog()
        .has_entity(ProgramEntityKind::Item, "Game", "Elixir"));
    let warn = report.fs_warn.expect("a warning");
    assert!(warn.contains("could not rename"), "{warn}");
    assert_eq!(
        read(icons.join("Potion~Original.png")).as_deref(),
        Some("Original")
    );
}

mod every_kind {
    use super::*;
    use crate::{OverlayButtonConfig, ProgramAtlas, ProgramMask, ProgramSearchArea};
    use sqyre_domain::{ActionType, AtlasMemberId, EntityChange, RefHolder, GENERAL_PROGRAM};

    const GAME: &str = "Game";

    fn upsert<T: crate::ProgramEntity>(cat: &mut ProgramCatalog, entity: T) {
        cat.upsert_entity(GAME, entity).unwrap();
    }

    fn fixture(root: &std::path::Path) -> Library {
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(root.to_path_buf()));
        cat.set_resolution_key("1920x1080");
        crate::ensure_general_program(&mut cat, &[]).unwrap();
        cat.create_program(GAME).unwrap();
        cat.create_program("Arcade").unwrap();
        for name in ["Potion", "Elixir"] {
            upsert(
                &mut cat,
                ProgramItem {
                    name: name.into(),
                    mask: if name == "Potion" {
                        "Round".into()
                    } else {
                        String::new()
                    },
                    ..Default::default()
                },
            );
        }
        for name in ["Spot", "Gate"] {
            upsert(
                &mut cat,
                ProgramPoint {
                    name: name.into(),
                    ..Default::default()
                },
            );
        }
        for name in ["Box", "Bag"] {
            upsert(
                &mut cat,
                ProgramSearchArea {
                    name: name.into(),
                    rows: 1,
                    cols: 1,
                    ..Default::default()
                },
            );
        }
        for name in ["Round", "Square"] {
            upsert(
                &mut cat,
                ProgramMask {
                    name: name.into(),
                    ..Default::default()
                },
            );
        }
        upsert(
            &mut cat,
            ProgramAtlas {
                name: "Route".into(),
                members: vec![
                    AtlasMemberId::point("Spot"),
                    AtlasMemberId::search_area("Box"),
                ],
                ..Default::default()
            },
        );
        upsert(
            &mut cat,
            ProgramAtlas {
                name: "Loop".into(),
                ..Default::default()
            },
        );
        let mut button = OverlayButtonConfig::new("Farm", GAME);
        button.point = "Game~Spot".into();
        upsert(&mut cat, button);
        upsert(&mut cat, OverlayButtonConfig::new("Helper", GAME));

        let icons = cat.icons_dir(GAME);
        std::fs::create_dir_all(&icons).unwrap();
        for file in [
            "Potion~Original",
            "Potion~Shiny",
            "Potion~Glow",
            "Elixir~Original",
        ] {
            std::fs::write(icons.join(format!("{file}.png")), file).unwrap();
        }
        for path in [
            cat.search_area_image_path(GAME, "Box"),
            cat.mask_image_path(GAME, "Round"),
            cat.process_icon_path(GAME),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "png").unwrap();
        }

        let mut search = Action::blank(ActionType::ImageSearch);
        if let ActionKind::ImageSearch(d) = &mut search.kind {
            d.targets = vec!["Game~Potion".into(), "Game~Potion~Shiny".into()];
            d.search_area = CoordinateRef("Game~Box".into());
        }
        let mut navigate = Action::blank(ActionType::NavigateSelect);
        if let ActionKind::NavigateSelect(d) = &mut navigate.kind {
            d.program = GAME.into();
            d.atlas = "Route".into();
        }
        let run = Action::new(ActionKind::RunMacro {
            macro_name: "Helper".into(),
        });
        let mut farm = Macro::new("Farm", 0, Vec::new());
        farm.root = root_loop(vec![move_to("Game~Spot"), search, navigate, run]);
        let mut helper = Macro::new("Helper", 0, Vec::new());
        helper.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: "Spare".into(),
        })]);
        let spare = Macro::new("Spare", 0, Vec::new());
        Library::new(vec![farm, helper, spare], BTreeMap::new(), cat)
    }

    /// The `kind` entity called `name` where the fixture keeps that kind.
    fn at(kind: EntityKind, name: &str) -> EntityTarget {
        let name = name.to_string();
        match kind {
            EntityKind::Macro => EntityTarget::Macro(name),
            EntityKind::Program => EntityTarget::Program(name),
            EntityKind::Of(ProgramEntityKind::OverlayButton)
                if name == sqyre_domain::QUICK_ACCESS_HUB_NAME =>
            {
                EntityTarget::of(ProgramEntityKind::OverlayButton, GENERAL_PROGRAM, name)
            }
            EntityKind::Of(k) => EntityTarget::of(k, GAME, name),
            EntityKind::Variant => EntityTarget::Variant {
                program: GAME.into(),
                item: "Potion".into(),
                name,
            },
        }
    }

    /// Where the fixture's subject of `kind` lives as an owner.
    fn owner(kind: EntityKind) -> Option<EntityTarget> {
        match kind {
            EntityKind::Macro | EntityKind::Program => None,
            EntityKind::Of(_) => Some(EntityTarget::Program(GAME.into())),
            EntityKind::Variant => Some(EntityTarget::of(ProgramEntityKind::Item, GAME, "Potion")),
        }
    }

    /// (subject, a name another entity of the kind holds).
    fn names(kind: EntityKind) -> (&'static str, &'static str) {
        match kind {
            EntityKind::Macro => ("Spare", "Farm"),
            EntityKind::Program => (GAME, "Arcade"),
            EntityKind::Of(ProgramEntityKind::Item) => ("Potion", "Elixir"),
            EntityKind::Of(ProgramEntityKind::Point) => ("Spot", "Gate"),
            EntityKind::Of(ProgramEntityKind::SearchArea) => ("Box", "Bag"),
            EntityKind::Of(ProgramEntityKind::Mask) => ("Round", "Square"),
            EntityKind::Of(ProgramEntityKind::Atlas) => ("Route", "Loop"),
            EntityKind::Of(ProgramEntityKind::OverlayButton) => ("Farm", "Helper"),
            EntityKind::Variant => ("Shiny", "Glow"),
        }
    }

    /// The file that is the entity's own, when its kind keeps one.
    fn own_file(lib: &Library, target: &EntityTarget) -> Option<std::path::PathBuf> {
        let cat = lib.catalog();
        match target {
            EntityTarget::Program(name) => Some(cat.process_icon_path(name)),
            EntityTarget::Of {
                kind,
                program,
                name,
            } => match kind {
                ProgramEntityKind::Item => {
                    Some(cat.icons_dir(program).join(format!("{name}~Original.png")))
                }
                ProgramEntityKind::SearchArea => Some(cat.search_area_image_path(program, name)),
                ProgramEntityKind::Mask => Some(cat.mask_image_path(program, name)),
                ProgramEntityKind::Point
                | ProgramEntityKind::Atlas
                | ProgramEntityKind::OverlayButton => None,
            },
            EntityTarget::Variant { .. } => Some(super::super::staged::variant_file(cat, target)),
            EntityTarget::Macro(_) => None,
        }
    }

    /// The references in the library that name `target`.
    fn refs_to(lib: &Library, target: &EntityTarget) -> usize {
        let change = EntityChange::Deleted(target.clone());
        lib.macros()
            .iter()
            .map(|m| m.preview(&change).len())
            .sum::<usize>()
            + lib.catalog().preview(&change).len()
    }

    fn ok(_: &Library) -> crate::Result<()> {
        Ok(())
    }

    #[test]
    fn every_kind_follows_the_same_rules() {
        for kind in EntityKind::ALL {
            let noun = kind.spec().noun;
            let dir = tempfile::tempdir().unwrap();
            let fresh = || fixture(dir.path());
            let (subject, taken) = names(kind);
            let target = at(kind, subject);
            let png = (kind == EntityKind::Variant).then(|| EntityValue::Variant(b"png".to_vec()));
            let create = |preferred: &str| EntityOp::Create {
                kind,
                owner: owner(kind),
                preferred: preferred.into(),
                value: png.clone(),
            };
            let rename = |new_name: &str| EntityOp::Rename {
                target: target.clone(),
                new_name: new_name.into(),
                replace: None,
            };
            let replace = |replace| EntityOp::Rename {
                target: target.clone(),
                new_name: taken.into(),
                replace: Some(replace),
            };

            // New names count past taken and reserved names.
            let mut lib = fresh();
            let report = lib.commit(&[create(subject)], &mut [], ok).unwrap();
            assert_eq!(
                report.created,
                [at(kind, &format!("{subject} 2"))],
                "{noun}"
            );
            for reserved in kind.spec().reserved {
                let report = lib.commit(&[create(reserved.name)], &mut [], ok).unwrap();
                let counted = at(kind, &format!("{} 2", reserved.name));
                assert_eq!(report.created, [counted], "{noun}");
                // …and no rename may take a reserved name.
                let refused = lib.commit(&[rename(reserved.name)], &mut [], ok);
                assert!(matches!(refused, Err(PersistError::Validate(_))), "{noun}");
            }

            // A rename onto a taken name is refused.
            let mut lib = fresh();
            let refused = lib.commit(&[rename(taken)], &mut [], ok);
            assert!(
                matches!(refused, Err(PersistError::EntityExists { .. })),
                "{noun}"
            );

            // Fixed names can't be renamed or deleted.
            for fixed in kind.spec().fixed {
                let fixed = at(kind, fixed);
                let ops = [
                    EntityOp::Rename {
                        target: fixed.clone(),
                        new_name: "Other".into(),
                        replace: None,
                    },
                    EntityOp::Delete { target: fixed },
                ];
                for op in ops {
                    let refused = lib.commit(std::slice::from_ref(&op), &mut [], ok);
                    assert!(
                        matches!(refused, Err(PersistError::Fixed { .. })),
                        "{noun}: {op:?}"
                    );
                }
            }

            // A failed save changes nothing.
            let mut lib = fresh();
            let before = format!("{lib:?}");
            let file = own_file(&lib, &target);
            let failed = lib.commit(&[rename("Renamed")], &mut [], |_| {
                Err(PersistError::Message("disk full".into()))
            });
            assert!(failed.is_err(), "{noun}");
            assert_eq!(format!("{lib:?}"), before, "{noun}");
            if let Some(file) = &file {
                assert!(file.is_file(), "{noun}: its file is where it was");
            }

            // A rename: preview is the commit, references and files follow.
            let mut lib = fresh();
            let referenced = refs_to(&lib, &target);
            if kind != EntityKind::Of(ProgramEntityKind::OverlayButton) {
                assert!(referenced > 0, "{noun}: the fixture refers to it");
            }
            let preview = lib.preview(&[rename("Renamed")], &[]).unwrap();
            let report = lib.commit(&[rename("Renamed")], &mut [], ok).unwrap();
            assert_eq!(preview, report, "{noun}");
            assert_eq!(report.fs_warn, None, "{noun}");
            let renamed = at(kind, "Renamed");
            assert_eq!(
                refs_to(&lib, &target),
                0,
                "{noun}: nothing names the old name"
            );
            assert_eq!(
                refs_to(&lib, &renamed),
                referenced,
                "{noun}: all name the new one"
            );
            if let (Some(old), Some(new)) = (file, own_file(&lib, &renamed)) {
                assert!(!old.exists() && new.is_file(), "{noun}: its file follows");
            }

            // Onto a taken name: Overwrite keeps the references to the
            // replaced entity, Clear clears them; either way the one taking
            // over keeps its own and its file takes the name.
            let taken_at = at(kind, taken);
            for (choice, keeps) in [(Replace::Overwrite, true), (Replace::Clear, false)] {
                let mut lib = fresh();
                let own = refs_to(&lib, &target);
                let theirs = refs_to(&lib, &taken_at);
                let file = own_file(&lib, &target).map(|f| std::fs::read(f).unwrap());
                let ops = [replace(choice)];
                let preview = lib.preview(&ops, &[]).unwrap();
                let report = lib.commit(&ops, &mut [], ok).unwrap();
                assert_eq!(preview, report, "{noun} {choice:?}");
                assert_eq!(report.fs_warn, None, "{noun} {choice:?}");
                assert_eq!(refs_to(&lib, &target), 0, "{noun} {choice:?}");
                let expected = own + if keeps { theirs } else { 0 };
                assert_eq!(refs_to(&lib, &taken_at), expected, "{noun} {choice:?}");
                if let (Some(old), Some(new)) = (file, own_file(&lib, &taken_at)) {
                    assert_eq!(std::fs::read(new).ok(), Some(old), "{noun} {choice:?}");
                }
            }

            // A delete: preview is the commit, and no reference remains.
            let mut lib = fresh();
            let delete = [EntityOp::Delete {
                target: target.clone(),
            }];
            let preview = lib.preview(&delete, &[]).unwrap();
            let report = lib.commit(&delete, &mut [], ok).unwrap();
            assert_eq!(preview, report, "{noun}");
            assert_eq!(refs_to(&lib, &target), 0, "{noun}: no reference remains");
        }
    }

    /// Overwriting an item keeps references to the variants the one taking
    /// over has and clears those to the variants it lacks.
    #[test]
    fn overwrite_keeps_references_into_what_the_taker_has() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = fixture(dir.path());
        let rename = |replace| {
            [EntityOp::Rename {
                target: at(EntityKind::Of(ProgramEntityKind::Item), "Elixir"),
                new_name: "Potion".into(),
                replace: Some(replace),
            }]
        };
        let cleared = |replace| {
            let report = lib.preview(&rename(replace), &[]).unwrap();
            report
                .cleared
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        let by_overwrite = cleared(Replace::Overwrite);
        let by_clear = cleared(Replace::Clear);
        assert!(
            !by_overwrite.is_empty() && by_overwrite.iter().all(|r| by_clear.contains(r)),
            "Overwrite clears some of what Clear does: {by_overwrite:?} of {by_clear:?}"
        );
        assert!(by_clear.len() > by_overwrite.len());
        lib.commit(&rename(Replace::Overwrite), &mut [], ok)
            .unwrap();
        let mut targets = Vec::new();
        lib.macros()[0].root.walk(&mut |a| {
            if let ActionKind::ImageSearch(d) = &a.kind {
                targets.clone_from(&d.targets);
            }
        });
        assert_eq!(targets, ["Game~Potion"], "Shiny is cleared");
        let icons = lib.catalog().icons_dir(GAME);
        assert_eq!(
            std::fs::read(icons.join("Potion~Original.png")).unwrap(),
            b"Elixir~Original"
        );
        assert!(!icons.join("Potion~Shiny.png").exists());
    }
}

/// The recorder's points replace the temporary program's points whole, and
/// seeding General saves only when it changed something.
#[test]
fn recorded_points_replace_the_temporary_program_and_general_seeds_once() {
    use sqyre_domain::{GENERAL_PROGRAM, TEMPORARY_PROGRAM};
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let point = |name: &str| ProgramPoint {
        name: name.into(),
        ..Default::default()
    };
    lib.runtime()
        .replace_recorded_points(vec![point("A"), point("B")])
        .unwrap();
    lib.runtime()
        .replace_recorded_points(vec![point("C")])
        .unwrap();
    let names: Vec<_> = lib
        .catalog()
        .get(TEMPORARY_PROGRAM)
        .unwrap()
        .points
        .values()
        .flat_map(|bucket| bucket.keys().cloned())
        .collect();
    assert_eq!(names, ["C"]);
    assert!(lib
        .runtime()
        .seed_general(&sqyre_ports::NoMonitors)
        .unwrap());
    assert!(lib.catalog().has_entity(
        ProgramEntityKind::OverlayButton,
        GENERAL_PROGRAM,
        sqyre_domain::QUICK_ACCESS_HUB_NAME
    ));
    assert!(!lib
        .runtime()
        .seed_general(&sqyre_ports::NoMonitors)
        .unwrap());
}

/// Each commit's report is kept until taken; a refused one is not.
#[test]
fn commits_are_reported_until_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = library(dir.path());
    let report = lib.commit(&[rename_spot()], &mut [], |_| Ok(())).unwrap();
    assert!(lib.commit(&[rename_spot()], &mut [], |_| Ok(())).is_err());
    assert_eq!(lib.take_reports(), [report]);
    assert!(lib.take_reports().is_empty());
}

/// S1: a program entry that does not parse, beside one that does, survives
/// a macro commit, its save and a reload as written.
#[test]
fn a_broken_program_survives_a_macro_commit_and_reload() {
    use serde_yaml::Value;
    let dir = tempfile::tempdir().unwrap();
    crate::with_sqyre_dir_override(dir.path().to_path_buf(), || {
        let yaml = "macros: {}\nprograms:\n  Good:\n    windowtitle: Game\n  Bad: [x]\n  1: {}\n";
        std::fs::write(crate::db_path(), yaml).unwrap();
        let mut handle = LibraryHandle::load_default();
        let ops = [EntityOp::Create {
            kind: EntityKind::Macro,
            owner: None,
            preferred: "New".into(),
            value: None,
        }];

        handle
            .writer()
            .unwrap()
            .commit(
                &ops,
                LiveHolders {
                    hotkey_tag_filters: &mut Vec::new(),
                },
            )
            .unwrap();

        let reloaded = crate::database::Database::load_default().unwrap();
        let programs = reloaded.programs.as_mapping().unwrap();
        assert_eq!(
            programs.get("Bad"),
            Some(&serde_yaml::from_str("[x]").unwrap())
        );
        assert_eq!(
            programs.get(Value::Number(1.into())),
            Some(&Value::Mapping(Default::default()))
        );
        let catalog = reloaded.program_catalog().unwrap();
        assert_eq!(catalog.get("Good").unwrap().window_title, "Game");
        let broken: Vec<_> = catalog.broken().keys().map(String::as_str).collect();
        assert_eq!(broken, ["1", "Bad"]);
        assert!(reloaded.macros.contains_key("New"));
    });
}

/// A broken program's name is taken: a new program takes the next free
/// name. Deleting the broken program removes it.
#[test]
fn a_broken_program_name_is_taken_until_deleted() {
    let yaml: serde_yaml::Value = serde_yaml::from_str("Bad: [x]\n").unwrap();
    let catalog = ProgramCatalog::from_yaml_value(&yaml).unwrap();
    let mut lib = Library::new(Vec::new(), BTreeMap::new(), catalog);
    let create = [EntityOp::Create {
        kind: EntityKind::Program,
        owner: None,
        preferred: "Bad".into(),
        value: None,
    }];
    lib.commit(&create, &mut [], |_| Ok(())).unwrap();
    let names: Vec<_> = lib.catalog().program_names().map(String::as_str).collect();
    assert_eq!(names, ["Bad 2"]);
    assert!(lib.catalog().broken().contains_key("Bad"));

    let delete = [EntityOp::Delete {
        target: EntityTarget::Program("Bad".into()),
    }];
    lib.commit(&delete, &mut [], |_| Ok(())).unwrap();

    assert!(lib.catalog().broken().is_empty());
}

/// A library that did not load is read-only: it has no writer, so the file
/// stays as written, and its runtime edits are never saved.
#[test]
fn a_library_that_did_not_load_never_saves() {
    let dir = tempfile::tempdir().unwrap();
    crate::with_sqyre_dir_override(dir.path().to_path_buf(), || {
        let on_disk = "macros: {}\nprograms: [Game]\n";
        std::fs::write(crate::db_path(), on_disk).unwrap();

        let mut handle = LibraryHandle::load_default();

        assert!(handle.load_error().is_some());
        assert!(handle.writer().is_err());
        assert!(handle.prepare(&sqyre_ports::NoMonitors).unwrap());
        assert_eq!(std::fs::read_to_string(crate::db_path()).unwrap(), on_disk);
    });
}

/// A program rename through the writer rewrites the live hotkey tag
/// filters, and the report says so.
#[test]
fn a_program_rename_rewrites_the_hotkey_tag_filters() {
    let mut handle = LibraryHandle::writable(
        Library::from_yaml("programs:\n  Game: {}\n").unwrap(),
        Saves::Never,
    );
    let mut filters = vec!["Game".to_string(), "farm".to_string()];
    let ops = [EntityOp::Rename {
        target: EntityTarget::Program("Game".into()),
        new_name: "Quest".into(),
        replace: None,
    }];

    let report = handle
        .writer()
        .unwrap()
        .commit(
            &ops,
            LiveHolders {
                hotkey_tag_filters: &mut filters,
            },
        )
        .unwrap();

    assert_eq!(filters, ["Quest", "farm"]);
    assert!(report.live_changed);
}

/// A failed save is kept on the writer until a save succeeds; saves go to
/// the data folder as it is when they run.
#[test]
fn a_failed_save_is_kept_until_one_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut handle = LibraryHandle::writable(Library::default(), Saves::ToDataFolder);

    crate::with_sqyre_dir_override(blocker, || {
        assert!(handle.writer().unwrap().save().is_err());
    });
    assert!(handle.save_error().is_some());

    crate::with_sqyre_dir_override(dir.path().to_path_buf(), || {
        handle.writer().unwrap().save().unwrap();
    });
    assert!(handle.save_error().is_none());
}

/// A save keeps the program keys the catalog does not know.
#[test]
fn a_save_keeps_unknown_program_keys() {
    let lib =
        Library::from_yaml("programs:\n  Game:\n    windowtitle: G\n    future: 1\n").unwrap();

    let saved = Library::from_yaml(&lib.to_yaml().unwrap()).unwrap();

    let yaml = saved.to_yaml().unwrap();
    assert!(yaml.contains("future: 1"), "{yaml}");
    assert_eq!(saved.catalog().get("Game").unwrap().window_title, "G");
}
