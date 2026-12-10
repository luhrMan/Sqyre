# Plan 03: one rule per identity question

Status: planned. Findings: S4, S7, S22. Invariants: I6, I7.
Scope: `sqyre-domain` (`macro_model.rs`, `rename.rs`), `sqyre-persist`
(`library/`), `sqyre-executor` (`actions/submacro.rs`), `sqyre-app`
(`app/run/`, `app/run/catalog.rs`), `sqyre-ports` (`window.rs`),
`sqyre-capture` (`lib.rs` window matching, `win/focus.rs`, `linux/session.rs`),
`sqyre-hotkeys` (`hooks.rs`), `sqyre-overlay` (`button_visibility.rs`,
`focus_gate.rs`, `gate_poll.rs`).

Depends on plan 01 (uniqueness is enforced in `commit`).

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

`Foo` and `foo` can both exist. A hotkey or overlay button for `foo` starts
whichever sorts first. The Android consent check can inspect one macro while
Run Macro runs the other, or fails to find either.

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

- **Macro names are unique ignoring case** (Unicode simple case fold, not
  only ASCII; see Questions). `sqyre_domain::MacroKey::of(&str)` is the one
  comparison; `Library` keeps a `MacroKey → index` map; every lookup
  (`MacroLookup`, run-by-name, cycle check, capture walk, overlay, hotkeys)
  goes through it. The display name keeps the user's casing.
- Existing libraries with two names that differ only by case: on load, the
  second becomes a broken entry (plan 01's `BrokenEntry`) with an error that
  tells the user to rename it, rather than being renamed silently.
- **Window matching moves to `sqyre-ports`** as `WindowBinding` with
  `matches(&WindowInfo) -> bool`. Every platform focuser, including Windows,
  enumerates `WindowInfo`s and picks with it. Platform code keeps only
  enumeration and activation.
- **Session kind** has one detector, `LinuxSessionInfo::detect`; hotkeys asks
  it (or is handed the result at startup, once plan 05 passes services down).

## Steps

### Macro names (S4)

1. **Golden test of today's behavior.** Table test over the five call sites
   with `Foo`/`foo`, documenting the disagreement.
2. **`MacroKey` in domain.** Type + `of()` + tests (ASCII, accented letters,
   whitespace trimming).
3. **Uniqueness by key in `Library::commit`.** Create/rename onto a name that
   differs only by case is "taken" (the Replace/Clear prompt from
   `entity-crud.md` applies). Load keeps a case-duplicate as a broken entry.
   Rule in `docs/examples/ui/entities.md`.
4. **Every lookup through the key.** `MacroLookup::get`, `start_macro_by_name`,
   Android launch, `submacro.rs` cycle check, `uses_screen_capture`,
   hotkey bindings, overlay button → macro. Delete each local
   `eq_ignore_ascii_case`.
5. **Selection by key.** `Workspace.selected_macro: usize` becomes a
   `MacroKey`; `selected_macro_index()` resolves it. Removes the re-select
   after re-sort in `finish_rename`.

### Windows (S7)

6. **Move the matching rules** from `capture/src/lib.rs` to
   `sqyre-ports/src/window.rs` as `WindowBinding` (move-only; tests move with
   them and now run headless on every target).
7. **Windows focus through `WindowBinding`.** `activate_window` enumerates
   `list_open_windows()` and activates the first match. Delete
   `titles_equal` / `paths_equal`. Rule in
   `docs/examples/runtime/` (Focus Window matches the same windows as overlay
   visibility). Check with `make windows` and by hand on Windows.

### Session (S22)

8. **Hotkeys uses `LinuxSessionInfo`.** `linux_uses_evdev_grab` takes the
   detected kind. Keep the evdev decision itself in hotkeys.

## Tests

- Name table test (step 1) flips to all-agree at step 4.
- `WindowBinding` tests run in `sqyre-ports` on every target.
- Windows focus test with a fake enumerator (focus logic split from Win32
  calls so it runs headless).

## Risks

- Step 3 can refuse a rename that worked before; the prompt must say which
  macro holds the name.
- Unicode case folding has edge cases (Turkish dotted i). Simple case fold is
  deterministic and locale-free; document it.

## Done when

- One comparison decides macro identity everywhere (I6).
- One function decides window membership on every OS (I7).
- No crate other than capture reads the session environment variables.

## Questions

1. Case-insensitive uniqueness with Unicode simple case folding, or ASCII
   only? Recommended: Unicode simple fold.
2. On load, should a case-duplicate become a broken entry (user renames it),
   or be auto-renamed with `unique_name`? Recommended: broken entry, so
   nothing changes behind the user's back.
