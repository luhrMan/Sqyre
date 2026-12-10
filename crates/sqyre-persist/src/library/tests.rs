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
