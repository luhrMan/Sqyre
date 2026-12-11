# Plan 05: services passed down, not installed into globals

Status: planned. Findings: S12, S20, S21. Invariants: I3 (save failures),
I9. Scope: `sqyre-ports` (`capture_status.rs`, `detection_span.rs`),
`sqyre-capture` (`ports_bridge.rs`, `overlay_omit.rs`), `sqyre-ui`
(`host/`, the nine `thread::spawn` sites, `widgets/status_banner.rs`),
`sqyre-input` (`linux.rs`), `sqyre-android` (`lib.rs` handlers),
`sqyre-app` (`app/host.rs`, `native/host.rs`, `app/mod.rs`, `app/run/mod.rs`).

## Why

### S12 — six ways to wire a service

| Registry | Where | Shape |
|----------|-------|-------|
| `CaptureStatusHooks` | `ports/src/capture_status.rs:21-71` | 19 `Option<Arc<dyn Fn…>>` in a global `Mutex`, replaced wholesale |
| Overlay hide span | `ports/src/detection_span.rs:13-21` | two global hooks + a depth counter |
| UI host | `ui/src/host/mod.rs:151-165` | `OnceLock<Arc<dyn Host>>`, first install wins |
| Overlay omit | `capture/src/overlay_omit.rs` (`set_overlay_omit_hook`) | global hook + worker |
| Android handlers | `android/src/lib.rs:84-99` | global stop / continue / overlay-run handlers |
| Android overlay kit | `app/src/app/run/mod.rs:628-636` | three global `Mutex<Option<…>>` |
| Linux input | `input/src/linux.rs:17` | global `Mutex<Option<LinuxInput>>` |

Effects:

- A service that is never installed fails quietly into a default
  ("unavailable", "not opening", `None`). Nothing at startup says wiring is
  missing.
- Tests share process-wide state; several modules carry their own test lock
  (`DIAG_TEST_LOCK`, `popup_escape::TEST_LOCK`, `fps_diag` lock, search-cache
  test lock).
- `ui::host::install` ignores a second install, so a test or a reload cannot
  swap it.
- The typed `Host` trait and the closure bag do the same job two ways.

### S20 — background work

The UI spawns threads with its own channels in nine places
(`data_editor/variants.rs` ×2, `match_check`, `running_programs`,
`icons/cache.rs`, `pickers/window.rs`, `preview_tooltip/capture.rs` ×2,
`run/prompt.rs`); the app has `BackgroundTasks` (`app/mod.rs:40-50`). Each
handles results, errors and wake-ups its own way.

### S21 — three status surfaces

`Workspace.save_error` (macro list banner), per-panel `StatusBanner`, and the
toolbar `StatusLine`. `report_persist_failure` copies a failure into two of
them by hand (`app/edit/mod.rs`).

## Decisions

- **`Services`** (in `sqyre-ui::host`, since the UI is the lowest crate that
  needs all of them): a struct of trait objects built once in `sqyre-app` and
  passed by reference to the UI frame and the overlay. The app derives the
  executor's `RunServices` (plan 02) from the same values, so the executor
  never depends on the UI; the probe receives the ports traits it needs
  directly.
  - `capture: Arc<dyn CaptureSession>`: a trait in ports replacing the 19
    closures (`is_opening`, `ready`, `granted`, `cursor`, `monitors`,
    `release_cache`, `set_pipewire_suspend`, `overlay_in_detection`, …).
  - `overlay_detection: Arc<dyn OverlayDetection>`: replaces the hide span
    hooks and the omit hook (one concept: "hide our overlay from detection
    while a run captures").
  - the rest of today's `Host` methods, unchanged in meaning.
- `Host` stops being a global: panels receive `&Services` (or the narrow
  trait they need) through their existing context structs (`DataEditorCtx`,
  `PaintCtx`, …). `NoHost` becomes `Services::unavailable()` for tests.
- Android handlers and `LinuxInput` keep a global **only** where an FFI or
  OS callback has no other way in (JNI entry points, hook procs); the global
  holds a `Services` clone set once at startup, not a per-service hook.
- **Jobs:** `ui::jobs::Jobs` with `spawn(name, f) -> JobId` and a per-frame
  `drain()` that wakes the UI through the existing `DrainWaker`. All nine
  spawn sites and `BackgroundTasks` use it.
- **Status: one app-wide banner** (owner, 2026-12-10). One `ui::status::Status`
  sink feeds one banner in the right panel's bottom toolbar, on every page;
  while the right panel is collapsed it floats at the window's bottom-right
  instead, so a message is never hidden. Everything app-wide reports there:
  save failures, run results, builder reports (YAML check, AI import), page
  status (Settings, Data Editor), load errors. It replaces the top toolbar
  `StatusLine`, `Workspace.save_error` and every per-panel `StatusBanner`.
  A problem with one field stays on that field (its error icon and tip,
  plan 11), not in the banner. `save_error` folds into the `LibraryHandle`
  from plan 01, which reports to `Status`.

## Steps

1. **Inventory test.** A test in `sqyre-app/tests` that builds the app with
   `Services` and asserts every capability the build features promise is
   present (fails if a service would fall back to "unavailable"). Starts
   against today's globals.
2. **`CaptureSession` trait** in ports; capture implements it;
   `CaptureStatusHooks` callers move to the trait (one commit per caller
   group: UI, probe, overlay, app). Delete `capture_status.rs`'s globals.
3. **`OverlayDetection` trait** replacing `detection_span` hooks and
   `set_overlay_omit_hook`. `OverlayMacroHide` becomes a guard returned by
   the trait.
4. **`Services` struct**; `Host` methods move onto it; the UI receives it
   through its context structs. Delete `HOST` and `install`. This is the big
   step: split it by panel (data editor, settings, previews, pickers,
   permissions), one commit each, with `host::get()` kept only until the last
   panel moves, then deleted.
5. **Android and input FFI globals** hold the `Services` clone; delete
   `OVERLAY_KIT`, `OVERLAY_STARTED`, `OVERLAY_PROJECTION` in favor of state
   on `RunSession` reachable through it.
6. **`Jobs`**: add, then move each spawn site (one commit each).
7. **Status**: Example Map first (`app-shell.md`: the banner in the right
   panel's bottom toolbar, floating bottom-right while the panel is
   collapsed; replaces "a page's status line paints in toolbar row 1" and
   its test). Then `ui::status::Status` and the banner, then move each
   surface (one commit each): `save_error` into `LibraryHandle` (delete
   `report_persist_failure`'s copy), the toolbar `StatusLine`, the Data
   Editor's, Settings', the builders' and the Variables view's
   `StatusBanner`s. Delete `StatusLine` and the per-panel banners with
   their last user.
8. **Remove test locks** that only existed to serialize global wiring.

## Tests

- Step 1's wiring test.
- UI panel tests build `Services::unavailable()` or a fake per test, with no
  global, so they can run in parallel.

## Risks

- Step 4 touches most UI panels. Keep each commit to one panel, with
  `host::get()` as the bridge until the end.
- Hook procs (Win32, X11 RECORD) and JNI need `'static` access. Keep exactly
  one global per FFI boundary and document why.

## Done when

- No crate installs a service into a global that another crate reads (I9),
  except the named FFI entry points.
- All background UI work goes through `Jobs`.
- Every app-wide message, a save failure included, appears in one banner:
  the right panel's bottom toolbar, or bottom-right while it is
  collapsed.
