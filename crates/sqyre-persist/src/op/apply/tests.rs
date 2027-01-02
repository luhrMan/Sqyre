use super::*;
use crate::op::{Draft, Op, Target};
use sqyre_domain::{
    ActionKind, Count, Loop, Millis, OverlayButton, Point, Resolution, ScalarValue, SearchArea,
    TagName,
};
use std::num::NonZeroU32;

/// Macros Farm (Move to "Game~Close", then Run Macro "inner") and Inner;
/// program Game with point Close at two resolutions, search area Inv,
/// atlas Grid of both, an overlay button for Farm, and tag "Game/raid";
/// program General; program Other with a point Close.
const LIBRARY: &str = r#"macros:
  Farm:
    root:
      type: loop
      name: root
      subactions:
      - type: move
        point: Game~Close
      - type: runmacro
        macroname: inner
    tags: [Game/raid]
  Inner:
    root:
      type: loop
      name: root
programs:
  Game:
    tags: [Game/raid]
    coordinates:
      1920x1080:
        points:
          Close: { x: 1, y: 2 }
        searchareas:
          Inv: { leftx: 0, topy: 0, rightx: 10, bottomy: 10 }
      2560x1440:
        points:
          Close: { x: 3, y: 4 }
    atlases:
      Grid:
        members:
        - point: Close
        - searcharea: Inv
    overlaybuttons:
      Farm: {}
  General: {}
  Other:
    coordinates:
      1920x1080:
        points:
          Close: { x: 5, y: 6 }
"#;

fn library() -> Library {
    Library::from_yaml(LIBRARY).unwrap()
}

fn key(name: &str) -> NameKey {
    NameKey::of(name)
}

fn macro_target(library: &Library, name: &str) -> Target<kind::Macro> {
    library
        .target(library.macros().id(&key(name)).unwrap())
        .unwrap()
}

fn program_target(library: &Library, name: &str) -> Target<kind::Program> {
    library
        .target(library.programs().id(&key(name)).unwrap())
        .unwrap()
}

fn point_target(library: &Library, program: &str, name: &str) -> Target<kind::Point> {
    let p = library.program(&key(program)).unwrap();
    let id = p
        .coordinates
        .values()
        .find_map(|c| c.points.id(&key(name)))
        .unwrap();
    library.target(id).unwrap()
}

fn preview(library: &Library, ops: Vec<Op>) -> Preview {
    library.preview(&ops).unwrap()
}

fn macro_names(library: &Library) -> Vec<String> {
    library
        .macros()
        .iter()
        .map(|(n, _)| n.to_string())
        .collect()
}

fn first_actions(library: &Library, macro_: &str) -> Vec<ActionKind> {
    let m = library.macro_(&key(macro_)).unwrap();
    m.root.children().iter().map(|a| a.kind.clone()).collect()
}

fn run_macro_name(library: &Library, macro_: &str) -> String {
    first_actions(library, macro_)
        .into_iter()
        .find_map(|k| match k {
            ActionKind::RunMacro(r) => Some(r.macro_name.as_str().to_string()),
            _ => None,
        })
        .unwrap()
}

fn move_point(library: &Library) -> String {
    first_actions(library, "Farm")
        .into_iter()
        .find_map(|k| match k {
            ActionKind::Move(m) => Some(m.point.to_wire()),
            _ => None,
        })
        .unwrap()
}

fn members(library: &Library) -> Vec<String> {
    let game = library.program(&key("Game")).unwrap();
    let grid = game.atlases.get(&key("Grid")).unwrap();
    grid.members.iter().map(|m| m.target.to_string()).collect()
}

#[test]
fn new_takes_the_typed_name_or_new_kind_with_a_counter_while_taken_or_reserved() {
    let library = library();
    let create =
        |name: &str| Op::create(EntityName::<kind::Macro>::new(name), MacroMeta::default());
    let after = preview(
        &library,
        vec![
            create(""),
            create(" "),
            create("FARM"),
            create("quick access hub"),
            create("Bake"),
        ],
    );
    assert_eq!(
        macro_names(after.library()),
        [
            "Bake",
            "Farm",
            "FARM 2",
            "Inner",
            "New Macro",
            "New Macro 2",
            "quick access hub 2"
        ]
    );
    assert_eq!(
        macro_names(&library),
        ["Farm", "Inner"],
        "a preview changes a copy"
    );
}

