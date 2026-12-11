# Plan 01: one door into the library

**End state** (I1, I2, I3):

- `Library` is the only in-memory model. `Database` is a `pub(crate)` codec
  in persist behind `Library::load` / `Library::save`; startup and
  Settings → Data reload, import and move all call `Library::load`.
- A program entry that does not parse is kept as a `BrokenEntry` (the type
  broken macros already use), written back unchanged. A `programs:` value
  that is not a mapping is a load error: the library opens read-only and is
  never saved over.
- `LibraryHandle` (persist) owns the `Library` and the last save failure.
  `Library::commit` is `pub(crate)` and the handle is its only caller.
  `LibraryHandle::commit(ops, LiveHolders)` takes the live holders (today
  the hotkey tag filters, which stay in settings) as non-`Option` fields;
  the settings owner saves `settings.yaml` when the report says a holder
  changed.
- Entity files are written only by persist: `EntityOp::SetProcessIcon`, and
  `save_screen_cap` for screen caps (plain files, not entities). `sqyre-ui`
  writes no files (clippy bans `std::fs` writers in its `clippy.toml`).
- Runtime catalog edits (monitor layout, General seed, recorder points) go
  through `LibraryHandle::runtime() -> RuntimeCatalog<'_>`, which cannot
  create, rename or delete entities outside the recorder's temporary
  program.

## Steps

1. Keep broken program entries (`BrokenMacro` → `BrokenEntry`, move-only
   first), with the S1 repro test: a bad entry beside a good one survives a
   macro commit and reload. Non-mapping `programs:` is a load error and
   the library is read-only.
2. `Library::load` / `save`; `Database` `pub(crate)`; delete its public
   mutators and `RefCell` cache; `demo_data` builds through `commit`.
3. `LibraryHandle` with `LiveHolders`; `Workspace::commit` and
   `DataEditor::commit` route through it; `Workspace.hotkey_tag_filters`
   goes. Test: a program rename from the macro side rewrites the tag
   filters. Until plan 10 removes in-place edits, `macros_mut` is reachable
   only through the handle.
4. `EntityOp::SetProcessIcon` and `save_screen_cap` (one `utc_stamp()`
   shared with `backup.rs`); delete `save_process_icon_png` and
   `clear_process_icon`; ban `std::fs` writers in `sqyre-ui`.
5. `RuntimeCatalog<'_>`.

The save stays synchronous (atomic, small files) until a measurement says
otherwise.
