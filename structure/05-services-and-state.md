# Plan 05: services passed down, not installed into globals

Status: planned. Findings: S12, S20, S21. Invariants: I3 (save failures),
I9, I17. Scope: `sqyre-ports` (`capture_status.rs`, `detection_span.rs`),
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
  passed by reference to the UI frame. Its fields are ports traits (or UI
  traits for UI-only services); a field is `Option` only for a capability
  the platform may lack, with the reason in its rustdoc. The app derives
  the executor's `RunServices` (plan 02) and the overlay's inputs (below)
  from the same values, so neither the executor nor the overlay depends on
  the UI; the probe receives the ports traits it needs directly.
- **The overlay never receives `Services`** (owner, 2026-12-10). Plan 06
  removes `overlay → ui`, so the overlay may not name any `sqyre-ui` type.
  It uses none of today's `Host` methods (its `sqyre_ui` imports are theme,
  brand, icons, `log::warn`, `wake` and `monitor_for_point`, all moved by
  plan 06). It gets:
  - `Arc<dyn CaptureSession>` and `Arc<dyn OverlayDetection>` (ports
    traits) as constructor arguments of `MacroOverlay` and the Android
    host, replacing `wire_ports_capture_status()` and
    `set_overlay_omit_hook`. The overlay is the side that hides itself, so
    it **implements** `OverlayDetection`; the app hands that implementation
    to capture and the executor, which call it while they capture.
  - Macro problems as **data**: `OverlayButtonSpec` gains
    `problem: Option<ButtonProblem { severity, tip }>`, filled by the app's
    overlay sync from `Problems` the same way it fills `busy` today. The
    overlay paints the badge and native tip from it and never reads the
    store.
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
- **`Services` never goes below `sqyre-ui`.** `sqyre-android` depends only
  on domain and `sqyre-input` only on android, domain and ports, so neither
  can name it. A global stays only where an FFI or OS callback has no other
  way in; it holds a type of its own crate and is set once at startup:
  - **Android:** the JNI entry points keep one slot, `ShellEvents` (a trait
    in `sqyre-android`: stop, continue, overlay run), replacing
    `STOP_HANDLER`, `CONTINUE_HANDLER` and the overlay-run slot. The app's
    implementation holds the run session's shared state, so the app's
    `OVERLAY_KIT`, `OVERLAY_STARTED` and `OVERLAY_PROJECTION` go.
  - **Linux input:** `PROCESS_INPUT` is not an FFI need. Its only readers
    are the two failsafe exits in the app (`app/load.rs` hotkey callback,
    `hotkeys/focused_keys`). `OsAutomation` hands out a `HeldInputs`
    handle (`Clone + Send`) that those closures capture; the static and
    the free `sqyre_input::release_held_inputs()` are deleted.
  - Hook procs (Win32, X11 RECORD) keep their one global each.
- **Jobs:** `ui::jobs::Jobs` with `spawn(name, f) -> JobId` and a per-frame
  `drain()` that wakes the UI through the existing `DrainWaker`. All nine
  spawn sites and `BackgroundTasks` use it.