#[test]
fn a_rename_follows_every_reference_and_the_overlay_buttons_named_after_it() {
    let library = library();
    let inner = macro_target(&library, "Inner");
    let farm = macro_target(&library, "Farm");
    let after = preview(
        &library,
        vec![
            Op::rename(inner, EntityName::new("Core"), None),
            Op::rename(farm, EntityName::new("Harvest"), None),
        ],
    );
    let lib = after.library();
    assert_eq!(macro_names(lib), ["Core", "Harvest"]);
    assert_eq!(run_macro_name(lib, "Harvest"), "Core");
    let game = lib.program(&key("Game")).unwrap();
    assert!(game.overlay_buttons.contains(&key("Harvest")));
    assert!(!game.overlay_buttons.contains(&key("Farm")));
    assert_eq!(
        after
            .edits()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["macro “Farm” — Run macro: Macro"]
    );
}

#[test]
fn a_rename_onto_a_taken_name_asks_and_then_overwrites_or_clears() {
    let library = library();
    let inner = macro_target(&library, "Inner");
    let onto_farm = |replace| Op::rename(inner, EntityName::new("farm"), replace);

    let err = library.preview(&[onto_farm(None)]).unwrap_err();
    assert_eq!(err.to_string(), "macro “Farm” already exists");

    let overwrite = preview(&library, vec![onto_farm(Some(Replace::Overwrite))]);
    let lib = overwrite.library();
    assert_eq!(macro_names(lib), ["farm"]);
    assert_eq!(
        lib.macro_(&key("farm")).unwrap().root.children().len(),
        0,
        "Inner's fields"
    );

    let clear = preview(&library, vec![onto_farm(Some(Replace::Clear))]);
    assert!(clear
        .changes()
        .contains(&EntityChange::Deleted(EntityTarget::Macro(
            EntityName::new("Farm")
        ))));
    let game = clear.library().program(&key("Game")).unwrap();
    assert!(
        game.overlay_buttons.is_empty(),
        "Farm's button went with it"
    );
}

#[test]
fn a_deleted_macro_clears_its_references_and_takes_its_buttons() {
    let library = library();
    let inner = macro_target(&library, "Inner");
    let after = preview(&library, vec![Op::delete(inner)]);
    assert_eq!(run_macro_name(after.library(), "Farm"), "");

    let farm = macro_target(&library, "Farm");
    let after = preview(&library, vec![Op::delete(farm)]);
    let game = after.library().program(&key("Game")).unwrap();
    assert!(game.overlay_buttons.is_empty());
}

#[test]
fn general_can_not_be_renamed_deleted_or_replaced() {
    let library = library();
    let general = program_target(&library, "General");
    let game = program_target(&library, "Game");
    for op in [
        Op::rename(general, EntityName::new("Main"), None),
        Op::delete(general),
        Op::rename(game, EntityName::new("general"), Some(Replace::Overwrite)),
    ] {
        let err = library.preview(&[op]).unwrap_err();
        assert!(matches!(err, CommitError::Fixed(_)), "{err}");
    }
}

#[test]
fn a_program_rename_rewrites_references_and_tags_naming_it() {
    let library = library();
    let game = program_target(&library, "Game");
    let after = preview(
        &library,
        vec![Op::rename(game, EntityName::new("Quest"), None)],
    );
    let lib = after.library();
    assert_eq!(move_point(lib), "Quest~Close");
    assert_eq!(
        lib.macro_(&key("Farm")).unwrap().meta.tags,
        [TagName::new("Quest/raid")]
    );
    assert_eq!(
        lib.program(&key("Quest")).unwrap().meta.tags,
        [TagName::new("Quest/raid")]
    );
}

#[test]
fn overwriting_a_program_keeps_references_the_survivor_can_answer() {
    let library = library();
    let other = program_target(&library, "Other");
    // Other has a point Close but no search area Inv or atlas Grid.
    let after = preview(
        &library,
        vec![Op::rename(
            other,
            EntityName::new("Game"),
            Some(Replace::Overwrite),
        )],
    );
    let lib = after.library();
    assert_eq!(move_point(lib), "Game~Close", "Other's Close answers it");
    let cleared: Vec<String> = after
        .changes()
        .iter()
        .filter_map(|c| c.target())
        .map(|target| target.to_string())
        .collect();
    assert!(
        cleared.contains(&"search area “Inv”".to_string()),
        "{cleared:?}"
    );
    assert!(
        !cleared.contains(&"point “Close”".to_string()),
        "{cleared:?}"
    );
    let game = lib.program(&key("Game")).unwrap();
    assert!(
        game.atlases.is_empty(),
        "the replaced program's entities went"
    );
}

