# Plan 03: one rule per identity question

Status: planned. Findings: S4, S7, S22, S34. Invariants: I6, I7.
Scope: `sqyre-domain` (`macro_model.rs`, `rename.rs`, `variables.rs`,
`entity_refs.rs`, a new `name_key.rs`), root `Cargo.toml` (`caseless`),
`sqyre-persist` (`library/`, `programs/`), `sqyre-executor`
(`actions/submacro.rs`), `sqyre-app` (`app/run/`, `app/run/catalog.rs`),
`sqyre-ports` (`window.rs`), `sqyre-capture` (`lib.rs` window matching,
`win/focus.rs`, `linux/session.rs`), `sqyre-hotkeys` (`hooks.rs`),
`sqyre-overlay` (`button_visibility.rs`, `focus_gate.rs`, `gate_poll.rs`,
`macro_overlay.rs`, `android.rs`, `linux/x11/visibility.rs`).

Depends on plan 01 (uniqueness is enforced in `commit`; broken program
entries) and, for step 5a only, plan 11 step 3c (`EntityName<K>`, `VarName`).

## Why

Three questions are each answered in more than one way.

### S4 — "is this the same macro?"

| Where | Comparison |
|-------|-----------|
| `Library::macro_name_taken` (`persist/library/mod.rs:63-70`), `db.yaml` map | exact |
| `SnapshotMacros` / `MacroLookup::get` (`app/run/catalog.rs:101-107`) | exact |
| `start_macro_by_name`, Android overlay launch (`app/run/mod.rs:252, 295, 702`) | ASCII case-insensitive |
| Run Macro cycle check (`executor/src/actions/submacro.rs:25`) | ASCII case-insensitive |
| `Macro::uses_screen_capture` walk (`domain/src/macro_model.rs:137-140`) | ASCII case-insensitive |
| Overlay running mark (`overlay/src/macro_overlay.rs:758`, `overlay/src/linux/x11/visibility.rs:136`, `overlay/src/android.rs:198, 384`) | ASCII case-insensitive |

`Foo` and `foo` can both exist. A hotkey or overlay button for `foo` starts
whichever sorts first. The Android consent check can inspect one macro while
Run Macro runs the other, or fails to find either.

### S34 — "is this the same variable, program or entity?"

- Variables compare ASCII case-insensitively (`domain/src/variables.rs:177-188`,
  `domain/src/macro_model.rs:80, 96`).
- Programs and their entities compare exactly. Entity names are also file
  names: item icons are `images/icons/{Item}.png` and `{Item}~{Variant}.png`.
  On Windows and macOS, whose file systems ignore case, `Sword` and `sword`
  are two items but one file.
- So the app has three name rules, and none of them is the one this plan
  picks for macros.

### S7 — "does this window belong to this binding?"

- `window_matches_binding` / `_program` / `_process` / `_title`
  (`capture/src/lib.rs:893-1000`) handle shared executables and Proton/Wine
  preloader aliases. Linux focus, overlay visibility, overlay focus gate,
  gate polling and hotkey focus tags use them.
- Windows Focus Window (`capture/src/win/focus.rs:95-124`) uses its own
  `titles_equal` + `paths_equal`. A macro whose binding works for overlays and
  hotkey tags on Windows can still fail Focus Window with `WindowNotFound`.
- The rules are pure functions over `WindowInfo` (a ports type) but live in
  the platform crate, so they are only tested where capture builds.

### S22 — "which session is this?"

`linux_uses_evdev_grab` (`hotkeys/src/hooks.rs:48-56`) reads
`XDG_SESSION_TYPE` and `WAYLAND_DISPLAY` itself. `LinuxSessionInfo::detect`
(`capture/src/linux/session.rs:43-60`) is the one detector, and finding M of
`structural-duplication.md` made the probe use it. Hotkeys was left out.

## Decisions

- **One key for every user name** (owner's decisions, 2026-12-10, revising
  "simple case folding, macro names only"). `sqyre_domain::NameKey::of(&str)`
  is the one comparison for macros, variables, programs and every entity
  kind. It is the `caseless` crate's canonical caseless match: NFD, full
  default case folding, NFD again, with surrounding whitespace trimmed. It
  ignores locale. So `Straße` and `STRASSE` are one name, and so are a
  composed and a decomposed `é`. `caseless` (MIT; brings
  `unicode-normalization`) becomes a workspace dependency of `sqyre-domain`
  and must pass `cargo deny` and `make machete`.
- **Scopes stay as they are today**; only the comparison changes: macros
  among macros, programs among programs, each entity kind within its scope,
  declared variables within their macro. Each `Library` collection keeps a
  `NameKey → index` map, and every lookup goes through it: `MacroLookup`,
  run-by-name, cycle check, capture walk, overlay, hotkeys, variable
  lookups, entity references and entity file paths. The display name keeps
  the user's spelling.