- **Problems, not banners** (owner, 2026-12-10). Every error or warning
  is a `ui::problems::Problem { severity, scope, message, since }` in one
  session-only `Problems` store (nothing is saved; a restart starts clean):
  - **Scope is a path** in plan 11's tree (decision 20): a field's path,
    a macro's path, or the root for app-wide problems. The renderer shows
    a problem's icon beside the node at its path and beside every node
    that refers to it (a Run Macro action, a hotkey chip, an overlay
    button), so where a problem shows is decided once, by the path.
  - **Severity.** `Warning` is dismissable (Dismiss in its tip); `Error` is
    not, and stays while its cause holds: a field error until the value is
    fixed, a failed run until that macro's next run succeeds, a save
    failure until a save succeeds.
  - **Shown as an icon with a tooltip, always.** A widget with a problem
    shows one problem icon (error beats warning) whose tooltip lists its
    problems. No problem is shown as text in a banner or status line. The
    icon is today's `vars::pills::validation` icon and `ValidationLevel`,
    moved to `widgets::problem_icon` and used everywhere.
  - **Where it shows.** Widget-local validation (a field, a form, a
    builder's YAML check, a list entry) stays on its widget. A macro's
    problems (a failed run, a load error, an invalid macro) show on every
    reference to that macro: its macro list row, the play button, its
    hotkey chip, its overlay buttons (painted by the overlay; native tip),
    and Run Macro actions that call it (matched by `NameKey`, plan 03).
    App-wide problems (save failures, capture or permission loss, update
    failures) show on one status icon in the right panel's bottom toolbar,
    floating at the window's bottom-right while the right panel is
    collapsed.
  - **First occurrence pops the tip.** When a problem is new, its tooltip
    opens once from the icon of the widget it came from (the field, the
    play button or overlay button that started the run, the hotkey chip
    for a hotkey run). If that widget is not on screen, it opens from the
    app-wide status icon instead.
  - It replaces the toolbar `StatusLine`, `Workspace.save_error` and every
    per-panel `StatusBanner`. `save_error` folds into the `LibraryHandle`
    from plan 01 (in persist), which keeps the last save failure; the UI
    turns it into an app-wide `Problem`. The run session (plan 02) reports
    each run's outcome to `Problems` by `NameKey`; the overlay receives
    the macro problems it paints as `OverlayButtonSpec` data.

## Steps

1. **Inventory test.** A test in `sqyre-app/tests` that builds the app and
   asserts every capability the platform promises is present (fails if a
   service would fall back to "unavailable"). Starts against today's
   globals. Once step 4 lands, `Services` fields that are not `Option`
   make most of it a compile check; the test keeps only the `Option`
   fields (platform capabilities) and shrinks to them in step 4's last
   commit.
2. **`CaptureSession` trait** in ports; capture implements it;
   `CaptureStatusHooks` callers move to the trait (one commit per caller
   group: UI, probe, overlay, app). Delete `capture_status.rs`'s globals.
3. **`OverlayDetection` trait** in ports replacing `detection_span` hooks
   and `set_overlay_omit_hook`; the overlay implements it and receives
   `CaptureSession` by constructor (no `Services`). `OverlayMacroHide`
   becomes a guard returned by the trait.
4. **`Services` struct**; `Host` methods move onto it; the UI receives it
   through its context structs. Delete `HOST` and `install`. This is the big
   step: split it by panel (data editor, settings, previews, pickers,
   permissions), one commit each, with `host::get()` kept only until the last
   panel moves, then deleted.
5. **FFI globals.** Android: one `ShellEvents` slot; delete `OVERLAY_KIT`,
   `OVERLAY_STARTED`, `OVERLAY_PROJECTION` in favor of state on
   `RunSession` that the app's `ShellEvents` holds. Input: the failsafe
   closures capture `HeldInputs`; delete `PROCESS_INPUT` and
   `release_held_inputs()`. One commit each; Android checked with
   `make android-check`.
6. **`Jobs`**: add, then move each spawn site (one commit each). With the
   last site moved, `crates/sqyre-ui/clippy.toml` bans
   `std::thread::spawn` and `std::thread::Builder::new`, with the inner
   `#[expect]` only in `ui::jobs` (the one wrapper). Shares the per-crate
   `clippy.toml` plan 01 step 12 adds.
7. **Problems.** Example Map first: a new general map `problems.md`
   (severity and dismissal, icon with tooltip, where each scope shows, the
   first-occurrence popup, session only) and `app-shell.md` (the app-wide
   status icon in the right panel's bottom toolbar, floating bottom-right
   while collapsed; replaces "a page's status line paints in toolbar row 1"
   and its test). `problems.md` also states once the rule four maps state
   for one case each: bad input is kept as written, never fails a load,
   is never silently fixed, and shows as a problem where it is until the
   user fixes it. The cases (a macro that does not load in `app-shell.md`
   and `entities.md`, an out-of-range number and an empty reference in
   `action-tree.md`, an unknown panic key in `settings-preferences.md`)
   keep only what is specific to them and link it. Every "the banner says"
   and "on its status line" in `entities.md`, `data-editor-forms.md`,
   `settings-preferences.md` and `app-shell.md`, and the unknown-reference
   warning in `var-ref-fields.md`, becomes a problem shown where
   `problems.md` puts its scope. If plan 11 step 1 has already moved the
   field rules into `field-widgets.md`, edit them there. Then, one commit each:
   1. `ui::problems` (`Problem`, `Problems`, `problem_icon` from
      `vars::pills::validation`), with tests for severity order, Dismiss on
      warnings only, clearing when the cause clears, and the one-time popup.
   2. The app-wide status icon; `save_error` into `LibraryHandle` reporting
      to it (delete `report_persist_failure`'s copy); delete `StatusLine`.
   3. Run outcomes by `NameKey` (with plan 02's run session) and the icon
      on each macro reference: list row, play button, hotkey chip, Run
      Macro actions; then the overlay's buttons (`OverlayButtonSpec.problem`,
      badge and native tip).
   4. Widget-local surfaces move to their widget's icon: the Data Editor,
      Settings, the builders and the Variables view; delete each
      `StatusBanner` with its last user.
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

## Compile-time checks this plan lands

- `host::install` and `host::get` are deleted (step 4): a panel cannot
  reach a global host; it must be handed `Services`.
- `Services` fields are not `Option` except platform capabilities (step 4).
- The overlay's constructors take `CaptureSession` / `OverlayDetection`
  (step 3): an overlay without them does not compile.
- `StatusBanner`, `StatusLine` and `save_error` are deleted (step 7): there
  is no second report API to call.
- `sqyre-ui` cannot spawn a thread outside `ui::jobs` (step 6, clippy).
- What stays a test: no `static` outside the named FFI entry points holds a
  `dyn Fn` / `dyn Trait` (plan 09 check 3). Types cannot forbid a new
  global.

## Done when

- No crate installs a service into a global that another crate reads (I9),
  except the named FFI entry points.
- The overlay names no `sqyre-ui` type (it gets ports traits and data).
- All background UI work goes through `Jobs`.
- Every problem is a `Problem` shown as an icon with a tooltip where it
  belongs (its widget, every reference to its macro, or the app-wide status
  icon); warnings dismiss, errors stay while their cause holds; a new
  problem pops its tip once (I17).