#[test]
fn a_point_is_renamed_and_deleted_at_every_resolution() {
    let library = library();
    let close = point_target(&library, "Game", "Close");
    let after = preview(
        &library,
        vec![Op::rename(close, EntityName::new("Exit"), None)],
    );
    let lib = after.library();
    let game = lib.program(&key("Game")).unwrap();
    for coords in game.coordinates.values() {
        assert!(!coords.points.contains(&key("Close")));
    }
    let exits = game
        .coordinates
        .values()
        .filter(|c| c.points.contains(&key("Exit")))
        .count();
    assert_eq!(exits, 2);
    assert_eq!(move_point(lib), "Game~Exit");
    assert_eq!(members(lib), ["point Exit", "search area Inv"]);
    let other = lib.program(&key("Other")).unwrap();
    assert!(other
        .coordinates
        .values()
        .all(|c| c.points.contains(&key("Close"))));

    let exit = point_target(lib, "Game", "Exit");
    let after = preview(lib, vec![Op::delete(exit)]);
    let lib = after.library();
    let game = lib.program(&key("Game")).unwrap();
    assert!(game.coordinates.values().all(|c| c.points.is_empty()));
    assert_eq!(move_point(lib), "");
    assert_eq!(
        members(lib),
        ["search area Inv"],
        "the member leaves its atlas"
    );
}

#[test]
fn a_point_is_duplicated_at_every_resolution() {
    let library = library();
    let close = point_target(&library, "Game", "Close");
    let after = preview(&library, vec![Op::duplicate(close)]);
    let lib = after.library();
    let game = lib.program(&key("Game")).unwrap();
    let copies = game
        .coordinates
        .values()
        .filter(|c| c.points.contains(&key("Close 2")))
        .count();
    assert_eq!(copies, 2, "a copy lands at every resolution");
    assert!(
        game.coordinates
            .values()
            .all(|c| c.points.contains(&key("Close"))),
        "the original stays at every resolution"
    );
    let other = lib.program(&key("Other")).unwrap();
    assert!(
        other
            .coordinates
            .values()
            .all(|c| !c.points.contains(&key("Close 2"))),
        "the other program's Close is untouched"
    );
}

#[test]
fn a_point_is_made_at_one_resolution_beside_its_other_positions() {
    let library = library();
    let game = program_target(&library, "Game");
    let at = Resolution::new(
        NonZeroU32::new(1280).unwrap(),
        NonZeroU32::new(720).unwrap(),
    );
    let point: Point = serde_yaml::from_str("{ x: 7, y: 8 }").unwrap();
    let place = |name: &str| InProgram {
        program: game,
        at,
        name: EntityName::<kind::Point>::new(name),
    };
    let after = preview(
        &library,
        vec![
            Op::create(place("Close"), point.clone()),
            Op::create(place("close"), point),
        ],
    );
    let game = after.library().program(&key("Game")).unwrap();
    let names: Vec<String> = game.coordinates[&at]
        .points
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert_eq!(names, ["Close", "close 2"]);
}

#[test]
fn a_point_and_a_search_area_may_share_a_name() {
    let library = library();
    let game = program_target(&library, "Game");
    let at = Resolution::new(
        NonZeroU32::new(1920).unwrap(),
        NonZeroU32::new(1080).unwrap(),
    );
    let point: Point = serde_yaml::from_str("{ x: 1, y: 2 }").unwrap();
    let area: SearchArea =
        serde_yaml::from_str("{ leftx: 0, topy: 0, rightx: 5, bottomy: 5 }").unwrap();
    let after = preview(
        &library,
        vec![
            Op::create(
                InProgram {
                    program: game,
                    at,
                    name: EntityName::<kind::Point>::new("Bag"),
                },
                point,
            ),
            Op::create(
                InProgram {
                    program: game,
                    at,
                    name: EntityName::<kind::SearchArea>::new("Bag"),
                },
                area,
            ),
        ],
    );
    let coords = &after.library().program(&key("Game")).unwrap().coordinates[&at];
    assert!(coords.points.contains(&key("Bag")), "the point Bag");
    assert!(
        coords.search_areas.contains(&key("Bag")),
        "the search area Bag"
    );
}

