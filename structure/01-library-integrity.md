# Plan 01: one door into the library

Status: planned. Findings: S1, S2, S9, S10, S11, S29. Invariants: I1, I2, I3.
Scope: `sqyre-persist` (`database.rs`, `library/`, `programs/`),
`sqyre-ui` (`tree/history.rs`, `data_editor/persist.rs`,
`data_editor/variants.rs`, `settings/data.rs`), `sqyre-app`
(`app/load.rs`, `app/workspace.rs`, `app/edit/editor.rs`). Behavior map:
[`docs/examples/ui/entities.md`](../docs/examples/ui/entities.md).

Builds on `docs/plans/entity-crud.md` (done). That plan made `commit` the
path for creates, renames and deletes. This one closes the doors it left
open: undo, file writes from the UI, a second commit wrapper, a second load
path, and the raw-YAML side model that can drop data.

## Why

### S1 — a broken `programs:` section deletes every program

- `app/load.rs:156-160` and `ui/settings/data.rs:445-448` both do
  `db.program_catalog().unwrap_or_default()`. `ProgramCatalog::from_yaml_value`
  fails when `programs:` is not a mapping or a key is not a string
  (`programs/mod.rs:44-56`). The error is dropped and the catalog is empty.
- `Database::save_working_copy` (`programs/monitor_seed.rs:83-88`) calls
  `set_programs_from_catalog`, and `ProgramCatalog::to_yaml_value`
  (`programs/mutate.rs:30-46`) writes **only** the programs in the catalog.
  Previous programs not in it are dropped.
- So: one hand edit that makes `programs:` unparseable, then any save (even a
  macro edit), and every program, item, point, area, mask and atlas is gone
  from `db.yaml`. Macros that fail to decode are kept in `broken`; programs
  have no such path.

### S2 — undo renames a macro behind `commit`'s back

- `TreeSnapshot` stores `MacroMetaSnap` with the macro's `name`
  (`ui/tree/history.rs:9-45`), and `apply_snapshot` writes it back in place.
- `replace_selected_macro` (`app/edit/editor.rs:420-462`) records a snapshot
  under the **old** name, commits `Update` + `Rename`, then
  `finish_rename` moves the history to the new name.
- Undo then sets `m.name` back to the old name through `macros_mut`: Run
  Macro actions elsewhere still name the new name, nothing checks that the
  old name is still free, the history is now keyed under a name the macro no
  longer has, and the next save writes the old name.

### S9 — two commit doors, two load paths

- `Workspace::commit` (`app/workspace.rs:32-43`) passes no live holders and
  records failures in `save_error`. `DataEditor::commit`
  (`ui/data_editor/persist.rs:140-160`) passes `HotkeyTagFilters` and reports
  to its `StatusBanner`. A program rename done through the first would leave
  the tag filters stale; today the app only creates programs, so this is
  latent.
- Load is written twice (startup, and Settings → Data reload/import/move),
  each building `Library` from `Database` by hand.

### S10 — the UI writes entity files itself

- Process icons: `save_process_icon_png` (`ui/data_editor/persist.rs:110-125`)
  writes `images/process/{program}.png`; `ProgramCatalog::clear_process_icon(&self)`
  (`persist/programs/mutate.rs:133-139`) deletes it from a shared borrow and
  ignores the error.
- Screen caps: `ui/data_editor/variants.rs:549-580` creates the folder and
  writes the PNG from a spawned thread, with its own UTC date code (also in
  `persist/backup.rs`).
- These changes produce no `ChangeReport`, so caches are invalidated by hand.

### S11 — two models of the same data

- `Database` (`database.rs:38-46`) has `pub macros`, `pub broken`,
  `pub programs: Value` and a `RefCell` catalog cache. Writing `programs`
  directly leaves the cache stale. `replace_macros` and
  `set_programs_from_catalog` are public mutators only `demo_data` uses
  outside persist.
- Every commit clones the whole library (`library/ops.rs:202`) and the save
  serializes all of `db.yaml` on the UI thread.

### S29 — documented edits outside commit

`library/runtime.rs` changes the catalog for monitor layout, the General
seed and recorded points. They are named, but nothing stops them from
growing into renames or deletes.

## Decisions

