//! Tests of places on the desktop as the catalog stores them.

use std::collections::{BTreeSet, HashSet};
use std::num::NonZeroU32;

use sqyre_domain::{
    Action, ActionKind, ActionType, CoordRef, InsertSlot, MonitorSlot, MousePath, NameKey,
    TreeNodeRef, TEMPORARY_PROGRAM,
};
use sqyre_persist::{DataDir, InTree, Op};
use sqyre_ports::{DesktopRect, Monitor};
use sqyre_ui::{App, Path};

use super::{
    comparable, create_area, create_point, monitor_relative, names, path_place, wire_name,
};
use crate::test_support::{macro_named, tagged_macro};
use crate::SqyreApp;

/// With a small monitor beside a large one, a place on neither goes
/// to the one it is next to, at that monitor's edge (`recording-input.md`).
#[test]
fn a_place_off_every_monitor_goes_to_the_nearest_one() {
    let slot = |n| MonitorSlot::new(NonZeroU32::new(n).expect("slot from 1"));
    let monitors = [
        Monitor {
            slot: slot(1),
            rect: DesktopRect::new(0, 0, 1920, 1080),
        },
        Monitor {
            slot: slot(2),
            rect: DesktopRect::new(1920, 0, 3840, 2160),
        },
    ];
    let placed = |x, y| {
        let (monitor, x, y) = monitor_relative(&monitors, x, y);
        (monitor.slot.get(), x, y)
    };
    assert_eq!(placed(1919, 500), (1, 1919, 500), "held by the first");
    assert_eq!(placed(1920, 500), (2, 0, 500), "held by the second");
    assert_eq!(placed(2000, -10), (2, 80, 0), "above the second");
    assert_eq!(placed(1900, 1500), (2, 0, 1500), "left of the second");
    assert_eq!(placed(100, 1090), (1, 100, 1079), "below the first");
}

/// Text names a place however its name may be spelled (`entities.md`).
#[test]
fn text_names_a_place_in_any_spelling() {
    for spelled in ["Temporary ~ STRASSE", "x temporary~straße y"] {
        assert!(comparable(spelled).contains(&comparable(&wire_name("Straße"))));
    }
}

/// Closing the app removes the Temporary points and search areas nothing
/// saved names, and no others (`recording-input.md`).
#[test]
fn closing_the_app_clears_the_places_nothing_names() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    let unreadable = "macros:\n  Old:\n    root: Temporary ~ rec001\n";
    std::fs::write(data.db_file(), unreadable).expect("db.yaml written");
    let mut app = SqyreApp::load_headless(&data).expect("app loads");
    assert_eq!(app.core.library.handle.library().broken_macros().len(), 1);

    for _ in 0..5 {
        create_point(&mut app.core, 5, 5).expect("a point lands");
    }
    for _ in 0..5 {
        create_area(&mut app.core, DesktopRect::new(0, 0, 10, 10)).expect("an area lands");
    }
    let paths = (1..=5).map(|n| {
        let place = path_place(&app.core.library, &format!("Rec{n:03}"));
        Op::create(place.expect("Temporary"), MousePath::default())
    });
    let paths = paths.collect();
    assert!(app.core.commit(paths, &Path::root()));
    tagged_macro(&mut app, "Farm", &[]);
    let farm = macro_named(&app, "Farm");
    let library = app.core.library.handle.library();
    let (_, farm) = library.macros().by_id(farm).expect("Farm");
    let place = InTree {
        parent: TreeNodeRef::Action(farm.root.id),
        slot: InsertSlot::Last,
    };
    let mut to = ActionKind::blank(ActionType::Move);
    match &mut to {
        ActionKind::Move(to) => to.point = CoordRef::parse("temporary~Rec002"),
        other => panic!("expected a Move, got {other:?}"),
    }
    let insert = Op::create::<Action>(place, Action::new(to));
    assert!(app.core.commit(vec![insert], &Path::root()));
    let defaults = &mut app.core.settings.value.runtime.action_defaults;
    let text = "type: move\npoint: temporary~Rec003\n";
    defaults.insert("move".into(), text.into());

    app.exit();
    let app = SqyreApp::load_headless(&data).expect("app loads again");
    let library = app.core.library.handle.library();
    let sorted = |names: HashSet<String>| names.into_iter().collect::<BTreeSet<_>>();
    let kept = ["Rec001", "Rec002", "Rec003"].map(String::from).into();
    assert_eq!(sorted(names(library, |at| &at.points)), kept);
    assert_eq!(sorted(names(library, |at| &at.search_areas)), kept);
    let temporary = library.program(&NameKey::of(TEMPORARY_PROGRAM));
    let paths = temporary.expect("Temporary").mouse_paths.iter();
    let paths = paths.map(|(name, _)| name.as_str().to_string());
    assert_eq!(sorted(paths.collect()), kept);
    assert!(library.unrunnable().next().is_none(), "Farm still runs");
}
