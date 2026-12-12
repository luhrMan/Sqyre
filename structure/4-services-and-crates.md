# Plan 4: services passed down, crate edges that match the layers

**End state** (I3, I7, I9, I10, I17): the graph in
[`architecture.md`](architecture.md), held by `cargo deny` `wrappers` rules,
with services handed down it instead of installed in globals.

## Fixes

- **S7** (Med) Windows Focus Window matches windows differently from every other caller.
- **S12** (Med) Services reach the UI and executor through six global registries.
- **S13** (Med) `sqyre-hotkeys` mixes OS hooks with pure bridges.
- **S14** (Med) `sqyre-capture` exposes `pub mod linux`.
- **S15** (Med) `sqyre-overlay` depends on all of `sqyre-ui`.
- **S20** (Low) Nine bare `thread::spawn` sites plus `BackgroundTasks`.
- **S21** (Low) Three status surfaces (their replacement icons are plan 5's).
- **S22** (Low) Hotkeys reads the session environment itself.
- **S23** (Low) Linux-only types at the top of `sqyre-ports`.
- **S24** (Low) `demo_data` public and on the production icon path.
- **S25** (Low) Alias wrappers and cross-crate re-exports.
- **S26** (Low) WASM leftovers.

## Services

- **`Services`** (in `sqyre-ui`): ports traits built once by `sqyre-app`
  and handed to the UI through `ViewCx` (plan 5). A field is `Option`
  only for a capability the platform may lack. `host::install` / `get`
  and `NoHost` are gone (`Services::unavailable()` for tests). The app
  derives the executor's `RunServices` (plan 3) and the overlay's inputs
  from the same values.
- **Capture status and overlay hiding** are ports traits:
  `CaptureSession` replaces the 19 `CaptureStatusHooks` closures;
  `OverlayDetection` (implemented by the overlay, called by capture and the
  executor while they capture) replaces the detection-span and omit hooks.
  The overlay gets both by constructor and never names a `sqyre-ui` type;
  macro problems reach it as data on `OverlayButtonSpec`.
- **Globals** hold only OS handles, caches and one slot per FFI boundary:
  Android's `ShellEvents` (replacing the stop / continue / overlay-run
  handlers and `OVERLAY_KIT`), one per hook proc. `PROCESS_INPUT` goes:
  the failsafe exits capture a `HeldInputs` handle.
- **`Jobs`** (`spawn`, per-frame `drain`, wakes the UI) is the only way the
  UI starts background work; `BackgroundTasks` and the nine spawn sites go,
  and clippy bans `thread::spawn` in `sqyre-ui` outside it.
- **Problems.** One session-only `Problems` store of
  `Problem { severity, scope: Path, message, since }` is the only report
  API: save failures come from `LibraryHandle` (plan 2), run outcomes from
  the run (plan 3). Plan 5 shows them; `StatusLine`, `StatusBanner` and
  `save_error` go with that step.
- **One answer per platform question.** `WindowBinding::matches(&WindowInfo)`
  lives in `sqyre-ports` and runs headless. `WindowFocuser` only lists and
  activates; `focus(&WindowBinding)` is a free function over them, so
  Windows Focus Window matches what overlays and hotkey tags match.
  `LinuxSessionInfo::detect` is the only reader of `XDG_SESSION_TYPE` /
  `WAYLAND_DISPLAY`; hotkeys takes the detected kind as a parameter.

## Crates

- **`sqyre-bridges`** (pure, no OS deps) holds the hook↔UI bridges,
  `StopFlag`, chords and latches. `sqyre-hotkeys` keeps only OS hooks. The
  UI and executor depend on bridges only; `format_hotkey` is gone (callers
  use `sqyre_domain::join_keys`).
- **Capture's surface is explicit:** `pub mod desktop` re-exports the
  primitives overlay, hotkeys, app and probe use; `linux` is private.
- **`sqyre-theme`** is the look as plain data, no egui: palette, scales,
  text roles, fonts, brand, icons (its types are plan 5's). `sqyre-ui`
  turns it into egui style; the overlay's rasterizer paints from it
  directly and gets its wake-up from the app as a callback. `overlay → ui`
  is gone.
- **Ports** groups Linux types under `sqyre_ports::linux`.
- No `pub` demo data (behind `test-support`, off the production icon path),
  no alias wrappers or cross-crate re-exports, no WASM leftovers.

## Steps

### Services (after plan 0)

1. `CaptureSession` in ports; callers move (one commit per caller group);
   delete the hook globals.
2. `OverlayDetection`; the overlay implements it and takes both traits by
   constructor.
3. `Services` replaces `Host`, one panel per commit; delete `HOST` and
   `install` with the last.
4. FFI globals: `ShellEvents` (Android), `HeldInputs` (input).
5. `Jobs`; move each spawn site; then the clippy ban.
6. The `Problems` store; save failures and run outcomes report into it.
7. Delete the test locks that only serialized global wiring.

### Crates (after the services)

8. Leftovers: WASM cfgs; aliases and re-exports (one commit per crate);
   demo data behind `test-support`.
9. Ports `linux` namespace (move-only).
10. Executor off hotkeys.
11. `sqyre-bridges` (move-only), UI and executor switched.
12. Capture `desktop` façade; `linux` private.
13. `sqyre-theme` (move-only); overlay off `sqyre-ui` (check
    `make overlay-sandbox`).
14. `cargo deny` rules for `sqyre-ui`, `sqyre-hotkeys`, `sqyre-bridges`,
    `sqyre-theme`; `crates/AGENTS.md` diagram and the `crate-boundaries`
    skill updated (a new internal edge changes its crate's `wrappers` in
    the same commit).

### Platform answers (any time)

15. `WindowBinding` moved to ports (move-only), then `WindowFocuser`
    reshaped and Windows focus through it; delete `titles_equal` /
    `paths_equal`. Check with `make windows`.
16. Hotkeys takes the session kind from its caller.
