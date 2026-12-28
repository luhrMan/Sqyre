use crate::op::{InItem, Op, PngImage, Replace};
use crate::{DataDir, LibraryHandle, LiveHolders, Saves, Writer, UNDO_LIMIT};
use proptest::prelude::*;
use sqyre_domain::{kind, EntityName, MacroMeta, NameKey, ProgramMeta, TagName};

const DB: &str = r#"macros:
  Farm:
    root:
      type: loop
      name: root
      subactions:
      - type: runmacro
        macroname: Inner
      - type: move
        point: Game~Close
  Inner:
    root:
      type: loop
      name: root
  broken: [not, a, macro]
programs:
  General: {}
  Game:
    tags: [Game/raid]
    items:
      Bag: {}
    coordinates:
      1920x1080:
        points:
          Close: { x: 1, y: 2 }
    overlaybuttons:
      Farm: {}
"#;

fn key(name: &str) -> NameKey {
    NameKey::of(name)
}

fn handle() -> LibraryHandle {
    LibraryHandle::writable(crate::Library::from_yaml(DB).unwrap(), Saves::Never)
}

/// The same library, saving to `data` so its file steps are real.
fn handle_at(data: &DataDir) -> LibraryHandle {
    LibraryHandle::writable(
        crate::Library::from_yaml(DB).unwrap(),
        Saves::To(data.clone()),
    )
}

/// Every file under `data`, relative to it, with its bytes: `db.yaml` and
/// `trash/` left out.
fn files(data: &DataDir) -> Vec<(String, Vec<u8>)> {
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

/// The library as saved, with every macro's and program's identity: what
/// undo must give back.
fn state(writer: &Writer) -> (String, Vec<String>) {
    let library = writer.library();
    let ids = library
        .macros()
        .entries()
        .map(|(id, n, _)| format!("{n} {id:?}"))
        .chain(
            library
                .programs()
                .entries()
                .map(|(id, n, _)| format!("{n} {id:?}")),
        )
        .collect();
    (library.to_yaml().unwrap(), ids)
}

fn live(filters: &mut Vec<TagName>) -> LiveHolders<'_> {
    LiveHolders {
        hotkey_tag_filters: filters,
    }
}

/// `op` committed; `false` when it is refused.
fn commit(writer: &mut Writer, filters: &mut Vec<TagName>, op: Op) -> bool {
    let held = live(filters);
    let Ok(checked) = writer.preview(vec![op], &held) else {
        return false;
    };
    checked.commit(held).unwrap();
    true
}

fn new_macro(name: &str) -> Op {
    Op::create(EntityName::<kind::Macro>::new(name), MacroMeta::default())
}

#[test]
fn undo_and_redo_a_rename_put_back_names_references_live_filters_and_targets() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = vec![TagName::new("Game/raid")];
    let before = state(writer);
    let game = writer.library().programs().id(&key("Game")).unwrap();
    let game = writer.library().target(game).unwrap();
    assert!(commit(
        writer,
        &mut filters,
        Op::rename(game, EntityName::new("Quest"), None)
    ));
    let after = state(writer);
    assert_eq!(filters, [TagName::new("Quest/raid")]);

    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(state(writer), before);
    assert_eq!(filters, [TagName::new("Game/raid")]);
    assert!(writer.undo_state().redo.is_some() && !writer.undo_state().undo.is_some());

    writer.redo(live(&mut filters)).unwrap();
    assert_eq!(state(writer), after);
    assert_eq!(filters, [TagName::new("Quest/raid")]);
    assert_eq!(
        writer.library().target(game.id()),
        Some(game),
        "the target still names it"
    );
}

