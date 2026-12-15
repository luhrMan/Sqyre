# Plan: `next-overlay`

This plan builds the `next-overlay` milestone
([`../README.md`](../README.md), section `next-overlay`). It is written
for an implementer working without the conversation that made it.
Decisions marked *(owner, date)* are settled in the README or the
plans it cites.

**Status: questions answered (owner, 2026-12-14; evidence in
[Decisions](#decisions-from-the-owner-questions-2026-12-14)).
Implementation may start at commit 1. Three answers go against this
plan's original leans — the desktop hosts are consolidated first
(commits 2a–2c, before any reshaping), the gate is simplified
(commit 5), and the sandbox stays the old crate's until the
switch-over (no sandbox commit, `make overlay-sandbox` unchanged)
— and the commits below are written to the answers, not the
leans.** `next-app` is complete (commits 1a–8b, tip `6b6d78a0`), so
the app this crate wires into exists; the README's `next-overlay`
**After** line is amended by the plan change that accompanies this
file to say so. Nothing here is implemented.

Scope: completion of `sqyre-next-overlay` only — a copy of today's
overlay platform modules, reshaped, plus the marks, grab and
click-effect hosts the earlier plans assigned to this milestone
(`next-run` "Not in this milestone": "The marks surface, grabs and
click-effect hosts: `next-overlay` and `next-ui`"; `next-ui` likewise).
Four seams in neighbouring new-tree crates were already assigned by
earlier plans and land here, each in its own commit below: the
overlay's `CaptureSession`/`OverlayDetection` arrive by constructor
and replace the no-op detection counters `next-app` builds today;
the Quick Access Hub seeds through the library door (the blocker
recorded in `sqyre-next-app/src/seed.rs`); Android overlay taps keep
launching through `ShellEvents` (`next-app` commit 8a), with the
Android host split decided in Decision 3 below; and any
`sqyre-next-adapters` surface the copied hosts need to reach a kept
crate (I24). Anything else that turns out to need a neighbouring
crate is a scope exception: stop and ask, naming it (root
[`AGENTS.md`](../../AGENTS.md), "No silent exceptions").

What is already true and is built on, never redone:

- **Ports** (`sqyre-next-ports`, `next-run` commits 1–5):
  `CaptureSession` (the 19 old capture-status closures as one trait)
  and `OverlayDetection` with `SpanCounter` (the one span-nesting
  rule, `detection.rs`) exist, with `test-support` fakes for every
  trait. `TemplateSearch`/`PixelSearch` exist and
  `sqyre-next-adapters::VisionSearch` implements them over the one
  `sqyre_vision::search` (I8) — the gate reaches search the same way.
  `RunCatalog` gives programs, variant files and mask files.
  `SharedClickFx` and `SharedHighlighter` are the press/highlight
  sinks a run writes; a marks host is their listener-to-be.
- **Adapters** (`sqyre-next-adapters`) already maps, and only it names
  a kept crate (I24): `OsCapture` (capturer, `CaptureSession`,
  monitors over `sqyre-capture`), `OsInput`/`OsHeldInputs`,
  `OsWindows`, `VisionSearch`, `VisionOcr`, `OsHooks` over
  `sqyre-hotkeys` (Linux/Windows), `probe`, and the Android shell
  slots (`install_shell_handlers`, `DocumentPicks` over
  `sqyre-android`). It does **not** yet map anything the overlay
  hosts need beyond those: no marks surface, no selection
  grab/frozen cover, no overlay-omit hook, no active-window
  classifiers, no Android overlay-window calls. Each gap is named
  in the commit that needs it.
- **App** (`sqyre-next-app`, complete): `ShellEvents` in
  `src/android/` owns the stop, continue, overlay-run and
  document-pick slots as app-owned values handed once to
  `install_shell_handlers`; the Android kit snapshot rebuilds only
  on commits/settings changes (generation-counter test); an overlay
  tap launches through the kit as `Launch::Overlay` and the next
  frame adopts it as the running run. No slot exists for overlay
  click/move/context handlers, and none may be created as a
  placeholder (owner, 2026-12-14, `next-app` decision 8) — Decision 3
  adds the real ones in commit 8. The running mark
  already reads the run session (`running_macro` +
  `ShellEvents::active()`, independent of list selection; S8 fix,
  commit 7b). Both service builders in `services.rs` hand detection
  a fresh no-op `SpanCounter::new(|| {}, || {})` per build — the
  stand-in this milestone replaces with the overlay's one counter.
  The Logs window already pins a find whose "desktop outline is the
  overlay's to paint" (`view.rs`, Logs window) — commit 6 below is
  that paint. The Data Editor's Overlay Buttons tab edits buttons
  over drafts; picking another macro renames the button (delete +
  create in one commit). There is no relocate editor mode yet.
- **Persist/domain**: `OverlayButton` entities live in
  `sqyre-next-domain` (`overlay_button.rs`: icon, `point: CoordRef`,
  x/y/size/radius/border/colours, `show_when_found` gate with
  targets, search area, tolerance, blur, scale, method, interval),
  stored per program under the macro's name, New+Delete only.
  `OverlaySettings` lives in `sqyre-next-persist::settings`
  (press-stops-run, buttons-in-detection, buttons-over-Sqyre, and
  the seeded size/radius/border/accent/icon/gate-interval defaults).
  The hub's name is reserved (`QUICK_ACCESS_HUB_NAME`): no macro may
  hold it, the hub button is `fixed`, and seeding it currently
  fails because `Op::create::<OverlayButton>` requires naming an
  existing macro (`seed.rs` records this).
- **Theme** (`sqyre-next-theme`, I16): egui-free palette, scales
  (`Space`, `Size`, `Line`, `Radius`), `Color`/`Tint` built only
  there, `Theme::brand()`/`Theme::new`. `sqyre-next-ui` builds the
  one `egui::Style`/fonts from it. The brand-"S" spinner geometry in
  `sqyre-next-ui`'s widgets is `pub(super)` and its doc comment says
  "the native shield coverage the old app shared arrives with
  `next-overlay`" — the paint seam is Decision 7.
- **Locks already standing**: `NEXT_CRATE_LAYER_EDGES` in
  `crates/next/sqyre-next-app/tests/architecture.rs` already allows
  `sqyre-next-app -> sqyre-next-overlay`, and the `cargo deny` egui
  wrapper row already names `sqyre-next-overlay` (I19). No row for
  the crate itself exists yet: it arrives with the crate (commit 1).

Work only in the new tree, `crates/next/`. The old tree is frozen:
read it as the inventory of today's values and behaviours, never
change it and never depend on it (I24). The one old-tree-shaped
exception the README already names is copying: a crate that starts
from old code copies it verbatim in one commit (naming the source
commit), then reshapes it within its milestone (Rules, rule 1).
Where a verbatim copy cannot build against the new crates — today's
`sqyre-overlay` names `sqyre-ui` (icons, brand S, HUD, host log),
old `sqyre-persist` configs/catalogues, old `sqyre-ports` diag and
globals, and kept `sqyre-capture`/`sqyre-hotkeys` directly — the
copy substitutes the new types mechanically and nothing more;
every such substitution is listed in commit 1's scope so the
reshape commits after it are behaviour-only changes on top of a
building copy. If a module cannot be made to build that way at all,
it is written fresh against the new ports with the old code as
reference (the `sqyre-next-persist` precedent), and the commit says
which modules those are.

## Before you start

Read these files first:

- [`AGENTS.md`](../../AGENTS.md) and [`crates/AGENTS.md`](../../crates/AGENTS.md): errors, logging, clippy, `#[cfg]`, git and done-gate rules
- [`structure/README.md`](../README.md): the `next-overlay` section,
  the invariant rows I8, I9, I10, I16, I19 (and I24, which bounds
  every kept-crate reach below), the Deferred list, and the
  switch-over section — step 2 hands each kept crate its adapter
  code and explicitly does **not** cover the overlay button hosts
- [`docs/plans/overlay-host-consolidation.md`](../../docs/plans/overlay-host-consolidation.md):
  why the three desktop hosts drifted, the decisions already taken
  there (click fires on release; outside-press dismiss on press;
  Wayland arms dismiss like the others), and Phases A–I — Phase I
  (one marks surface per platform, in `sqyre-capture`) is done
  headless, its live hand-checks still owed; Decision 1 finishes
  the consolidation first (commits 2a–2c)
- [`docs/ANDROID.md`](../../docs/ANDROID.md), **Overlay buttons**
  and the parity table: accessibility-overlay windows owned by
  `SqyreAccessibilityService`, a host thread (not the egui frame)
  showing/hiding from the foreground package and the image-gate
  map, press-to-stop and buttons-in-detection settings, no hover tip
- [`next-run.md`](next-run.md): the `CaptureSession`/
  `OverlayDetection`/`SpanCounter` ports, the one template search
  (`sqyre_vision::search`, commit 4) the gate must reach through
  `TemplateSearch`, the adapters' mapping table (commit 5), and
  "Not in this milestone" (marks/grabs/click-effects are here)
- [`next-ui.md`](next-ui.md): `Services` handed to the overlay
  (ports traits built once by the app; sinks as plain values;
  `detection` is the field this milestone makes real), the theme
  (I16: the theme names no egui type; `sqyre-next-ui` builds the one
  `Style`/fonts), and commit 6's logs (a pinned find's desktop
  outline is painted by this crate)
- [`next-app.md`](next-app.md): commit 7b (the running mark reads
  the run session), commit 8a (`ShellEvents`, the Android kit, no
  placeholder slots — decision 8), and "Not in this milestone"
  (the overlay hosts, greps and click-effect hosts are here)
- the Example Maps, which are the behaviour spec (open the map
  before changing the behaviour it states, and follow its rules for
  Questions and `Test:` citations):
  [`runtime/overlay-buttons.md`](../../docs/examples/runtime/overlay-buttons.md)
  (pressing, hub fan, placement and paint, tooltip, hotkey chooser;
  Android and the relocate editor mode are out of scope there),
  [`runtime/desktop-marks.md`](../../docs/examples/runtime/desktop-marks.md),
  [`ui/action-logs.md`](../../docs/examples/ui/action-logs.md)
  (hover/select outlines the find on the desktop),
  [`ui/recording-input.md`](../../docs/examples/ui/recording-input.md)
  (the grab owns the click while armed; overlay buttons clear and
  the fan snaps shut during screen-click capture),
  [`ui/surfaces.md`](../../docs/examples/ui/surfaces.md) (every
  overlay target follows it, per `overlay-buttons.md`),
  [`ui/data-editor-forms.md`](../../docs/examples/ui/data-editor-forms.md)
  § Overlay buttons and [`ui/entities.md`](../../docs/examples/ui/entities.md)
  (a button is named after its macro, follows renames/deletes, once
  per program; the hub), and
  [`runtime/search-detection.md`](../../docs/examples/runtime/search-detection.md)
  only for what the executor already shares with the gate (one
  search, region-first; the gate itself is not a detection action)
- the new code you build on:
  - `sqyre-next-ports`: `detection.rs` (`OverlayDetection`,
    `SpanCounter`, `DetectionSpan`), `capture.rs` (`CaptureSession`,
    `ScreenCapturer`, `MonitorLayout`, `FrameToken`/`Freshness` on
    `Capture`), `search.rs` (`TemplateSearch`), `lookup.rs`
    (`RunCatalog`: programs, `variant_files`, `mask_file`),
    `click_fx.rs`/`highlight.rs` sinks, `diag` (the only log façade)
  - `sqyre-next-adapters`: `capture.rs` (`OsCapture` as capturer,
    session and monitors), `search.rs` (`VisionSearch`),
    `window.rs` (`OsWindows`), `shell.rs` (`install_shell_handlers`,
    `DocumentPicks`), `map.rs` (the one mapping table)
  - `sqyre-next-app`: `services.rs` (both builders' no-op detection
    counters), `android/mod.rs` + `kit.rs` (`ShellEvents`,
    `ActiveRun`, `request_overlay_run`/`request_stop`), `lib.rs`
    (the run session's mark, `adopt_overlay_run`), `seed.rs` (the
    hub blocker), `view.rs` (Logs window pin), its Data Editor
    Overlay Buttons tab, and
    `tests/architecture.rs` (`NEXT_CRATE_LAYER_EDGES`, the egui and
    unsafe locks, the no-`static`-`dyn` scan)
  - `sqyre-next-persist`: `settings::OverlaySettings`, `Op` for
    `OverlayButton` (New/Delete), `LibraryHandle` commit door and
    the seeding precedent (`ensure_temporary_program`)
  - `sqyre-next-domain`: `overlay_button.rs` (`OverlayButton`,
    `ShowWhenFound`, `QUICK_ACCESS_HUB_NAME`), `CoordRef`
  - `sqyre-next-theme`: `Theme`, `Palette` (incl. `BRAND_GOLD`,
    `brand_cream`), `Color` (constructors are the theme's alone)
  - `sqyre-next-bridges`: `ScreenClick`/`Picked`, `Recording`,
    `StopFlag`/`StopSignal` (read here only through ports values)
  - `sqyre-next-executor/src/coords.rs`: how points/search areas are
    placed on the live desktop (`pub(crate)` — the gate seam is
    Decision 4)
- old-tree reference only (inventory, never copy wholesale):
  - `crates/sqyre-overlay/` — the whole crate (~15,800 lines):
    `lib.rs` (`ButtonFace`, feature gates), `macro_overlay.rs`
    (sync, focus poller at 500 ms, `HostQueues`, hub state, Android
    sync), the OS-neutral host logic (`host_common.rs`,
    `host_core.rs`, `host_handle.rs`, `host_press.rs`,
    `hub_dismiss.rs`, `hub_fan.rs`, `hub_layout.rs`, `os_popup.rs`,
    `popup_menu.rs`, `context_menu.rs`, `chooser_hit.rs`,
    `pending_wake.rs`), the platform hosts (`linux/x11/` —
    `host_loop`, `paint`, `relocate`, `geometry`, `visibility`,
    `chooser`, `passthrough`, `events`, tests; `linux/wayland/` —
    layer-shell `host_loop` with X11 fallback in `linux/mod.rs`;
    `win.rs`), `android.rs` + `button_visibility.rs`,
    `gate_poll.rs` (visibility poller: round-robin, stale retry,
    anti-stuck hold, pause-while-running), `recording.rs` (grab,
    frozen cover, outline/markers, coords HUD), `raster.rs`
    (ARGB/opaque faces, tip/menu raster, brand S via `sqyre-ui`),
    `focus_gate.rs`, `fps_diag.rs`, and `bin/overlay_sandbox.rs`
    (`make overlay-sandbox`)
  - `crates/sqyre-capture/src/`: `marks.rs` (`MarkSurface`,
    `SelectionOutline`, `PointMarkerOverlay`), the platform surfaces
    (`linux/x11/marks.rs`, `linux/wayland/marks.rs`, `win/marks.rs`,
    chosen in `linux/marks.rs`), `click_fx_host.rs`,
    `outline_geometry.rs`, `overlay_omit.rs` + `overlay_omit_gate.rs`
    (the kept crate's omit gate the gate poller and hosts hang off
    today), `ports_bridge.rs` (the capture-status wiring
    `MacroOverlay::new()` installs today)
  - `crates/sqyre-app/src/overlay/`: `gate_match.rs` (the search the
    poller's `GateMatchFn` points at — capture + vision composed by
    hand, the composition `TemplateSearch` replaces) and
    `click_fx.rs` (the `SharedClickFx` listener wiring);
    `shell/overlay_sync.rs` (how the old shell fed `sync`: running
    name, relocate, hub snaps) and `app/load.rs` (poller and hosts
    built at startup)

## Rules for every commit

These are the rules of [`next-app.md`](next-app.md) and
[`next-run.md`](next-run.md), and they still apply:

- **Gate.** `make fmt && make check && make test` must pass on every
  commit. Add `make windows` **and**
  `cargo check -p sqyre-next-overlay --target x86_64-pc-windows-gnu`
  for a commit touching `#[cfg(windows)]` code (`make windows`
  builds the old app, so the cargo check is what compiles the new
  host — the `next-app` precedent). Add `make android-check` for a
  commit touching Android-reached code. (There is no sandbox
  commit — Decision 2; `make overlay-sandbox` keeps building the
  old crate.) Report which gates ran, and say plainly when
  one was not run.
- **Coverage.** Never lower a floor. `sqyre-next-overlay` has none
  yet: give each new file this plan creates a floor in
  `scripts/coverage-floors.json` at its measured value minus 2
  points, in the commit that creates the file, and run
  `make coverage-floors` from then on. Platform loop files will
  measure low headless; a low measured floor is a fact to report,
  not a reason to omit the entry — the adapters-probe precedent
  (floor 23.0, "the live probe itself runs only from the Settings
  page") is the shape.
- **Git.** Author and committer are the repo owner, with no AI
  attribution, trailers or co-authors. Subjects read
  `next-overlay: <what is now true>`.
- **Final form only.** No interim code, no placeholder slots or
  stub hosts: a host that does not exist yet is absent, not a
  no-op behind a trait. Copies and moves never share a commit with
  behaviour changes. No backwards compatibility inside the new tree.
- **No silent exceptions.** No skipped test, special-case branch
  or `#[allow]` to make a case fit. Change the code so the case
  fits, usually by splitting the concept; if that is impossible,
  stop and ask, naming the exception and why. Two named, evidence-
  backed candidates are already visible and are settled in
Decisions below,
  not exceptions to smuggle in: the crate's `unsafe` FFI (X11,
  layer-shell, Win32 — it cannot carry `#![forbid(unsafe_code)]`)
  and any kept-crate global an adapter must still drive until the
  switch-over (the omit hook). Neither lands without its lock and
  its `// SAFETY:` reasoning in the same commit.
- **Locks arrive with the code.** The crate's row in
  `NEXT_CRATE_LAYER_EDGES`, its `cargo deny` wrapper rows, its
  `clippy.toml` repeat of the `crates/next` bans, the architecture
  test's FFI exception for its `unsafe`, and any new adapters seam
  land in the commit that creates the code they guard — not a later
  tightening. egui is a dependency only of `sqyre-next-ui` and
  `sqyre-next-overlay` (I19, row already standing); this crate
  names **no `sqyre-next-ui` type** (README `next-overlay`): no
  `Services`, `Jobs`, `Path`, `Frame`, widget, or `ViewCx` — services
  arrive as the ports values and plain closures of commit 3. New
  crates have no features but `test-support` and `sandbox`: the old
  `runtime`/`hooks` features do not carry over; live code is gated
  by `target_os` alone. `Cargo.lock` changing means `make machete`
  and regenerating the flatpak cargo sources, per `AGENTS.md`.
- **Tests** are headless: no display, portal, `/dev/input`, device,
  or real sleeps (fake clocks and recorded surfaces, as the copied
  tests already do). A behaviour a map states gets a test cited as
  `Test: <path>::<fn>` or a named table-test row, per the maps'
  rules. Copied tests keep their names where the behaviour keeps
  its; a renamed test updates its map citation in the same commit.
- **Threading.** Host threads are this crate's own (button hosts,
  focus poller, gate worker, click-flash worker, recording wake
  poller), spawned by value and joined/abandoned exactly as the
  copied code does on shutdown — thread spawn here is not under
  `Jobs` (that lock is the renderer's, `next-ui` decision 12; the
  architecture test permits `thread::spawn` bans only for
  `sqyre-next-ui`/`sqyre-next-app`, and a `clippy.toml` for this
  crate must not grow a spawn ban its hosts cannot live under).
  What the app must never do is wait on them: clicks, moves and
  context picks drain as values on the app's next frame (Decision 7
  is how the frame is woken).

## Owner decisions (do not re-ask)

1. **The crate's shape** (README `next-overlay`, owner): a copy of
   today's overlay platform modules, then reshaped — it takes
   `CaptureSession` and `OverlayDetection` by constructor, depends
   on the theme, never names a `sqyre-next-ui` type
   (the README's parenthetical `make overlay-sandbox` proof is
   retired by Decision 2 — the sandbox stays the old crate's), and
   its running mark reads the run session (S8's fix on the overlay
   side; the app side landed in `next-app` 7b).
2. **One template search** (I8; `next-run` commits 4–5, README
   `next-run` step 5): the executor, Match Check and **the overlay
   gate** reach `sqyre_vision::search` through the `TemplateSearch`
   port, which `sqyre-next-adapters` implements. The gate's old
   hand-composed capture+vision match (`gate_match.rs`) does not
   carry over as code; the gate's scheduling behaviour is
   simplified per Decision 4 (commit 5).
3. **No globals** (I9): no `host::install`, no `static` `dyn`, no
   `install_*` into a global another crate reads. Today's overlay
   installs three: capture-status hooks (`wire_ports_capture_status`
   in `MacroOverlay::new()`), the capture omit hook
   (`set_overlay_omit_hook` in `host_handle.rs`/`android.rs`), and
   Android input handlers (`overlay_input::set_*` in `android.rs`).
   Each is removed or re-owned at its adapters/app seam in the
   reshape commits; the kept crates' own surviving globals are the
   adapters' to hold until the switch-over, exactly as
   `sqyre-next-adapters`' lib doc already states.
4. **Layers** (I10, I24): this crate's edges are theme, persist,
   ports and domain. It never names a kept crate, an old crate, or
   `sqyre-next-ui`/`sqyre-next-app`/`sqyre-next-executor`. What it
   needs from a kept crate (marks surfaces, the grab, Android
   overlay windows, the omit hook) arrives through
   `sqyre-next-adapters` surfaces added in the commits below, with
   their deny/architecture rows in the same commit.
5. **Theme is the only paint authority** (I16): every size, space,
   colour, stroke, radius and text style the overlay paints is a
   theme type only the theme constructs, or a stored button value
   converted through one (`Color::rgb` and friends). User-stored
   button colours are data, not literals; chrome constants copied
   out of `raster.rs` (tip panel, menu chips) become theme values
   or are named as the exception Decision 7 settles.
6. **Android slots already landed stay landed** (owner, 2026-12-14;
   `next-app` decision 8): stop, continue, overlay-run and
   document-pick slots exist as `ShellEvents` values. This milestone
   creates no placeholder slot for a handler it does not use; per
   Decision 3 the Android host's click/move/context values are
   created in commit 8, wired to real `ShellEvents` methods.
7. **The switch-over is not this milestone.** Deleting the old
   crates, handing kept crates their adapter code, reshaping the
   kept crates onto the new ports, renaming `sqyre-next-*`, and the
   parity gate's live checks (X11/Wayland/Windows/Android by hand,
   marks surface included) are the switch-over's
   (`structure/README.md`). Step 2 explicitly does not cover the
   overlay button hosts; Decision 3 records what that leaves for
   Android, and the switch-over performs the rename/final moves.

## What the crate is

`sqyre-next-overlay` (`crates/next/sqyre-next-overlay/`), the second
egui crate (I19) and the only other one. It holds, in final form:

- **Button hosts, desktop.** One handle per desktop backend behind
  the copied `HostHandle`/`HostCmd` seam: X11 override-redirect
  windows (with the 24-bit no-compositor face path the parity gate
  names), Wayland layer-shell surfaces with X11 fallback, and
  Windows layered topmost windows — sharing the copied OS-neutral
  core (`host_common` specs/queues, `host_core` fan/dismiss/press
  state, `host_press`, `hub_dismiss`, `hub_layout`, `os_popup`,
  `popup_menu`, `context_menu`, `chooser_hit`), consolidated to
  one handle/spec-loop/click-path before wiring (commits 2a–2c,
  Decision 1).
- **The façade** (`MacroOverlay`, renamed only if the copy forces
  it): owns the button specs built from a snapshot the app hands
  it, the focus poller, the hub fan, relocate/context/chooser
  drains, and one `SpanCounter` whose hide/show its hosts honour.
  It takes `CaptureSession` and `OverlayDetection` **by
  constructor** — concrete ports values, never globals it installs
  (decision 3) — plus the theme, the overlay settings snapshot
  (`press_stops_run`, `buttons_in_detection`, `buttons_over_sqyre`),
  and the run-session seams of Decision 7 (running-mark reader,
  stop raiser, wake). Its running mark reads the run session's
  name, not any list selection: busy, press-to-stop and the gate
  poller's pause all key off that one name (`NameKey` comparison,
  I6 — today's `eq_ignore_ascii_case` on strings does not carry
  over).
