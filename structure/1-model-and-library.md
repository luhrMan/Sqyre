# Plan 1: the model and its library

**End state** (I1–I3, I6, I11, I14, I20–I23): each model rule is stated
once, on its type, and every consumer reads it there; each field's spec is
derived from its type. `Library` is the only model, with one load, one
commit door, nothing lost on save, every change a commit, one undo history
and one `Command` set.

**Fixes:** S1, S2, S4, S9–S11, S16, S29, S30, S34, S41–S52, S54.

## The door

- **One model.** `Database` is a `pub(crate)` codec behind `Library::load`
  / `save`; startup, reload, import and move all call `Library::load`.
- **Nothing lost.** An entry that does not parse is a `BrokenEntry`, kept
  and written back unchanged, key included. A `programs:` that is not a
  mapping is a load error.
- **Typestate.** `LibraryHandle` is `Writable(Writer)` or
  `ReadOnly(Library, LoadError)` and owns the last save failure;
  `Library::commit` is `pub(crate)` and takes the live holders (hotkey tag
  filters) as `LiveHolders`.
- **Everything commits:** tree edits, variables, macro meta, YAML Apply,
  recorder inserts, every entity kind. Entity files change only through
  ops; screen caps through `save_screen_cap`; `sqyre-ui` writes no files.
  Runtime edits (monitor layout, General seed, recorder points) go through
  `RuntimeCatalog<'_>`.
- **One history.** `commit` records inverse ops; undo and redo commit them;
  reload, import and move clear it; outside persist it is only
  `UndoState`. Deleted files go to `trash/` (inverse brings them back),
  pruned at startup after `TRASH_KEEP_DAYS` (30).
- **One command set:** `New`, `Duplicate`, `Rename`, `Delete`, `Move`,
  `Save`, `Revert`, `Undo`, `Redo`. Forms edit a `Draft<T>`; Save is one
  `Update` commit; a draft whose target changed is rebased or shown stale.

```rust
entity_kind!(Macro:    New, Duplicate, Rename, Delete);
entity_kind!(Action:   New, Duplicate, Delete, Move);
entity_kind!(Variable: New, Rename, Delete);
entity_kind!(Item:     New, Duplicate, Rename, Delete(files));

impl Op {   // private fields; no constructor for what a kind does not allow
    pub fn rename<K: Renamable>(t: Target<K>, to: Name<K>) -> Op;
    pub fn delete<K: Deletable>(t: Target<K>) -> Op;
    pub fn update<T: Fields>(d: Draft<T>) -> Op;
    pub fn r#move<K: Movable>(t: Target<K>, parent: ActionId, index: usize) -> Op;
}
pub enum LibraryHandle { Writable(Writer), ReadOnly(Library, LoadError) }
impl Writer {
    pub fn preview(&self, ops: Vec<Op>) -> Result<Checked, CommitError>;
    pub fn commit(&mut self, c: Checked, holders: LiveHolders) -> ChangeReport;
    pub fn undo(&mut self) -> Option<ChangeReport>;
    pub fn redo(&mut self) -> Option<ChangeReport>;
    pub fn undo_state(&self) -> UndoState;
}
```

## Rules on types

- **One default (I20).** `wire_default!` gives `Default`, serde default and
  skip predicate; every value round-trips (an emptied output variable is
  `''`). `ActionKind::blank` seeds new actions.
- **One relevance rule (I21).** `ignores(key)` on the holding type,
  composed through flattened members. An ignored field is unread,
  unchecked, hidden and kept. Rules: Wait's mode, Focus Window's previous,
  Move's smooth, a unary clause's right side, a detection's timing (Once)
  and max iterations (no repeat), Image Search's sort-then (Manual) and tag
  priority (not Tags), a mask's unused geometry.
- **Closed sets are enums (I22):** `HorizontalOrder`, `VerticalOrder`,
  `HotkeyTrigger`, `HotkeyWhileRunning`, `CoordKind`, `ActionCategory`.
  An unknown word is a decode error (broken entry). Option lists are
  `ALL` with `label`.
- **Type facts (I23).** `ActionType::has_field` gives `is_branch` and
  `has_else`; `meta` is one exhaustive `const fn`; placement (a Navigate
  Key only directly under a Navigate Select) is one rule read by
  `can_insert_at`, paste and validate.
- `EntryCheck { Ok, Warn(String), Error(ValidateError) }`; macro delays
  `Bounded`.