#[test]
fn a_search_area_is_renamed_and_deleted_at_every_resolution() {
    let library = library();
    let game = program_target(&library, "Game");
    let at = Resolution::new(
        NonZeroU32::new(2560).unwrap(),
        NonZeroU32::new(1440).unwrap(),
    );
    let area: SearchArea =
        serde_yaml::from_str("{ leftx: 1, topy: 1, rightx: 9, bottomy: 9 }").unwrap();
    let placed = preview(
        &library,
        vec![Op::create(
            InProgram {
                program: game,
                at,
                name: EntityName::<kind::SearchArea>::new("Inv"),
            },
            area,
        )],
    );
    let inv_at = |lib: &Library| {
        let game = lib.program(&key("Game")).unwrap();
        let id = game
            .coordinates
            .values()
            .find_map(|c| c.search_areas.id(&key("Inv")))
            .unwrap();
        lib.target(id).unwrap()
    };
    let renamed = preview(
        placed.library(),
        vec![Op::rename(
            inv_at(placed.library()),
            EntityName::new("Zone"),
            None,
        )],
    );
    let game = renamed.library().program(&key("Game")).unwrap();
    let zones = game
        .coordinates
        .values()
        .filter(|c| c.search_areas.contains(&key("Zone")))
        .count();
    assert_eq!(zones, 2, "renamed at every resolution");
    assert_eq!(
        members(renamed.library()),
        ["point Close", "search area Zone"]
    );

    let zone_at = |lib: &Library| {
        let game = lib.program(&key("Game")).unwrap();
        let id = game
            .coordinates
            .values()
            .find_map(|c| c.search_areas.id(&key("Zone")))
            .unwrap();
        lib.target(id).unwrap()
    };
    let gone = preview(
        renamed.library(),
        vec![Op::delete(zone_at(renamed.library()))],
    );
    let game = gone.library().program(&key("Game")).unwrap();
    assert!(
        game.coordinates.values().all(|c| c.search_areas.is_empty()),
        "gone at every resolution"
    );
    assert_eq!(members(gone.library()), ["point Close"]);
}

#[test]
fn an_overlay_button_is_named_after_a_macro_once_per_program() {
    let library = library();
    let game = program_target(&library, "Game");
    let place = |name: &str| InProgram {
        program: game,
        at: (),
        name: EntityName::<kind::OverlayButton>::new(name),
    };
    let button: OverlayButton = serde_yaml::from_str("{}").unwrap();
    let after = preview(&library, vec![Op::create(place("INNER"), button.clone())]);
    let names: Vec<String> = after
        .library()
        .program(&key("Game"))
        .unwrap()
        .overlay_buttons
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert_eq!(names, ["Farm", "Inner"], "the macro's spelling");
    let err = library
        .preview(&[Op::create(place("Bake"), button.clone())])
        .unwrap_err();
    assert!(matches!(err, CommitError::NoMacro(_)), "{err}");
    let err = library
        .preview(&[Op::create(place("farm"), button)])
        .unwrap_err();
    assert!(matches!(err, CommitError::Taken(_)), "{err}");
}

#[test]
fn the_hub_seeds_through_the_door_and_creation_still_refuses_its_name() {
    let library = library();
    let general = program_target(&library, "General");
    let hub_place = InProgram {
        program: general,
        at: (),
        name: EntityName::<kind::OverlayButton>::new("Quick Access Hub"),
    };
    let button: OverlayButton = serde_yaml::from_str("{}").unwrap();

    // Ordinary creation still refuses the reserved name: no macro
    // holds it, and the bypass is the seed change's alone.
    let err = library
        .preview(&[Op::create(hub_place, button)])
        .unwrap_err();
    assert!(matches!(err, CommitError::NoMacro(_)), "{err}");

    // Seeding creates it in General with its locked face.
    let seeded = preview(&library, vec![Op::seed_quick_access_hub()]);
    let hub = seeded
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .get(&key("Quick Access Hub"))
        .expect("hub seeded")
        .clone();
    assert!(hub.enabled);
    assert_eq!(hub.icon, "sqyre-brand");
    assert!(hub.point.is_unset());
    assert_eq!(hub.border_width, 0.0);
    assert_eq!(hub.border_alpha, 0);
    assert_eq!(hub.bg_alpha, 0);
    assert_eq!(hub.icon_alpha, 220);

    // Re-seeding repairs a tampered face (icon, point, chrome) and
    // leaves the rest (the stored position) alone.
    let hub_id = seeded
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .id(&hub_key())
        .unwrap();
    let target = seeded.library().target(hub_id).unwrap();
    let mut tampered: Draft<OverlayButton> = seeded.library().draft(target).unwrap();
    tampered.value.icon = "play".into();
    tampered.value.x = 42.0;
    let repaired = preview(
        seeded.library(),
        vec![Op::update(tampered), Op::seed_quick_access_hub()],
    );
    let hub = repaired
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .get(&key("Quick Access Hub"))
        .unwrap();
    assert_eq!(hub.icon, "sqyre-brand", "locked face restored");
    assert_eq!(hub.x, 42.0, "the stored position is kept");

    // The hub is fixed: it cannot be deleted (it can be disabled).
    let hub_id = repaired
        .library()
        .program(&key("General"))
        .unwrap()
        .overlay_buttons
        .id(&hub_key())
        .unwrap();
    let hub = repaired.library().target(hub_id).unwrap();
    let err = repaired.library().preview(&[Op::delete(hub)]).unwrap_err();
    assert!(matches!(err, CommitError::Fixed(_)), "{err}");
}