- **The gate.** The visibility poller (`ShowWhenFound` buttons):
  round-robin scheduling on a background thread, one capture +
  one `TemplateSearch` per look through the ports, the found-map
  the hosts map/unmap from without waiting for a frame, under the
  simplified gate rule of Decision 4 (commit 5): interval polls
  only, current-window eligibility, token-reuse, immediate
  found/not-found.
- **Marks and click flash.** `SelectionOutline` (four gold edges),
  `PointMarkerOverlay` (one gold square per point) over a
  `MarkSurface` pool, and the click-flash worker behind
  `SharedClickFx`'s listener — the parity gate's "search-area
  outline, point markers, click flash" surface, and the paint
  behind the Logs window's pinned find. The platform windows stay
  the kept capture crate's behind an adapters seam (Decision 5,
  commit 6).
- **The recording host.** The selection grab / frozen cover that
  owns the pointer while screen-click capture is armed, feeding
  the new bridges' `ScreenClick` values, plus the coords HUD while
  the main window is hidden. Same Decision 5 seam.
- **Android (Decision 3).** This crate's own host module (copied
  `android.rs` + `button_visibility.rs` logic, window calls through
  an adapters seam, taps to `ShellEvents` values — commit 8).

## Commits

In the order below, one concern each, as amended by the owner
answers in [Decisions](#decisions-from-the-owner-questions-2026-12-14)
(the `next-ui`/`next-app` precedent): consolidation (2a–2c) runs
before the reshape, the gate (5) is simplified, and there is no
sandbox commit (10).

### 1. `next-overlay: the crate stands, host logic copied headless`

Create `sqyre-next-overlay` with its locks, and copy the OS-neutral
overlay logic (no platform windows yet): `host_common`,
`host_core`, `host_press`, `hub_dismiss`, `hub_fan`, `hub_layout`,
`os_popup`, `popup_menu`, `context_menu`, `chooser_hit`,
`pending_wake`, `focus_gate`, `button_visibility`, the gate
poller's scheduling helpers (`next_due`/`next_wait`; the
anti-stuck tracker does not carry over — Decision 4), the
outline geometry, and `raster.rs`'s pure paint (ARGB/opaque faces,
tip/menu raster). Mechanical substitutions only, each listed in
the commit body: old domain/persist/ports types → new ones
(`OverlayButtonConfig`/`ProgramCatalog` → the domain's
`OverlayButton` entries and `RunCatalog` values; `DesktopRect`/
`WindowInfo` → ports; diag → `sqyre_next_ports::diag`; hub id
strings → the new domain's hub name plus this crate's internal
spec tokens, which are not persisted anywhere); old
`sqyre_ports::test_support::window` → the ports fake. Copied tests
come with their modules (`spec_delta`, press classification, fan
placement, tip refresh, stale-hit tracker, raster ink) — they are
the headless proof the copy did not change behaviour, and the
`overlay-buttons.md`/`desktop-marks.md` citations they will carry
land with commit 3's reshaped API (a citation to a moved test is
updated in the move commit, never left dangling).

