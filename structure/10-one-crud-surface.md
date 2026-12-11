# Plan 10: every change is a typed, undoable commit

**End state** (I1, I14). This plan owns the model and the commands. Plan 11
decides where each command shows, from the node's type; the app has no UI
code that could place one anywhere else.

- **Everything commits.** `EntityTarget` gains macro-scoped targets
  (`Action { macro_key, id }`, `Variable { macro_key, name }`); `EntityOp`
  gains `Move { target, parent, index }`; a macro's `Update` carries a
  `MacroMeta` value (`#[derive(Fields)]`). Action-tree edits, variables,
  macro meta, YAML Apply, the recorder's inserts and every entity kind go
  through `commit`. `macros_mut` and `TreeHistory` are gone; run-time
  copies are made on the run's own clone.
- **One history.** `commit` records the inverse ops; undo and redo commit
  them through the same path, so a rename is undone by a rename. A commit
  that deletes a file (an item, mask, atlas or icon variant, or a program
  that owns one), a reload, an import and a move clear the history.
- **One command set.** `Command`: `New`, `Duplicate`, `Rename`, `Delete`,
  `Move`, `Save`, `Revert`, `Undo`, `Redo`, each with a label, icon,
  `enabled` and `run`. A button, menu item, shortcut and the palette all
  run the same command on the focused panel's selection.
- **Drafts.** Forms edit a typed `Draft<T>` (view state, plan 11); Save is
  one `Update` commit and one undo step; Revert drops it. Adding or
  removing a row inside a draft edits the draft. Structural commands commit
  at once. A draft whose target a commit changed is rebased, or shown stale
  with Revert.

## CRUD enforced by type

What a kind allows, how a change reaches the library and when it may skip
undo are types, so a wrong CRUD path does not compile:

```rust
// domain: one declaration per kind gives both the capabilities and the command list
entity_kind!(Macro:    New, Duplicate, Rename, Delete);
entity_kind!(Action:   New, Duplicate, Delete, Move);     // no Rename
entity_kind!(Variable: New, Rename, Delete);
entity_kind!(Item:     New, Duplicate, Rename, Delete(files)); // deletes files
// expands to `impl Renamable for Macro {}` … and `Macro::COMMANDS`

// persist: ops are built only through capability-bounded constructors
impl Op {
    pub fn rename<K: Renamable>(t: Target<K>, to: Name<K>) -> Op;
    pub fn delete<K: Deletable>(t: Target<K>) -> Op;  // K::FILES picks Reversible / Irreversible
    pub fn update<T: Fields>(d: Draft<T>) -> Op;      // the only way a draft leaves view state
    pub fn r#move<K: Movable>(t: Target<K>, parent: ActionId, index: usize) -> Op;
}

// persist: the one door, by typestate
pub enum LibraryHandle { Writable(Writer), ReadOnly(Library, LoadError) }
impl Writer {
    pub fn preview(&self, ops: Vec<Op>) -> Result<Checked, CommitError>;
    pub fn commit(&mut self, c: Checked<Reversible>, holders: LiveHolders) -> ChangeReport;
    pub fn commit_irreversible(&mut self, c: Checked<Irreversible>, ok: Confirmed, holders: LiveHolders) -> ChangeReport;
    pub fn undo(&mut self) -> Option<ChangeReport>;
    pub fn redo(&mut self) -> Option<ChangeReport>;
}
```

- **Capabilities.** An op for something a kind does not allow (renaming an
  action, moving a program) has no constructor. `K::COMMANDS` comes from
  the same declaration as the trait impls, so the commands a node offers
  and the ops that exist cannot disagree.
- **Names.** `Name<K>` is the kind's `EntityName<K>` (plan 03), so a macro
  name cannot rename an item.
- **One door.** `Op`'s fields are private; `commit` takes only a `Checked`
  from `preview`, which validates, resolves references and decides
  reversibility. A read-only library has no `Writer`, so no caller can
  forget to check.
- **Undo.** `History` is private to persist and filled only by `commit`;
  every change is an undo step by construction. A file-deleting commit
  needs `Confirmed`, which only the dispatcher builds, from a Prompt
  surface's Confirm intent (plan 11), so it cannot skip its confirm.
- **Drafts.** `Draft<T>` has no access to the library; it leaves view state
  only as `Op::update(draft)`, which only the `Save` command calls.
- **What stays a test:** inverse ops restore the library (property test);
  the enablement table per kind × selection state.

## Steps

1. `entity_kind!` with the capability traits and `COMMANDS`; macro-scoped
   targets; table tests over every kind.
2. Typed `Op` constructors; action and variable ops (validated with
   `validate_action_tree_persist`); `MacroMeta`.
3. `Writer` / `ReadOnly`, `Checked`, `Confirmed`; inverse ops. Property
   test: random op sequences without file deletes, commit then
   commit(inverse) restores library and files.
4. Private `History` with undo and redo; cleared by irreversible commits,
   reload, import and move (a test each).
5. `Command`, `Draft<T>` and their dispatch on plan 11's intents;
   enablement table.
6. With plan 11's last page: delete `TreeHistory`, `macros_mut` and
   `macros_mut_and_catalog`; `crates/AGENTS.md` says entities change only
   through `commit`.

Measure `commit` (it clones the library and writes all of `db.yaml`) on a
large library before tree edits start committing; if needed, copy-on-write
per macro behind the same atomic save.