fn hub_key() -> NameKey {
    key("Quick Access Hub")
}

#[test]
fn an_update_saves_own_fields_and_keeps_what_the_entity_holds() {
    let library = library();
    let game = program_target(&library, "Game");
    let mut draft: Draft<ProgramMeta> = library.draft(game).unwrap();
    draft.value.window_title = "Game Window".into();
    let after = preview(&library, vec![Op::update(draft)]);
    let p = after.library().program(&key("Game")).unwrap();
    assert_eq!(p.meta.window_title, "Game Window");
    assert_eq!(p.atlases.len(), 1, "its entities stay");

    let farm = macro_target(&library, "Farm");
    let root = library.macro_(&key("Farm")).unwrap().root.id;
    let root = library.target(root).unwrap();
    let mut draft: Draft<Action> = library.draft(root).unwrap();
    if let ActionKind::Loop(l) = &mut draft.value.kind {
        l.subactions.clear();
        l.count = Some(Count::Times(3));
    }
    let mut meta: Draft<MacroMeta> = library.draft(farm).unwrap();
    meta.value.global_delay = 40;
    let after = preview(&library, vec![Op::update(draft), Op::update(meta)]);
    let m = after.library().macro_(&key("Farm")).unwrap();
    assert_eq!(
        m.root.children().len(),
        2,
        "children change only by their own ops"
    );
    assert!(matches!(
        &m.root.kind,
        ActionKind::Loop(Loop {
            count: Some(Count::Times(3)),
            ..
        })
    ));
    assert_eq!(m.meta.global_delay, 40);

    let mut wait = library.draft::<Action>(root).unwrap();
    wait.value = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
    let err = library.preview(&[Op::update(wait)]).unwrap_err();
    assert!(matches!(err, CommitError::OtherType { .. }), "{err}");
}

#[test]
fn actions_are_made_duplicated_moved_and_deleted_but_never_the_root() {
    let library = library();
    let m = library.macro_(&key("Farm")).unwrap();
    let root = library.target(m.root.id).unwrap();
    let first = library.target(m.root.children()[0].id).unwrap();
    let wait = Action::new(ActionKind::timed_wait(Millis(ScalarValue::Int(1))));
    let into_root = InTree {
        parent: TreeNodeRef::Action(m.root.id),
        slot: InsertSlot::First,
    };
    let after = preview(
        &library,
        vec![
            Op::create(into_root, wait),
            Op::duplicate(first),
            Op::move_actions(&[first], TreeNodeRef::Action(m.root.id), InsertSlot::Last),
        ],
    );
    let types: Vec<ActionType> = after
        .library()
        .macro_(&key("Farm"))
        .unwrap()
        .root
        .children()
        .iter()
        .map(Action::action_type)
        .collect();
    assert_eq!(
        types,
        [
            ActionType::Wait,
            ActionType::Move,
            ActionType::RunMacro,
            ActionType::Move
        ]
    );
    for op in [
        Op::delete(root),
        Op::duplicate(root),
        Op::move_actions(&[root], TreeNodeRef::Action(m.root.id), InsertSlot::Last),
    ] {
        assert!(matches!(
            library.preview(&[op]).unwrap_err(),
            CommitError::Root
        ));
    }
    let after = preview(&library, vec![Op::delete(first)]);
    assert_eq!(
        after
            .library()
            .macro_(&key("Farm"))
            .unwrap()
            .root
            .children()
            .len(),
        1
    );
}