Lands with the crate, in this commit: the
`NEXT_CRATE_LAYER_EDGES` row (`sqyre-next-overlay` → theme, persist,
ports, domain); `deny.toml` wrapper rows adding the crate to
`sqyre-next-theme`, `sqyre-next-persist`, `sqyre-next-ports` and
`sqyre-next-domain` (the egui row already names it);
`crates/next/sqyre-next-overlay/clippy.toml` repeating the
`crates/next` bans; `#![forbid(unsafe_code)]` (no platform code
yet — commit 2 brings the FFI exception with the FFI); no features
but `sandbox`/`test-support` (both declared, unused code behind
neither yet — `sandbox` stays declared-but-unused this milestone,
Decision 2); and an
architecture test asserting the crate's manifest names no
`sqyre-next-ui` (the dependency half of decision 1's "never names
a ui type"; the source half lands in commit 3). Coverage floors
for each copied file at measured − 2.

Gate: standard gate; `make machete` (in `make check`) plus the
flatpak cargo-sources regeneration if `Cargo.lock` moves.

### 2. `next-overlay: X11, Wayland and Windows hosts copied from today's overlay`

Copy the platform hosts move-only from source commit `f40e66e1`
(the last commit touching `crates/sqyre-overlay` at plan time —
re-verify at implementation time and name the actual source):
`linux/x11/*`, `linux/wayland/*`, `linux/mod.rs` (layer-shell →
X11 fallback), `win.rs`, and `host_handle.rs`. Mechanical
substitutions as in commit 1, plus the two seams the copy cannot
build without, each added here and nowhere else:

- the capture-omit hook: `sqyre-next-adapters` gains the one
  surface that hands a hide/show hook to the kept capture crate
  (`set_overlay_omit_hook` over `sqyre_capture`), because the
  copied `HostHandle::spawn` installs one and I24 forbids this
  crate naming `sqyre-capture`. This is the kept global decision 3
  names; commit 3 re-owns it behind the constructor's
  `OverlayDetection`/`SpanCounter`, and the adapters surface is
  deleted in that commit if nothing else needs it — locks and
  removal land together, never a silent second path.
- `epaint`/font plumbing the raster already used (`fontdue`,
  `epaint_default_fonts`) stays a direct dependency, copied as-is.

The crate's root drops `#![forbid(unsafe_code)]` in this commit
and `architecture.rs`'s FFI-crate set gains `sqyre-next-overlay`
in the same commit, with the reason named (X11/Wayland/Win32 FFI);
every copied `unsafe` block keeps or gains its `// SAFETY:`
comment (`crates/AGENTS.md`). No behaviour change: the hosts paint
and answer exactly as copied, driven only by tests until commit 9
wires the app.

Gate: standard + `make windows` + the windows-target cargo check
for this crate. Coverage floors for the copied platform files at
measured − 2 (expected low; reported, not hidden).

### 2a–2c. Consolidation finished first (owner, 2026-12-14; Decision 1)

Before any reshaping (commits 3+) or wiring (commit 9), the copied
hosts are brought to
[`overlay-host-consolidation.md`](../../docs/plans/overlay-host-consolidation.md)'s
Done criteria. The old tree already carries much of that plan
(`HostHandle`, `HostCore`, `reconcile_specs`, the press/release
machine in `host_press`, `hub_dismiss::outside_press`,
`os_popup::layout_tip`, `popup_menu`), so the first act of 2a is
re-measuring each phase and drift against the copied `FakeHost`
suites in the new tree: a phase whose behaviour already matches
its rule produces no commit, and the report names the copied test
that proves it — an empty commit is never created to claim work.
Each remaining gap lands as its own commit, mechanical extractions
separate from the behaviour fixes they enable, each test cited
from `overlay-buttons.md`:

- **2a. `next-overlay: one spec-update loop places every button`** —
  Phase D completed: `reconcile_specs` is the one loop on every
  host (hub first whatever the spec order; satellites against the
  current hub position; dragged button keeps its live position;
  removed buttons destroyed with drag/tooltip cancelled; tooltip
  refreshed). Behaviour fix owned here: satellites listed before
  the hub place correctly on X11 and Windows.
- **2b. `next-overlay: one click path fires on release everywhere`** —
  Phases E–F completed: the shared press/release machine decides
  at press and fires on release over the same button (release
  elsewhere cancels; X11 does not unmap/restack on press, Windows
  takes capture on every press, click-through mode takes the
  polled release — the copied per-backend notes); outside-press
  hub dismiss arms on fan-open on every backend including
  Wayland, through the one `hub_dismiss` helper.
- **2c. `next-overlay: tooltips and menus paint from one layout`** —
  Phases G–H completed: `layout_tip` is the one tooltip layout
  (monitor under the button's centre; refresh on text/UI-scale
  change on every host), the shared `PopupMenu` model carries
  chooser/context hit-testing and press→release→pick, and every
  paint change repaints (Windows `border_width`/`icon_hover`
  included — `spec_delta` already classifies them; the host must
  honour it). Wayland's context menu and a Windows chooser remain
  the consolidation doc's follow-up, out of scope per the map.

Gate for each: standard + `make windows` + windows-target check.
The consolidation doc's step-17 manual check (fullscreen XWayland
on GNOME, native layer-shell on KDE/COSMIC, borderless game on
Windows) stays owed at the parity gate — headless `FakeHost` tests
are this milestone's proof, live clicks are the switch-over's.