- **Duplicates already on disk** (owner's decision, 2026-12-10): on load,
  the second name with the same key makes the smallest unit that plan 01 can
  keep a broken entry. For a macro, or for duplicate variables declared in
  it, that is the macro; for a program, or for duplicate entities in it, it
  is the program entry. The error names both entries and tells the user to
  rename one. Nothing is renamed silently.
- **Window matching moves to `sqyre-ports`** as `WindowBinding` with
  `matches(&WindowInfo) -> bool`. Every platform focuser, including Windows,
  enumerates `WindowInfo`s and picks with it. Platform code keeps only
  enumeration and activation.
- **Session kind** has one detector, `LinuxSessionInfo::detect`; hotkeys asks
  it (or is handed the result at startup, once plan 05 passes services down).

## Steps

### Names (S4, S34)

1. **Golden test of today's behavior.** Table test over every call site above
   with `Foo`/`foo` (macros, variables and items), documenting the
   disagreement.
2. **`NameKey` in domain**, on `caseless`. Type + `of()` + tests: ASCII,
   `ß` / `ss`, composed vs decomposed `é`, Turkish `İ` (no locale case),
   surrounding whitespace.
3. **Uniqueness by key in `Library::commit`** for every kind: a create or
   rename onto a name with the same key is "taken" (the Replace/Clear prompt
   from `entity-crud.md` applies). Load keeps a duplicate as a broken entry
   (above). Rule in `docs/examples/ui/entities.md`.
4. **Every macro lookup through the key.** `MacroLookup::get`,
   `start_macro_by_name`, Android launch, `submacro.rs` cycle check,
   `uses_screen_capture`, hotkey bindings, the overlay's running mark and
   button → macro. Delete each local `eq_ignore_ascii_case` on macro names.
4a. **Variables through the key.** `variables.rs`, `Macro`'s declared-variable
   lookups and the built-in names (`FOREACH_ROW_BUILTIN_*`) compare by key.
   Rule in the Example Map that owns variables.
4b. **Programs and entities through the key.** Catalog lookups, the reference
   walk and entity file paths. A file path is built from the stored name of
   the one entity the key found, so two names with one key never reach the
   file system. Test: creating `sword` beside `Sword` is refused.
5. **Selection by key.** `Workspace.selected_macro: usize` becomes a
   `NameKey`; `selected_macro_index()` resolves it. Removes the re-select
   after re-sort in `finish_rename`.
5a. **Make the comparison unwritable elsewhere** (needs plan 11 step 3c).
   `Macro.name` becomes private with `name() -> &str` and `key() -> &NameKey`
   (cached); it is set only by `Macro::new` and by the persist rename op.
   Entity and variable names are `EntityName<K>` / `VarName`, each with a
   private field and `key()`. `NameKey` has a private field and is built only
   by `NameKey::of`. `MacroLookup::get`, the `Library` indexes and the
   run-by-name API take `&NameKey`, never `&str`. A Run Macro target is
   `EntityName<Macro>`. After this step a new case-sensitive or ASCII-only
   comparison of names would have to call `name()` and compare strings by
   hand, and no API accepts the result.

### Windows (S7)

6. **Move the matching rules** from `capture/src/lib.rs` to
   `sqyre-ports/src/window.rs` as `WindowBinding` (move-only; tests move with
   them and now run headless on every target).
7. **Windows focus through `WindowBinding`.** `activate_window` enumerates
   `list_open_windows()` and activates the first match. Delete
   `titles_equal` / `paths_equal`. The `WindowFocuser` port changes shape
   so this is the only way: platforms implement `list() -> Vec<WindowInfo>`
   and `activate(WindowId)`; `focus(&WindowBinding)` is a free function in
   ports over those two, not a trait method a platform could override. Rule in
   `docs/examples/runtime/` (Focus Window matches the same windows as overlay
   visibility). Check with `make windows` and by hand on Windows.

### Session (S22)

8. **Hotkeys uses `LinuxSessionInfo`.** `linux_uses_evdev_grab` takes the
   detected kind as a parameter, and the hook starter takes it from its
   caller. Keep the evdev decision itself in hotkeys. The clippy ban on
   reading the environment directly is plan 09 step 6b; after it, reading
   `XDG_SESSION_TYPE` outside capture's session module needs an accessor
   that only exists there.

## Tests

- Name table test (step 1) flips to all-agree at step 4b.
- `NameKey` cases (step 2), including the full-folding and normalization
  cases.
- `WindowBinding` tests run in `sqyre-ports` on every target.
- Windows focus test with a fake enumerator (focus logic split from Win32
  calls so it runs headless).
- Coverage floor for `NameKey` (plan 09).

## Risks

- Step 3 can refuse a create or rename that worked before; the prompt must
  say which entry holds the name.
- Full case folding merges more than case: `ß` / `ss`, and ligatures such
  as `ﬁ` / `fi`. It ignores locale, so Turkish dotted and dotless i get no
  special case. Document both in `entities.md`.
- A library with duplicates loads part of itself as broken entries. For a
  program, the whole program is unavailable until the user renames the
  entity; the error names both entries.
- `NameKey::of` allocates. Build each key once (cached on the value or held
  in the index), not per comparison in per-frame paths (overlay sync, run
  lookups).

## Compile-time checks this plan lands

- Private names (`Macro::name`, `EntityName<K>`, `VarName`), private
  `NameKey`, key-only lookup APIs (step 5a). This replaces plan 09's
  `eq_ignore_ascii_case` grep.
- `WindowFocuser` without a matching method (step 7).
- `linux_uses_evdev_grab(kind)` takes the session kind (step 8).
- The name table test (step 1) stays as the behavior check.

## Done when

- One comparison decides identity for every user name, and no two names in
  one scope share a key (I6).
- One function decides window membership on every OS (I7).
- No crate other than capture reads the session environment variables.