#[test]
fn a_variable_is_renamed_within_its_macro() {
    let library = library();
    let farm = macro_target(&library, "Farm");
    let place = |name: &str| InMacro {
        macro_: farm,
        name: EntityName::new(name),
    };
    let after = preview(
        &library,
        vec![
            Op::create(place("count"), VariableDecl::default()),
            Op::create(place("total"), VariableDecl::default()),
        ],
    );
    let lib = after.library();
    let decls = &lib.macro_(&key("Farm")).unwrap().variable_decls;
    let count = lib.target(decls.id(&key("count")).unwrap()).unwrap();
    let err = lib
        .preview(&[Op::rename(count, EntityName::new("TOTAL"), None)])
        .unwrap_err();
    assert!(matches!(err, CommitError::VariableTaken(_)), "{err}");
    let after = preview(
        lib,
        vec![Op::rename(
            count,
            EntityName::new("TOTAL"),
            Some(Replace::Clear),
        )],
    );
    let names: Vec<String> = after
        .library()
        .macro_(&key("Farm"))
        .unwrap()
        .variable_decls
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert_eq!(names, ["TOTAL"]);
}

#[test]
fn a_target_names_its_entity_through_a_rename_and_ops_are_all_or_nothing() {
    let library = library();
    let farm = macro_target(&library, "Farm");
    let mut meta: Draft<MacroMeta> = library.draft(farm).unwrap();
    meta.value.global_delay = 7;
    let after = preview(
        &library,
        vec![
            Op::rename(farm, EntityName::new("Harvest"), None),
            Op::update(meta),
        ],
    );
    assert_eq!(
        after
            .library()
            .macro_(&key("Harvest"))
            .unwrap()
            .meta
            .global_delay,
        7
    );

    let err = library
        .preview(&[
            Op::delete(farm),
            Op::rename(farm, EntityName::new("X"), None),
        ])
        .unwrap_err();
    assert!(
        matches!(err, CommitError::NotFound(EntityKind::Macro)),
        "{err}"
    );
    assert_eq!(macro_names(&library), ["Farm", "Inner"]);
}

/// The tags of macro `name`, as written.
fn macro_tags(library: &Library, name: &str) -> Vec<String> {
    let macro_ = library.macros().get(&key(name)).unwrap();
    macro_.meta.tags.iter().map(TagName::to_string).collect()
}

#[test]
fn a_renamed_tag_is_renamed_on_macros_and_programs() {
    let op = Op::rename_tag("game/RAID".into(), "Boss", false);
    let after = library().preview(&[op]).unwrap();
    assert_eq!(macro_tags(after.library(), "Farm"), ["game/Boss"]);
    let game = after.library().program(&key("Game")).unwrap();
    assert_eq!(game.meta.tags, [TagName::new("Game/Boss")]);
    assert_eq!(after.edits().len(), 2);
    assert_eq!(after.described, "renamed tag game/RAID to Boss");
}

#[test]
fn a_tag_is_joined_with_another_only_when_told_to() {
    let mut library = library();
    let inner = macro_target(&library, "Inner");
    let mut draft = library.draft::<MacroMeta>(inner).unwrap();
    draft.value.tags = vec!["Loot/rare".into()];
    library = library.preview(&[Op::update(draft)]).unwrap().library;

    let onto = |merge| Op::rename_tag("Loot".into(), "GAME", merge);
    let refused = library.preview(&[onto(false)]).unwrap_err();
    assert_eq!(refused.to_string(), "tag “GAME” already exists");
    let joined = library.preview(&[onto(true)]).unwrap();
    assert_eq!(macro_tags(joined.library(), "Inner"), ["GAME/rare"]);

    // Into a tag of its own, and the same one spelled another way.
    for (name, want) in [("Loot/Old", "Loot/Old/rare"), ("LOOT", "LOOT/rare")] {
        let op = Op::rename_tag("Loot".into(), name, false);
        let after = library.preview(&[op]).unwrap();
        assert_eq!(macro_tags(after.library(), "Inner"), [want]);
    }
    for blank in ["", " / "] {
        let op = Op::rename_tag("Loot/rare".into(), blank, true);
        let refused = library.preview(&[op]).unwrap_err();
        assert_eq!(refused.to_string(), "name cannot be empty");
    }
}