### 3. `next-overlay: services arrive by constructor, the mark reads the run session`

The reshape (README `next-overlay`; I9, I10 part; fixes S12's
overlay side, S15): `MacroOverlay::new` takes its services as
constructor values and installs nothing —

- the `CaptureSession` the focus/cursor reads go through (ports),
  replacing `wire_ports_capture_status()` and every direct
  `sqyre_capture` status/cursor call in the copied façade;
- the `Arc<SpanCounter>` the façade owns (built here from the
  hosts' hide/show, handed to the app as its
  `Arc<dyn OverlayDetection>` in commit 9) — the omit-hook
  adapters surface from commit 2 is deleted here and the hosts'
  `SetCaptureOmit`/affinity paths become the counter's hide/show
  closures, ack-and-wait semantics preserved (the nesting and the
  ack never change; Decision 4 simplifies only the gate poller);
- the running mark as a reader value over the run session
  (Decision 7: a shared `Arc<Mutex<Option<EntityName<kind::Macro>>>>`
  the app updates on launch/finish, handed by constructor), so
  busy/press-to-stop/gate-pause read the session's macro and
  **never a list selection** — `overlay-buttons.md`: "The running
  mark follows the macro that started the run; selecting another
  macro in the list does not move or clear it";
- the stop raiser and the wake as plain closure values (Decision 7),
  replacing the old `StopFlag` slot and the `egui::Context` the
  copied `sync`/`set_wake` took — this crate's public API names no
  egui type for wakeup, and no `sqyre-next-ui` type at all;
  architecture test gains the source-level half: no
  `sqyre_next_ui` path in this crate's sources;
