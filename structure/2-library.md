# Plan 2: one door into the library, every change undoable

**End state** (I1, I2, I3, I14). This plan owns the model's store and the
commands. Plan 5 decides where each command shows, from the node's type;
the app has no UI code that could place one anywhere else.

## Fixes

- **S1** (High) An unparseable `programs:` loads as an empty catalog; the next save deletes every program.
- **S2** (High) Undo restores a macro's name in place, outside `commit`.
- **S9** (Med) Two commit doors and two load paths.
- **S10** (Med) The UI writes and deletes entity files outside `commit`.
- **S11** (Med) `Database` and `Library` are two in-memory models.
- **S29** (Low) Runtime catalog edits outside `commit`.
- **S30** (Med) CRUD spread over a dozen surfaces with different rules and undo (placement is plan 5's).

## The model and its door

- **One model.** `Library` is the only in-memory model. `Database` is a
  `pub(crate)` codec in persist behind `Library::load` / `Library::save`;
  startup and Settings → Data reload, import and move all call
  `Library::load`. The save stays synchronous (atomic, small files) until a
  measurement says otherwise.
- **Nothing lost on save.** A program entry that does not parse is kept as
  a `BrokenEntry` (the type broken macros already use), written back
  unchanged. A `programs:` value that is not a mapping is a load error: the
  library opens read-only and is never saved over.
- **One door.** `LibraryHandle` (persist) is `Writable(Writer)` or
  `ReadOnly(Library, LoadError)` and owns the last save failure; a
  read-only library has no `Writer`, so no caller can forget to check.
  `Library::commit` is `pub(crate)` and the handle is its only caller.
  `commit` takes the live holders (today the hotkey tag filters, which stay
  in settings) as non-`Option` `LiveHolders`; the settings owner saves
  `settings.yaml` when the report says a holder changed.
- **Everything commits.** `EntityTarget` gains macro-scoped targets
  (`Action { macro_key, id }`, `Variable { macro_key, name }`); `EntityOp`
  gains `Move { target, parent, index }`; a macro's `Update` carries a
  `MacroMeta` value (`#[derive(Fields)]`). Action-tree edits, variables,
  macro meta, YAML Apply, the recorder's inserts and every entity kind go
  through `commit`. `macros_mut` and `TreeHistory` are gone; run-time
  copies are made on the run's own clone.
- **Files only through persist.** Entity files are written by
  `EntityOp::SetProcessIcon`, screen caps (plain files, not entities) by
  `save_screen_cap`. `sqyre-ui` writes no files (clippy bans `std::fs`
  writers in its `clippy.toml`).
- **Runtime catalog edits** (monitor layout, General seed, recorder points)
  go through `LibraryHandle::runtime() -> RuntimeCatalog<'_>`, which cannot
  create, rename or delete entities outside the recorder's temporary
  program.
- **One history.** `commit` records the inverse ops; undo and redo commit
  them through the same path, so a rename is undone by a rename. A reload,
  an import and a move clear the history; nothing else does. The app reads
  it only as an `UndoState` from the handle (can undo or redo, and the next
  step's label), never as `History` itself.
- **Deletes move files to the trash.** A commit that deletes a file (an
  item, mask, atlas or icon variant, or a program that owns one) moves it
  into the data folder's `trash/`, and its inverse moves it back, so every
  delete is one undo step like any other. The trash outlives the history:
  it is pruned at startup by age (`TRASH_KEEP_DAYS`, 30), so a file whose
  undo step is gone can still be recovered by hand.
- **One command set.** `Command`: `New`, `Duplicate`, `Rename`, `Delete`,
  `Move`, `Save`, `Revert`, `Undo`, `Redo`, each with a label, icon,
  `enabled` and `run`. A button, menu item, shortcut and the palette all
  run the same command on the focused panel's selection.
- **Drafts.** Forms edit a typed `Draft<T>` (view state, plan 5) that has
  no access to the library. Save is one `Update` commit and one undo step;
  Revert drops it. Adding or removing a row inside a draft edits the draft.
  Structural commands commit at once. A draft whose target a commit
  changed is rebased, or shown stale with Revert.

## CRUD enforced by type

What a kind allows, how a change reaches the library and when it may skip
undo are types, so a wrong CRUD path does not compile:

```rust
// domain: one declaration per kind gives both the capabilities and the command list
entity_kind!(Macro:    New, Duplicate, Rename, Delete);
entity_kind!(Action:   New, Duplicate, Delete, Move);     // no Rename
entity_kind!(Variable: New, Rename, Delete);
entity_kind!(Item:     New, Duplicate, Rename, Delete(files)); // moves files to the trash
// expands to `impl Renamable for Macro {}` … and `Macro::COMMANDS`

// persist: ops are built only through capability-bounded constructors
impl Op {
    pub fn rename<K: Renamable>(t: Target<K>, to: Name<K>) -> Op;
    pub fn delete<K: Deletable>(t: Target<K>) -> Op;  // K::FILES go to the trash
    pub fn update<T: Fields>(d: Draft<T>) -> Op;      // the only way a draft leaves view state
    pub fn r#move<K: Movable>(t: Target<K>, parent: ActionId, index: usize) -> Op;
}

// persist: the one door, by typestate
pub enum LibraryHandle { Writable(Writer), ReadOnly(Library, LoadError) }
impl Writer {
    pub fn preview(&self, ops: Vec<Op>) -> Result<Checked, CommitError>;
    pub fn commit(&mut self, c: Checked, holders: LiveHolders) -> ChangeReport;
    pub fn undo(&mut self) -> Option<ChangeReport>;
    pub fn redo(&mut self) -> Option<ChangeReport>;
    pub fn undo_state(&self) -> UndoState;
}
```

- **Capabilities.** An op for something a kind does not allow (renaming an
  action, moving a program) has no constructor. `K::COMMANDS` comes from
  the same declaration as the trait impls, so the commands a node offers
  and the ops that exist cannot disagree.
- **Names.** `Name<K>` is the kind's `EntityName<K>` (plan 1), so a macro
  name cannot rename an item.
- **Checked.** `Op`'s fields are private; `commit` takes only a `Checked`
  from `preview`, which validates, resolves references and computes the
  inverse ops.
- **Undo.** `History` is private to persist and filled only by `commit`;
  every change is an undo step by construction, file deletes included.
  Outside persist it is visible only as `UndoState`.
- **Drafts.** `Op::update(draft)` is the only way a draft leaves view state,
  and only the `Save` command calls it.
- **What stays a test:** inverse ops restore the library (property test);
  the enablement table per kind × selection state.

## Steps

### One door (first after plan 0)

1. Keep broken program entries (`BrokenMacro` → `BrokenEntry`, move-only
   first), with the S1 repro test: a bad entry beside a good one survives a
   macro commit and reload. Non-mapping `programs:` is a load error and
   the library is read-only.
2. `Library::load` / `save`; `Database` `pub(crate)`; delete its public
   mutators and `RefCell` cache; `demo_data` builds through `commit`.
3. `LibraryHandle` (`Writable` / `ReadOnly`) with `LiveHolders`;
   `Workspace::commit` and `DataEditor::commit` route through it;
   `Workspace.hotkey_tag_filters` goes. Test: a program rename from the
   macro side rewrites the tag filters. Until step 11, `macros_mut` is
   reachable only through the handle.
4. `EntityOp::SetProcessIcon` and `save_screen_cap` (one `utc_stamp()`
   shared with `backup.rs`); delete `save_process_icon_png` and
   `clear_process_icon`; ban `std::fs` writers in `sqyre-ui`.
5. `RuntimeCatalog<'_>`.

### Every change a commit (after plan 1's derive and names, steps 5–10)

Measure `commit` (it clones the library and writes all of `db.yaml`) on a
large library before tree edits start committing; if needed, copy-on-write
per macro behind the same atomic save.

6. `entity_kind!` with the capability traits and `COMMANDS`; macro-scoped
   targets; table tests over every kind.
7. Typed `Op` constructors; action and variable ops (validated with
   `validate_action_tree_persist`); `MacroMeta`.
8. `Checked`; inverse ops; file deletes through `trash/` with the
   startup prune (`TRASH_KEEP_DAYS`). Property test: random op sequences,
   file deletes included, commit then commit(inverse) restores library and
   files.
9. Private `History` with undo and redo, read as `UndoState`; cleared by
   reload, import and move (a test each).
10. `Command`, `Draft<T>` and their dispatch on plan 5's intents;
    enablement table.
11. With plan 5's last page: delete `TreeHistory`, `macros_mut` and
    `macros_mut_and_catalog`; `crates/AGENTS.md` says entities change only
    through `commit`.