/// Each step says what its commit did, under the names of that moment, and
/// undoing it hands the same words to redo. A commit of several ops says
/// what the last did, and a change to a macro's actions is an edit of it.
#[test]
fn each_step_says_what_its_commit_did() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    let id = |writer: &Writer, name: &str| {
        let id = writer.library().macros().id(&key(name)).unwrap();
        writer.library().target(id).unwrap()
    };
    let game = writer.library().programs().id(&key("Game")).unwrap();
    let game = writer.library().target(game).unwrap();
    let bag = writer.library().program(&key("Game")).unwrap();
    let bag = writer.library().target(bag.items.id(&key("Bag")).unwrap());
    let bag = bag.unwrap();
    let icon = Op::create(
        InItem {
            item: bag,
            name: EntityName::new("Original"),
            overwrite: false,
        },
        PngImage::png(vec![1]),
    );
    let mut said = Vec::new();
    let mut step = |writer: &mut Writer, ops: Vec<Op>| {
        let held = live(&mut filters);
        writer.preview(ops, &held).unwrap().commit(held).unwrap();
        said.push(writer.undo_state().undo.unwrap().to_string());
    };
    step(writer, vec![new_macro("Farm")]);
    let farm = id(writer, "Farm");
    let tree = writer.library().macros().by_id(farm.id()).unwrap().1;
    let (root, call) = (tree.root.id, tree.root.children()[0].id);
    let call = writer.library().target::<kind::Action>(call).unwrap();
    step(writer, vec![Op::duplicate(farm)]);
    step(writer, vec![Op::duplicate(call)]);
    let last = sqyre_domain::InsertSlot::Last;
    let to = sqyre_domain::TreeNodeRef::Action(root);
    step(writer, vec![Op::move_actions(&[call], to, last)]);
    step(writer, vec![new_macro("Bake"), Op::delete(call)]);
    let mut draft = writer.library().draft::<MacroMeta>(farm).unwrap();
    draft.value.global_delay = 7;
    step(writer, vec![Op::update(draft)]);
    step(
        writer,
        vec![Op::rename(farm, EntityName::new("Barn"), None)],
    );
    step(writer, vec![Op::delete(farm)]);
    step(
        writer,
        vec![Op::delete_broken_macro(EntityName::new("broken"))],
    );
    step(writer, vec![icon]);
    step(
        writer,
        vec![Op::rename(game, EntityName::new("Quest"), None)],
    );
    assert_eq!(
        said,
        [
            "added macro Farm 2",
            "duplicated macro Farm",
            "edited macro Farm",
            "edited macro Farm",
            "edited macro Farm",
            "edited macro Farm",
            "renamed macro Farm to Barn",
            "deleted macro Barn",
            "deleted macro broken",
            "added icon variant Original",
            "renamed program Game to Quest",
        ]
    );

    for said in said.iter().rev() {
        assert_eq!(writer.undo_state().undo.as_deref(), Some(said.as_str()));
        writer.undo(live(&mut filters)).unwrap();
        assert_eq!(writer.undo_state().redo.as_deref(), Some(said.as_str()));
    }
    assert_eq!(writer.undo_state().undo, None);
    writer.redo(live(&mut filters)).unwrap();
    assert_eq!(
        writer.undo_state().undo.as_deref(),
        Some("added macro Farm 2")
    );
}

#[test]
fn undoing_a_delete_brings_back_the_macro_its_references_and_its_buttons() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    let before = state(writer);
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let farm = writer.library().target(farm).unwrap();
    let inner = writer.library().macros().id(&key("Inner")).unwrap();
    let inner = writer.library().target(inner).unwrap();
    assert!(commit(writer, &mut filters, Op::delete(inner)));
    assert!(commit(writer, &mut filters, Op::delete(farm)));
    writer.undo(live(&mut filters)).unwrap();
    writer.undo(live(&mut filters)).unwrap();
    assert_eq!(state(writer), before);
}

#[test]
fn each_commit_is_one_step_and_a_new_one_drops_what_was_undone() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    for n in 0..UNDO_LIMIT + 2 {
        assert!(commit(writer, &mut filters, new_macro(&format!("M{n}"))));
    }
    let mut undone = 0;
    while writer.undo_state().undo.is_some() {
        writer.undo(live(&mut filters)).unwrap();
        undone += 1;
    }
    assert_eq!(undone, UNDO_LIMIT, "the oldest steps went");
    assert!(writer.library().macro_(&key("M1")).is_some());
    assert!(writer.library().macro_(&key("M2")).is_none());

    assert!(commit(writer, &mut filters, new_macro("M99")));
    assert!(
        !writer.undo_state().redo.is_some(),
        "a new commit drops the redo steps"
    );
}

#[test]
fn an_undo_that_can_not_be_saved_changes_nothing_and_stays() {
    let tmp = tempfile::tempdir().unwrap();
    let data = crate::DataDir::at(tmp.path().join("data"));
    let library = crate::Library::from_yaml(DB).unwrap();
    let mut handle = LibraryHandle::writable(library, Saves::To(data.clone()));
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    assert!(commit(writer, &mut filters, new_macro("Bake")));
    let after = state(writer);
    std::fs::remove_dir_all(data.path()).unwrap();
    std::fs::write(data.path(), "not a folder").unwrap();
    assert!(writer.undo(live(&mut filters)).is_err());
    assert_eq!(state(writer), after);
    assert!(writer.undo_state().undo.is_some(), "the step stays");
    assert!(writer.save_error().is_some());
}