- `sync` takes a snapshot value (enabled `OverlayButton` entries
  with program names and app-resolved positions, the hub's
  satellites, `OverlaySettings`, preview/relocate flags) instead
  of old configs + catalogue + a `Vec<String>` queue: clicks drain
  as typed values (macro name by `NameKey`, or a hub action),
  moves and context picks as the copied `OverlayButtonMove`/
  context-action types over typed ids. Positions in the snapshot
  are resolved by the app (on commit/settings change, never per
  frame here) — this signature is that contract.

Lands/enforces: a table test over the press decision (stop /
busy-ignore / fire) against a fake run-session reader, cited from
`overlay-buttons.md`; a test that changing a fake "selection"
cannot move the mark (the reader is the only input); the copied
`host_press`/`host_core` suites under the new names. Map duties:
`overlay-buttons.md` gains no new rule here — its existing rules
get their first new-tree citations from these tests and the copied
suites (Examples are added as citations resolve, per the maps'
rules).

### 4. `next-overlay: faces paint from theme and stored button values`

Reshapes the paint path (I16; fixes the `sqyre-ui` half of S15):
`ButtonFace` construction reads the domain `OverlayButton`'s stored
values and `OverlaySettings`' seeded defaults — never a `#rrggbb`
string parse of its own — converting every channel through
`sqyre_next_theme::Color`; the chrome constants `raster.rs` carried
as literals (tip panel fill/border/text, menu chip states, paddings,
font sizes) become theme values (palette fields / scales) added to
`sqyre-next-theme` in this commit if the inventory shows a gap,
with the theme's contrast test extended over any new pair.
`spec_delta`'s repaint classification is preserved and now
test-covered in the new tree for every paint field, including
Windows' `border_width`/`icon_hover` (`overlay-buttons.md`: "Every
paint change … repaints the button"). The brand-S geometry moves
to `sqyre-next-theme` as data in this commit (Decision 7), with
`sqyre-next-ui` switched to consume it from there in the same
commit — one owner for the S geometry, two painters (egui shapes
there, CPU coverage here); this crate rasterizes from the theme
source and copies no painter wholesale from old `sqyre-ui`.

