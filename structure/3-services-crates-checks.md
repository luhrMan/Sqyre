# Plan 3: services, crates and checks

**End state** (I3, I7, I9, I10, I12, I13): services are passed down, not
installed in globals; the crate graph in [`architecture.md`](architecture.md)
is held by `cargo deny`; error causes are kept; dead features are gone;
the checks no other plan owns are in place.

**Fixes:** S7, S12–S15, S19, S20, S22–S28.

## Services

- **`Services`** (in `sqyre-ui`): ports traits built once by the app,
  handed to the UI through `ViewCx` (plan 4), the executor
  (`RunServices`) and the overlay. `Option` only for a capability the
  platform may lack; `Services::unavailable()` for tests. Hand-drawn
  panels keep `host::get` until their page moves; `host` goes with plan 4
  step 11.
- **Ports traits:** `CaptureSession` replaces the 19 `CaptureStatusHooks`
  closures; `OverlayDetection` replaces the detection-span and omit hooks.
  The overlay takes both by constructor and never names a `sqyre-ui` type.
- **Globals** hold only OS handles, caches and one slot per FFI boundary:
  Android's `ShellEvents` (replaces the shell handlers and `OVERLAY_KIT`),
  one per hook proc; `HeldInputs` replaces `PROCESS_INPUT`.
- **`Jobs`** (`spawn`, `drain`, wakes the UI) is the only way the UI starts
  background work; panel spawn sites and `BackgroundTasks` move with their
  page.
- **One answer per platform question.** `WindowBinding::matches` in ports;
  `WindowFocuser` only lists and activates; `focus(&WindowBinding)` over
  it. `LinuxSessionInfo::detect` is the only session-env reader.

## Crates

`sqyre-bridges` (pure hook↔UI bridges, `StopFlag`, chords, latches);
`sqyre-hotkeys` keeps OS hooks. Capture exposes `pub mod desktop`, `linux`
private. `sqyre-theme` is the look as data (no egui); the overlay paints
from it and is off `sqyre-ui`. Ports' Linux types under
`sqyre_ports::linux`. No `pub` demo data, alias wrappers, cross-crate
re-exports or WASM leftovers.

## Checks

- **Error causes (I12).** No `String` payload variants except a documented
  `Message`; causes are `#[from]` / `#[source]`. Run Macro: `NoRoot`,
  `Cycle { stack }`, `DepthExceeded { max }`, `InvalidMacro { name,
  source }`.
- **Features.** `overlay-buttons`, `native-runtime` and the overlay's
  `runtime` go; `hooks` becomes `cfg(not(target_os = "android"))`. Left:
  `portal-capture`, `dhat-heap`, `test-support`, `sandbox`.
- **JNI contract** is one table in `sqyre-android`; `build.rs` writes the
  Kotlin `external fun`s (or a test compares them).
- **Env reads** through one accessor module per crate; clippy bans
  `std::env::var*` elsewhere.
- **`architecture.rs`:** no `static` `dyn` outside named FFI slots; no
  egui type in `sqyre-ui`'s public items.
- **diff-quality** flags new `map_err(… to_string())`, `wasm32` cfgs and
  per-crate `clippy.toml` files missing a root ban. Coverage floors on
  `NameKey`, `WindowBinding`, `RunnableMacro`, `search`, `LibraryHandle`,
  the history and the walk's placement.

## Steps

**Services** (after plan 0)

1. `CaptureSession`; callers move by group; hook globals deleted.
2. `OverlayDetection`, taken by the overlay's constructor.
3. `Services`, handed to the executor and overlay.
4. `ShellEvents` (Android), `HeldInputs` (input).
5. `Jobs`; non-panel spawn sites move.
6. Delete the test locks that only serialized deleted globals.

**Crates**

7. WASM cfgs, aliases, re-exports (one commit per crate); demo data behind
   `test-support`.
8. Ports `linux` namespace (move-only).
9. Executor off hotkeys.
10. `sqyre-bridges` (move-only).
11. Capture `desktop` façade; `linux` private.
12. `sqyre-theme` (move-only); overlay off `sqyre-ui`
    (`make overlay-sandbox`).
13. `cargo deny` rules for every crate above the leaf layer;
    `crates/AGENTS.md` and `crate-boundaries` updated.

**Platform** (any time)

14. `WindowBinding` to ports, `WindowFocuser` reshaped, Windows focus
    through it (`make windows`).
15. Hotkeys takes the session kind from its caller.

**Checks** (any time unless named)

16. Delete `overlay-buttons`; `native-runtime` unconditional; `hooks` as a
    target cfg.
17. JNI contract table.
18. `env` accessors, then the ban.
19. Error causes, one commit per crate, each after the work that churns it
    most: capture (step 11), persist (plan 1), executor (plan 2), hotkeys
    (step 10), app, update and vision (step 6), ui (plan 4's pages), the
    rest. One test per crate walks `source()`.
20. diff-quality rules; coverage floors as each type lands.
21. `architecture.rs` (after plan 4 step 11).
22. Windows CI job (MinGW for `ring`) and the live checks.