/// One random change, picked against the library as it is.
#[derive(Debug, Clone)]
enum Pick {
    NewMacro(u8),
    RenameMacro(u8, u8, bool),
    DeleteMacro(u8),
    NewProgram(u8),
    RenameProgram(u8, u8),
    DeleteProgram(u8),
    MacroDelay(u8, i32),
    ProgramTitle(u8),
    NewVariant(u8, u8),
    RenameVariant(u8, u8),
    DeleteVariant(u8),
}

fn picks() -> impl Strategy<Value = Pick> {
    prop_oneof![
        any::<u8>().prop_map(Pick::NewMacro),
        (any::<u8>(), 0u8..4, any::<bool>()).prop_map(|(a, b, c)| Pick::RenameMacro(a, b, c)),
        any::<u8>().prop_map(Pick::DeleteMacro),
        any::<u8>().prop_map(Pick::NewProgram),
        (any::<u8>(), 0u8..4).prop_map(|(a, b)| Pick::RenameProgram(a, b)),
        any::<u8>().prop_map(Pick::DeleteProgram),
        (any::<u8>(), 0..500i32).prop_map(|(a, d)| Pick::MacroDelay(a, d)),
        any::<u8>().prop_map(Pick::ProgramTitle),
        (any::<u8>(), 0u8..4).prop_map(|(a, b)| Pick::NewVariant(a, b)),
        (any::<u8>(), 0u8..4).prop_map(|(a, b)| Pick::RenameVariant(a, b)),
        any::<u8>().prop_map(Pick::DeleteVariant),
    ]
}

const NAMES: [&str; 4] = ["Farm", "inner", "Quest", "Game"];