Gate: standard (+ windows-target check if `win.rs` paint paths are
touched). Coverage: raster floors kept/raised, never lowered.

### 5. `next-overlay: the visibility gate searches through the one template search`

Reshapes `gate_poll` onto the ports (I8, I9; the gate half of
`next-run` step 5): the poller is constructed with the
`ScreenCapturer`, `TemplateSearch`, `RunCatalog` snapshot and
`MonitorLayout` it needs (values, no `GateMatchFn` fn-pointer into
the old app), and one look is: resolve the gate's search area →
capture through the port inside an `OverlayDetection` span →
search each target's variant files (mask file from the catalog)
through `TemplateSearch` → found/not-found. The old
`gate_match.rs` composition (per-variant blur/scale/FFT warming)
does not carry over; the one-search parity `next-run` commit 4
proved is what makes this a substitution, not a behaviour change.
The gate is **simplified** (owner, 2026-12-14; Decision 4): the
copied state machine does not carry over. What remains is one rule
per button — poll on its interval (round-robin across gated
buttons) only while no macro run holds the session (the
run-session reader pauses it) and while the button is
focus-eligible against the **current** active window (General
buttons always; a bound program's button only when
`WindowBinding::matches` accepts the active window, re-derived
over ports `WindowInfo`); a look whose `FrameToken` is unchanged
reuses the last result, a new token searches again, and
found/not-found applies immediately — no anti-stuck hold, no
stale-retry lane, no needs-fresh re-arm, no last-foreign window
carried across blips, no resume-clears-hits dance (a paused poller
simply does not poll, and its found-map is cleared on pause so
nothing resurfaces stale). Position/search-area resolution stays
the app-resolved snapshot of commit 3. The copied `gate_poll`
tests for the dropped machinery are deleted in this commit, not
carried; the surviving scheduling tests are rewritten to the
simple rule and cited from `overlay-buttons.md`, which gains the
gate rule in this commit if it does not already state it. This is
a deliberate behaviour change from the shipped app (portal-HUD
flicker behaviour will differ) and the commit message says so.