- `Library` is the only in-memory model. `Database` becomes a private codec
  inside persist: `Library::load(path) -> Result<LoadedLibrary>` and
  `Library::save(&self, path)`. No other crate names `Database`.
- A program entry that does not parse is kept, like a broken macro:
  `Library.broken_programs: BTreeMap<String, BrokenEntry>`, written back
  unchanged, its name taken, shown in the Data Editor with its error. A
  `programs:` value that is not a mapping is a load error, not an empty
  catalog; the app opens read-only with the error and does not save.
- Undo: owner's decision (2026-12-10) is that every change, including tree
  edits and YAML Apply, goes through `commit` with one library-wide undo
  ([plan 10](10-one-crud-surface.md)). Until plan 10 lands, a stopgap keeps
  today's tree undo from touching the macro's name (Phase D).
- `Library::commit` is called from exactly one place: a `LibraryHandle`
  **in `sqyre-persist`**, so `commit` can be `pub(crate)` and a call that
  bypasses the handle does not compile. The handle owns the `Library`, the
  save function, and the last save failure, which the UI reports to
  `Problems` (plan 05). Other crates get `&Library` from it and change it
  only through `LibraryHandle::commit`. `Workspace` and `DataEditor` hold
  or borrow the handle.
- **Live holders are a required argument** (owner's decision,
  2026-12-10). The hotkey tag filters stay in settings
  (`settings.runtime.hotkey_tag_filters`) and `Workspace` drops its copy.
  `LibraryHandle::commit(&mut self, ops, holders: LiveHolders<'_>)` takes a
  struct whose fields are not `Option` (today one:
  `hotkey_tag_filters: &mut Vec<String>`), so a caller that leaves one out
  does not compile. The `ChangeReport` says when a holder changed; the
  settings owner then saves `settings.yaml`, as `DataEditor::commit` does
  today. The handle never writes settings.
- **In-place body edits until plan 10.** `Library::macros_mut` becomes
  `pub(crate)` and `LibraryHandle::macros_mut()` is its one caller, so the
  16 call sites keep working through the handle; plan 10 step 20 deletes
  both.
- Entity files are written by persist inside `commit`:
  `EntityOp::SetImage` already exists for variants; add
  `EntityOp::SetProcessIcon { program, rgba: Option<RgbaImage> }` and
  a persist function `save_screen_cap` for screen caps, which are plain
  files, not entities (owner's decision, 2026-12-10).
- Runtime catalog edits move behind a `RuntimeCatalog<'_>` view whose methods
  cannot create, rename or delete entities, except inside the macro
  recorder's temporary program (`reset_recording_program` creates it when
  missing; `replace_recorded_points` replaces its points).
- The save stays synchronous for now (atomic write, small files). Measure
  before moving it to a worker: a worker adds an ordering problem the store
  does not have today.

## Steps

### Phase A — Stop the data loss (S1)

1. **Repro test.** In `persist/library/tests.rs`: load a `db.yaml` whose
   `programs:` has one valid program and one entry with a non-string key,
   commit a macro edit, reload: the valid program and the raw bad entry are
   both still there. Fails today. Mark it `#[ignore = "S1"]` only if the
   commit gate requires; otherwise land it with step 2.
2. **Keep broken program entries.** `ProgramCatalog::from_yaml_value` returns
   the catalog plus `broken: BTreeMap<String, BrokenEntry>`; `to_yaml_value`
   writes broken entries back unchanged. Same `BrokenEntry` type as
   `BrokenMacro` (rename `BrokenMacro` → `BrokenEntry` in a move-only commit
   first).
3. **Refuse to save over an unreadable section.** A non-mapping `programs:`
   is a `PersistError::InvalidShape` at load; `app/load.rs` and the reload
   path show it and set the library read-only (no `commit` until reload).
   Example Map rule + test in `entities.md`.

### Phase B — One load path (S9 load, S11)

4. **`Library::load` / `Library::save`.** Move `Database` construction,
   catalog parse, broken entries and General seeding behind them; both
   `app/load.rs` and `settings/data.rs` call `Library::load`.
5. **Make `Database` `pub(crate)` in persist** (the compile check for I3:
   no other crate can name it). Delete `replace_macros`,
   `set_programs_from_catalog` from the public API; `demo_data` builds a
   library through `commit` (it becomes test-only in plan 06).