fn op_for(writer: &Writer, pick: &Pick) -> Option<Op> {
    let library = writer.library();
    let macros: Vec<_> = library.macros().entries().map(|(id, _, _)| id).collect();
    let programs: Vec<_> = library.programs().entries().map(|(id, _, _)| id).collect();
    let macro_ = |i: u8| {
        let id = *macros.get(usize::from(i) % macros.len().max(1))?;
        library.target(id)
    };
    let program = |i: u8| {
        let id = *programs.get(usize::from(i) % programs.len().max(1))?;
        library.target(id)
    };
    let replace = |clear: bool| {
        Some(if clear {
            Replace::Clear
        } else {
            Replace::Overwrite
        })
    };
    let name = |n: u8| NAMES[usize::from(n)];
    let items: Vec<_> = library
        .programs()
        .entries()
        .flat_map(|(_, _, program)| program.items.entries().map(|(id, _, _)| id))
        .collect();
    let item = |i: u8| {
        let id = *items.get(usize::from(i) % items.len().max(1))?;
        library.target(id)
    };
    let variants: Vec<_> = library
        .variants
        .values()
        .flat_map(|variants| variants.entries().map(|(id, _, _)| id))
        .collect();
    let variant_ = |i: u8| {
        let id = *variants.get(usize::from(i) % variants.len().max(1))?;
        library.target(id)
    };
    Some(match pick {
        Pick::NewMacro(n) => new_macro(&format!("M{n}")),
        Pick::RenameMacro(i, n, clear) => {
            Op::rename(macro_(*i)?, EntityName::new(name(*n)), replace(*clear))
        }
        Pick::DeleteMacro(i) => Op::delete(macro_(*i)?),
        Pick::NewProgram(n) => Op::create(
            EntityName::<kind::Program>::new(format!("P{n}")),
            ProgramMeta::default(),
        ),
        Pick::RenameProgram(i, n) => {
            Op::rename(program(*i)?, EntityName::new(name(*n)), replace(true))
        }
        Pick::DeleteProgram(i) => Op::delete(program(*i)?),
        Pick::MacroDelay(i, delay) => {
            let mut draft = library.draft::<MacroMeta>(macro_(*i)?)?;
            draft.value.global_delay = *delay;
            Op::update(draft)
        }
        Pick::ProgramTitle(i) => {
            let mut draft = library.draft::<ProgramMeta>(program(*i)?)?;
            draft.value.window_title.push('x');
            Op::update(draft)
        }
        Pick::NewVariant(i, n) => Op::create(
            InItem {
                item: item(*i)?,
                name: EntityName::new(name(*n)),
                overwrite: false,
            },
            PngImage::png(vec![*n]),
        ),
        Pick::RenameVariant(v, n) => {
            Op::rename(variant_(*v)?, EntityName::new(name(*n)), replace(true))
        }
        Pick::DeleteVariant(v) => Op::delete(variant_(*v)?),
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Undoing every commit gives back the library as it was, identities
    /// and live filters included; redoing them gives back the last one.
    #[test]
    fn undo_inverts_every_commit_and_redo_inverts_every_undo(
        picks in prop::collection::vec(picks(), 1..12)
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::at(tmp.path().join("data"));
        data.create().unwrap();
        let mut handle = handle_at(&data);
        let writer = handle.writer().unwrap();
        let mut filters = vec![TagName::new("game/raid"), TagName::new("inner")];
        let first = (state(writer), filters.clone(), files(&data));
        let mut steps = 0;
        for pick in &picks {
            if let Some(op) = op_for(writer, pick) {
                if commit(writer, &mut filters, op) {
                    steps += 1;
                }
            }
        }
        let last = (state(writer), filters.clone(), files(&data));
        for _ in 0..steps {
            writer.undo(live(&mut filters)).unwrap();
        }
        prop_assert!(!writer.undo_state().undo.is_some());
        prop_assert_eq!((state(writer), filters.clone(), files(&data)), first);
        while writer.undo_state().redo.is_some() {
            writer.redo(live(&mut filters)).unwrap();
        }
        prop_assert_eq!((state(writer), filters.clone(), files(&data)), last);
    }
}

/// Deleting point Close clears Farm's Move, so Farm cannot run; undo gives
/// the point back and Farm runs again.
#[test]
fn clearing_a_reference_a_macro_needs_makes_it_unrunnable_until_undone() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let unrunnable = |writer: &Writer| {
        writer
            .library()
            .unrunnable()
            .map(|(name, _)| name.as_str().to_string())
            .collect::<Vec<_>>()
    };
    let errors = |writer: &Writer| {
        let findings = writer.library().action_findings(farm);
        findings.expect("Farm was checked").errors.len()
    };
    assert!(matches!(writer.library().runnable(farm), Some(Ok(_))));
    assert!(unrunnable(writer).is_empty());
    assert_eq!(errors(writer), 0);

    let game = writer.library().program(&key("Game")).unwrap();
    let close = game
        .coordinates
        .values()
        .find_map(|c| c.points.id(&key("Close")))
        .unwrap();
    let close = writer.library().target(close).unwrap();
    assert!(commit(writer, &mut filters, Op::delete(close)));
    assert!(matches!(writer.library().runnable(farm), Some(Err(_))));
    assert_eq!(unrunnable(writer), ["Farm"]);
    assert_eq!(errors(writer), 1);

    writer.undo(live(&mut filters)).unwrap();
    assert!(matches!(writer.library().runnable(farm), Some(Ok(_))));
    assert!(unrunnable(writer).is_empty());
    assert_eq!(errors(writer), 0);

    writer.redo(live(&mut filters)).unwrap();
    assert_eq!(unrunnable(writer), ["Farm"]);
}

/// A commit checks only the macros it changed: the others keep what was found.
#[test]
fn a_commit_checks_only_the_macros_it_changed() {
    let mut handle = handle();
    let writer = handle.writer().unwrap();
    let mut filters = Vec::new();
    let farm = writer.library().macros().id(&key("Farm")).unwrap();
    let new = Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("New"), MacroMeta::default());
    let before = writer.library().clone();
    assert!(commit(writer, &mut filters, new));
    let found = |library: &crate::Library| {
        std::ptr::from_ref(library.action_findings(farm).expect("checked"))
    };
    assert_eq!(found(&before), found(writer.library()), "New is another");

    let farm_target = writer.library().target(farm).unwrap();
    assert!(commit(writer, &mut filters, Op::duplicate(farm_target)));
    assert_eq!(found(&before), found(writer.library()), "a copy is another");
    let ids: Vec<_> = writer.library().macros().entries().map(|e| e.0).collect();
    assert_eq!(ids.len(), before.macros().len() + 2);
    assert!(ids
        .iter()
        .all(|id| writer.library().action_findings(*id).is_some()));
}