Gate: standard; `make bench` before/after recorded in the commit
message with the gate tick not grown (the `next-run` commit 4
rule, applied to the poller's search). Map duty:
`search-detection.md` is the executor's map and gains nothing;
`overlay-buttons.md` gains the simplified gate rule and its test
here, in the same commit, since the behaviour changed.

### 6. `next-overlay: marks, click flash and the recording grab are its hosts`

Brings the desktop-marks surface and the recording host in
(`desktop-marks.md`: search-area outline and recorded-point
markers, gold rectangles, one surface per session, click-through
and topmost on every platform; `recording-input.md`: the grab owns
the click while armed, overlay buttons cleared and the fan snapped
shut during screen-click capture; `action-logs.md`: hovering or
selecting a find outlines it on the desktop — the Logs window pin
this commit finally paints).

- `SelectionOutline`/`PointMarkerOverlay` logic (copied from
  `sqyre-capture/src/marks.rs` + `outline_geometry.rs`, tests
  included) over a `MarkSurface` pool of `DesktopRect`s.
- The click-flash worker (copied `click_fx_host.rs` behaviour:
  newest press wins, coalesced, expires on its flash duration) as
  the listener the app installs on `SharedClickFx`.
- `RecordingOverlay` reshaped: driven by the new bridges'
  `ScreenClick`/`Recording` values (no old `ScreenClickBridge`),
  taking preview rects (recording selection, tooltip preview, a
  pinned log find) and the `CaptureSession` cursor by constructor;
  the grab/frozen-cover and platform mark windows stay the kept
  capture crate's (Decision 5): an adapters surface over them is
  added here with its rows, this crate copies the policy, and the
  kept crate keeps its windows until the switch-over reshapes
  capture. The coords HUD while the main window is hidden rides
  the same adapters surface and this host.

Tests: rect-list-in/rects-out over a recording surface (copied),
click-flash coalesce/expire on a fake clock, button-clearing while
screen-click is armed. Gate: standard + windows-target check.

### 7. `next-overlay: the Quick Access Hub seeds through the library door`

The named persist seam (`seed.rs`'s blocker; `data-editor-forms.md`:
"The Quick Access Hub is a button in the General program. It is
created with General and can be disabled"; `entities.md`: a hub
button is `fixed` — neither renamed nor deleted). `sqyre-next-persist`
gains the one internal creation path old persist had
(`default_quick_access_hub_button` + `repair_quick_access_hub`):
creating the reserved hub button in General through a commit,
bypassing only the named-after-a-macro check for that one reserved
name, and repairing its icon/position on load as the old code did.
`seed_general` calls it beside the entities it already seeds. No
other kind gains a bypass; a trybuild-style negative test holds
that `Op::create::<OverlayButton>` still refuses a macro-less name.

Gate: standard. Map duty: the hub's creation/disable rules above
gain their citations here if they have none.

### 8. `next-overlay: Android buttons run through the shell's slots` *(Decision 3)*

The hybrid split (Decision 3): this crate owns the Android
host's logic (copied `android.rs` reconcile + `button_visibility`
rules — foreground-package gating, gate map, editor pinning,
clamp-to-display — reshaped onto ports `WindowInfo`/`WindowBinding`
matching and the run-session reader for busy/press-to-stop), while
the window calls themselves (`upsert`/`remove`/`clear`, display
size, fresh-frame wait) go through a new `sqyre-next-adapters`
surface over the kept `sqyre-android` bridge, and taps/moves/context
arrive as constructor closure values the app wires to real
`ShellEvents` methods (overlay-run and stop already exist; move and
context methods are added to `ShellEvents` in this commit —
values with tests, never placeholders). The simplified gate rule
(Decision 4) applies here through the same span counter.

Gate: standard + `make android-check`. Map duty:
`overlay-buttons.md` keeps Android out of scope; `docs/ANDROID.md`'s
**Overlay buttons** section is amended in this commit if ownership
wording changes ("owned by `SqyreAccessibilityService`" stays true
either way — the Kotlin service still creates the windows).

### 9. `next-overlay: the app drives the overlay from one snapshot`