- **One action type per behaviour.** `Press { input: Key | Button, state }`
  for Click, Key and Navigate Select's select; `Scroll { direction }`;
  `Loop { name, count: Option<NonZeroU32>, condition, subactions }`
  absorbs While; `delay_class` from the value; `search_area` in
  `DetectionBranch`; `name` an optional field of each action. Old wire
  forms load as broken entries.

## The spec is the type

`#[derive(Fields)]` (crate `sqyre-fields-derive`) replaces `field_list!`,
`action_fields!` and the `f(...)` rows: wire key from serde (drift test
stays), default from `wire_default!`, kind from the field type's
`FieldType`, label from the name, help from the doc comment (required),
order from declaration, group from a flattened nested struct. Closed
attribute set: `kind`, `output`, `label`, `advanced`, `summary`, `skip`,
`place`. Kind-bearing strings are newtypes: `EntityName<K>`, `VarName`,
`CoordRef<K>`, `Rgb` / `ColorSource`.

## Names and program entities

- `NameKey::of(&str)` (`caseless`, trimmed, no locale) is the only name
  comparison; every lookup takes `&NameKey`; names are private; a taken
  key is refused naming its holder; a duplicate on load is broken.
- Program, item, point, search area, mask and atlas are serde domain types
  with the derive and `wire_check`; `ProgramCatalog` keeps only indexing
  and files. `MonitorSlot`, `GridSize` (`NonZeroU32`), one atlas member
  list with `enabled`, coordinates as `Resolution → { scale, points,
  search_areas }`.

## Steps

Hand-drawn screens change only as far as a type change forces.

**Door** (after plan 0)

1. ~~`BrokenEntry` for programs~~ (done: `10995cab`, `de8c594e`,
   `13ce3e8e`).
2. ~~`Library::load` / `save`; `Database` `pub(crate)`~~ (done:
   `aad76e89`).
3. ~~`LibraryHandle` with `LiveHolders`; `Workspace.hotkey_tag_filters`
   goes~~ (done: `aba9b397`).
4. ~~`SetProcessIcon` op, `save_screen_cap`; clippy bans `std::fs`
   writers in `sqyre-ui`~~ (done: `d2bd97b6`, `9d5ea681`, `4ce68a7f`; the
   process icon is `SetImage` on the program).
5. ~~`RuntimeCatalog<'_>`~~ (done: `d2a16a84`).

**Rules on types** (any time; before the derive)

6. ~~`wire_default!`; omitted-defaults and round-trip tests~~ (done:
   `052267bc`).
7. ~~`ignores` composed with the rules above; table test in validate~~
   (done: `de18c581`).
8. Fewer action types (after plan 2 step 1), one commit each with maps and
   golden fixtures.

**Derive and names** (after 5–8)

9. `sqyre-fields-derive`; `trybuild` cases with our messages.
10. `EntityName<K>`, `VarName`, `CoordRef<K>`, `Rgb`.
11. Rows, nested structs, `ActionKind`; macros and rows deleted; golden
    YAML re-blessed once.
12. `NameKey` (ASCII, `ß`/`ss`, composed `é`, Turkish `İ`, whitespace).
13. Uniqueness by key in `commit` and at load.
14. Every lookup by key, one family per commit; `Foo` / `foo` table test.

**Commits** (after 9–14; measure `commit` on a large library first)

15. `entity_kind!`, capabilities and `COMMANDS`; macro-scoped targets.
16. Typed `Op` constructors; action and variable ops; `MacroMeta`.
17. `Checked`, inverse ops, `trash/`; property test.
18. Private `History`, `UndoState`; cleared by reload, import, move.
19. `Command`, `Draft<T>`, dispatch on plan 4's intents; enablement table.

**Any time**

20. ~~Enums, one commit each~~ (done: `182f6eea` order, `b8b8d0f8`
    trigger; `HotkeyWhileRunning` and `CoordKind` already were;
    `ActionCategory` goes with step 21).
21. ~~`has_field`, branch facts, `ActionCategory`, `meta`, placement.~~
    (done)
22. ~~`EntryCheck`; bounded macro delays.~~ (done)

**Program entities** (after plan 3 step 13)

23. Golden `db.yaml` fixtures for every entity kind, byte-stable.
24. Program entity types with the derive and wire check.
25. Persist uses serde; `parse.rs`'s walks and `encode.rs`'s merge go.
26. The YAML Builder and import check programs like macros.

**Last** (with plan 4's last page)

27. Delete `TreeHistory`, `macros_mut`, `macros_mut_and_catalog`;
    `crates/AGENTS.md` says entities change only through `commit`.
