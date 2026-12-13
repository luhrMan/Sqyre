use crate::op::{Op, Replace};
use crate::{LibraryHandle, LiveHolders, Saves, Writer, UNDO_LIMIT};
use proptest::prelude::*;
use sqyre_next_domain::{kind, EntityName, MacroMeta, NameKey, ProgramMeta, TagName};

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
    assert!(writer.undo_state().can_redo && !writer.undo_state().can_undo);

    writer.redo(live(&mut filters)).unwrap();
    assert_eq!(state(writer), after);
    assert_eq!(filters, [TagName::new("Quest/raid")]);
    assert_eq!(
        writer.library().target(game.id()),
        Some(game),
        "the target still names it"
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
    while writer.undo_state().can_undo {
        writer.undo(live(&mut filters)).unwrap();
        undone += 1;
    }
    assert_eq!(undone, UNDO_LIMIT, "the oldest steps went");
    assert!(writer.library().macro_(&key("M1")).is_some());
    assert!(writer.library().macro_(&key("M2")).is_none());

    assert!(commit(writer, &mut filters, new_macro("M99")));
    assert!(
        !writer.undo_state().can_redo,
        "a new commit drops the redo steps"
    );
    writer.set_saves(Saves::Never);
    assert_eq!(
        writer.undo_state(),
        crate::UndoState::default(),
        "a move clears it"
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
    assert!(writer.undo_state().can_undo, "the step stays");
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
        let mut handle = handle();
        let writer = handle.writer().unwrap();
        let mut filters = vec![TagName::new("game/raid"), TagName::new("inner")];
        let first = (state(writer), filters.clone());
        let mut steps = 0;
        for pick in &picks {
            if let Some(op) = op_for(writer, pick) {
                if commit(writer, &mut filters, op) {
                    steps += 1;
                }
            }
        }
        let last = (state(writer), filters.clone());
        for _ in 0..steps {
            writer.undo(live(&mut filters)).unwrap();
        }
        prop_assert!(!writer.undo_state().can_undo);
        prop_assert_eq!((state(writer), filters.clone()), first);
        while writer.undo_state().can_redo {
            writer.redo(live(&mut filters)).unwrap();
        }
        prop_assert_eq!((state(writer), filters.clone()), last);
    }
}