6. **Drop the `RefCell` cache.** With `Database` internal and parsed once at
   load, the cache has no reader.

### Phase C — One commit door (S9 commit)

7. **`LibraryHandle`.** In `sqyre-persist`: owns the `Library` and the
   save-failure state; `commit(&mut self, ops, holders: LiveHolders<'_>)
   -> Result<ChangeReport, CommitError>`; `macros_mut()` until plan 10;
   `library(&self) -> &Library`. `Library::commit` becomes `pub(crate)` in
   the same commit (the compile check for I1 and I3).
8. **Route `Workspace::commit` and `DataEditor::commit` through it.** Delete
   both wrappers' bodies and `Workspace.hotkey_tag_filters`; both pass the
   settings' list in `LiveHolders`. Test: a program rename committed from the macro side
   rewrites hotkey tag filters (fails today through `Workspace::commit`).

### Phase D — Stopgap: tree undo cannot rename (S2)

The full fix is plan 10 (library-wide undo through `commit`, `TreeHistory`
deleted). This phase only closes the hole until then.

9. **Test first.** Apply YAML that renames a macro, then undo: today the name
   reverts in place without `commit`. The test asserts the name is unchanged
   after undo (the body still reverts).
10. **Drop `name` from `MacroMetaSnap`.** `apply_to` no longer writes the
    name. Rule in `action-tree.md`: tree undo never renames; renames are
    undone by plan 10's history.

### Phase E — Files through persist (S10)

11. **Process icons.** `EntityOp::SetProcessIcon`; remove
    `save_process_icon_png` from the UI and `clear_process_icon` from the
    catalog's public API. The `ChangeReport` drives icon cache invalidation.
12. **Screen caps.** Persist function `save_screen_cap(area, image)` with the
    timestamp helper shared with `backup.rs` (one `utc_stamp()` in persist).
    The UI calls it from the job runner (plan 05).

### Phase F — Fence the runtime edits (S29)

13. **`RuntimeCatalog<'_>`.** `LibraryHandle::runtime()` returns a view with
    `apply_monitor_layout`, `set_monitor_rects`, `seed_general`,
    `reset_recording_program`, `replace_recorded_points` and nothing else.
    `library/runtime.rs` moves behind it.

## Tests

- Phase A: the S1 repro, plus round-trip of broken program entries.
- Phase C: holder test through the macro-side door.
- Phase D: rename-then-undo keeps the new name.
- Phase E: committing a process icon invalidates `IconCache` via the report.
- Coverage floor for `sqyre-persist` stays ≥ 77 and should rise.

## Risks

- Phase D is a stopgap: between it and plan 10, undoing an Apply that renamed
  a macro reverts the body but leaves the new name.
- `Library::load` touches the first frame. Keep `make smoke` green and check
  startup time with a large `db.yaml`.

## Compile-time checks this plan lands

- `Database` is `pub(crate)` (step 5): naming it outside persist does not
  compile.
- `Library::commit` is `pub(crate)`; `LibraryHandle` is the only caller
  (step 7). Plan 09's grep for `commit` calls is not needed.
- The catalog's runtime mutators are reachable only through
  `RuntimeCatalog<'_>` (step 13): renames are not methods on it, and its
  only deletes are the recording program's points.
- `LiveHolders` fields are not `Option` (step 7): a commit that leaves out
  the tag filters does not compile.
- `clear_process_icon(&self)` is deleted and the process-icon writers are
  `pub(crate)` in persist (step 11).
- UI file writes: after step 12, `crates/sqyre-ui/clippy.toml` bans
  `std::fs::{write, create_dir, create_dir_all, remove_file, remove_dir_all, rename, copy}`
  and `std::fs::File::create`, with no `#[expect]` in `sqyre-ui`. A
  per-crate `clippy.toml` replaces the root one rather than merging, so it
  repeats the root bans; plan 09's diff-quality check fails if it stops
  containing every root entry.

## Done when

- No crate outside persist names `Database` or calls `Library::commit`
  except through `LibraryHandle` (compile errors), and `sqyre-ui` writes no
  files (clippy). `sqyre-app` writes only its own startup files (instance
  lock, desktop entry, memory log), never library or entity data.
- A saved library never loses an entry it loaded (I2), tested for macros and
  programs.
- Undo cannot change a macro's name without `commit`.