Wiring (I9, I15's app side; the app half of README `next-overlay`):
`SqyreApp` builds the overlay once at startup from the same values
`Services` is built from — theme, `CaptureSession`
(`OsCapture`), the run-session slot, stop/wake closures over the
bridges/Jobs (Decision 7), settings — and:

- hands the overlay's one `SpanCounter` to **both** service
  builders (`build_ui_services` and `build_run_services` in
  `services.rs` lose their per-build no-op counters;
  `set_buttons_in_detection` is pushed on settings change, through
  the settled-settings path `next-app` commit 1a built, never per
  frame);
- syncs the overlay from the derived snapshot rebuilt on commit
  (enabled buttons per program with resolved positions, hub
  satellites once commit 7 lands, relocate while the Data Editor's
  Overlay Buttons tab is active and a button is selected there —
  Decision 8), and drains its queues each frame: a click launches
  through the one launch path as `Launch::Overlay` (the same error
  as every other origin for a macro that cannot run, I4); a move
  commits the button's new x/y as one undo step through the
  library door (I1); a context pick disables the button through a
  commit or opens Settings → Overlay;
- while screen-click capture is armed (`recording-input.md`),
  clears the buttons and snaps the fan shut for that frame, as the
  old shell did.

Android wiring for commit 8's closures (the `ShellEvents`
move/context methods) rides here; desktop-first is the order (the
parity gate's Android check stays a switch-over gate).

Gate: standard (+ `make android-check` if the Android closures
land here). Lands/enforces: the app-side tests that a click queue
drained on a frame launches through the one path (fake run kit),
that a settings change reaches `set_buttons_in_detection` exactly
once, and that no frame without a commit rebuilds the overlay
snapshot (the Android-kit generation pattern, `next-app` 8a).
`sqyre-next-app`'s coverage floor is kept, never lowered; new app
files get measured − 2.

### 10. No sandbox commit (owner, 2026-12-14; Decision 2)

There is no sandbox step in this milestone: `make overlay-sandbox`
keeps building the old crate's `bin/overlay_sandbox.rs` from the
frozen tree, unchanged and unported, until the switch-over deletes
it. This crate declares the `sandbox` feature (commit 1, allowed
by the skeleton) but ships no bin behind it in this milestone;
hosts are exercised headlessly and through the wired app
(commit 9). If the sandbox is ever wanted for the new crate, it is
its own later commit, not a rider on any commit above.

## After each commit

Update `structure/README.md`'s `next-overlay` section to say what
is now true, which type or test enforces it, and what moved — in
the style of `next-ui`. Keep its **Enforced by** true at every
point: each test named above lands in the commit that needs it.
If an Example Map gains or settles a rule (the map citations
follow the maps' own rules), amend the map in the same change.
Do not edit `structure/README.md`'s other milestones' sections
from here (the plan-accompanying change may amend this section's
**After** line and add the Plan link, nothing else).

## Not in this milestone

- **The switch-over.** Deleting the old `-app`/`-ui`/`-overlay`/
  `-executor`/`-persist`/`-serialize`/`-validate`, moving each kept
  crate onto the new domain/ports with its adapter code (README
  step 2 — which explicitly does not cover the overlay button
  hosts; Decision 3 records what that means for Android), deleting
  the adapters, renaming `sqyre-next-*` → `sqyre-*`, returning the
  data dir to `~/.sqyre`, and the parity gate's live checks are
  the switch-over's, not this milestone's. This milestone's proof
  is headless tests plus the gated builds; the live checks it owes
  (X11, Wayland, Windows, Android marks and faces) are listed under
  Done as owed, not claimed.
- **Kept-crate reshaping after the switch-over** (README "After
  the switch-over"): capture's private `linux`, input's
  `PROCESS_INPUT`, vision's primitives, the Android JNI table —
  none of it here. Where this milestone touches a kept crate it is
  only through `sqyre-next-adapters` (additive, I24).
- **Any change to the frozen old tree**, including the old
  `sqyre-overlay`, `sqyre-capture` marks, and the old sandbox
  source. The old hosts keep running the shipped app until the
  switch-over; a bug fixed there adds an Example Map example this
  crate must then pass (the frozen-tree rule).
- **The Data Editor's relocate editor mode as a screen** — the map
  puts it out of scope (`overlay-buttons.md`); commit 9 wires only
  the mode flag from existing tab/selection state (Decision 8), no
  new editor chrome. The hosts' relocate mechanics (drag keeps the
  grab point, release saves only if moved, cancel restores) are
  copied host behaviour and are in.
- **A new sandbox binary** — Decision 2: `make overlay-sandbox`
  keeps building the old crate's bin from the frozen tree until
  the switch-over deletes it; this crate ships no bin.
- **Right-click context menu on Wayland and the hotkey chooser on
  Windows** — the consolidation doc's follow-up, out of scope in
  the map. The chooser that exists (X11 native; the app-side
  surface `next-app` commit 6 built) keeps its current split.
- **Updating, the converter, merge-on-rename, extra sort keys** —
  README Deferred, unchanged.

## Done

`next-overlay` is done when the commits above are in (2a–2c landed
or proven already-satisfied by copied tests, per Decision 1), each
one gated, and the README's `next-overlay` section describes only
what exists. Report to the owner:

- the commits, including the 2a–2c inventory result (which phases
  were already satisfied by the copy and which landed as commits)
- the test count from `make test`, and which gates ran on which
  commits (windows-target check for 2/2a–2c/4/6, `make
  android-check` for 8) — or an explicit statement of any gate not
  run and why
- the coverage floors: `sqyre-next-overlay`'s entries per file at
  measured − 2, none lowered; the platform-loop numbers named as
  the live-only remainder they are
- the map citations landed per map (`overlay-buttons.md`,
  `desktop-marks.md`, `action-logs.md`, `recording-input.md`), and
  any rule whose example is still owed
- the live checks owed at the parity gate, by hand: marks surface
  (search-area outline, point markers, click flash) on X11,
  Wayland and Windows; overlay faces at 24-bit depth on X11
  without a compositor; the Android `next` flavor end to end —
  stated as owed, never claimed
- any question you had to ask, and its answer

## Decisions from the owner questions (2026-12-14)

Each answer records what the owner chose where it differed from
the lean the evidence supported, and where the plan changed to
match. The evidence for each question is the inventory in
"Before you start" above; the maps are amended in the commits
that change behaviour (gate rule in commit 5, hub citations in
commit 7), per the maps' own rules.

1. **Host consolidation finishes first** — against the lean.
   Commits 2a–2c run before any reshaping or wiring: one
   `reconcile_specs` loop, one press/release click path (release
   fires, press elsewhere cancels), one tooltip/menu layout, on
   every desktop host. Where the copied tree already satisfies a
   phase (the copied `FakeHost` suites are the measure), no commit
   is created for it and the report names the proving test.
2. **The sandbox stays the old crate's until the switch-over** —
   against the lean. No sandbox commit (section 10):
   `make overlay-sandbox` keeps building the frozen tree's bin,
   this crate declares the `sandbox` feature but ships no bin.
3. **Android ownership: the hybrid split** — the lean, confirmed
   (commit 8). This crate owns the Android host logic; window
   calls go through a new adapters surface over the kept
   `sqyre-android` bridge (I24 stands, no exception); taps, moves
   and context picks arrive as constructor closures wired to real
   `ShellEvents` methods (move/context added in commit 8/9).
4. **The gate is simplified** — against the lean. Commit 5 drops
   the anti-stuck hold, stale-retry lane, needs-fresh re-arm,
   last-foreign tracking and resume-clears: interval polls only,
   current-window eligibility, `FrameToken` reuse, found-map
   cleared on pause, immediate found/not-found. Position and
   search-area resolution stays app-resolved into the snapshot
   (commit 3), the one placement implementation. The behaviour
   change from the shipped app is stated in commit 5 and its map
   rule lands there.
5. **Marks/grab/click-flash: the adapters seam** — the lean,
   confirmed (commit 6). The kept capture windows stay in
   `sqyre-capture` behind a new adapters surface; this crate
   copies the OS-neutral policy, geometry and workers, HUD
   included.
6. **Hub seeding is included** — the lean, confirmed (commit 7):
   the one narrow persist seam (reserved-name creation + repair
   through the commit door) lands here, closing the blocker
   `seed.rs` recorded.
7. **Constructor seams: the lean bundle** — confirmed. Plain wake
   and stop-reraiser closures by constructor (hosts store no
   `egui::Context`; a `Jobs::wake` seam in `sqyre-next-ui` if the
   app needs one), one app-owned run-session slot for the mark,
   and the brand-S geometry moving to `sqyre-next-theme` as data
   consumed by both painters (commit 4 switches `sqyre-next-ui`
   to it in the same commit).
8. **Relocate entry point: the mode flag only** — the lean,
   confirmed (commit 9): relocate while the Overlay Buttons tab
   is active and a button is selected; moves commit through the
   library door; no new editor chrome this milestone.
