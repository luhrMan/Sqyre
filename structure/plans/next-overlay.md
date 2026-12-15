# Plan: `next-overlay`

This plan builds the `next-overlay` milestone
([`../README.md`](../README.md), section `next-overlay`). It is written
for an implementer working without the conversation that made it.
Decisions marked *(owner, date)* are settled in the README or the
plans it cites; the questions at the end are not, and implementation
does not start until the owner answers them. The commits below are
written to this plan's leans where a question is open; each such
commit says so, and is amended when the answer lands.

**Status: draft for the owner (2026-12-14).** `next-app` is complete
(commits 1a–8b, tip `6b6d78a0`), so the app this crate wires into
exists; the README's `next-overlay` **After** line is amended by the
plan change that accompanies this file to say so. Nothing here is
implemented.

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
launching through `ShellEvents` (`next-app` commit 8a) while the
Android host's own slots are decided (Question 3); and any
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
  placeholder (owner, 2026-12-14, `next-app` decision 8) — Question 3
  decides whether this milestone adds real ones. The running mark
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
  `next-overlay`" — the paint seam is Question 7.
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
  headless, its live hand-checks still owed; Question 1 decides how
  much of the rest this milestone finishes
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
    Question 4)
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
  commit touching Android-reached code. `make overlay-sandbox` for
  the sandbox commit. Report which gates ran, and say plainly when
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
  backed candidates are already visible and are Questions below,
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
  context picks drain as values on the app's next frame (Question 7
  is how the frame is woken).

## Owner decisions (do not re-ask)

1. **The crate's shape** (README `next-overlay`, owner): a copy of
   today's overlay platform modules, then reshaped — it takes
   `CaptureSession` and `OverlayDetection` by constructor, depends
   on the theme, never names a `sqyre-next-ui` type
   (`make overlay-sandbox` is the README's parenthetical proof), and
   its running mark reads the run session (S8's fix on the overlay
   side; the app side landed in `next-app` 7b).
2. **One template search** (I8; `next-run` commits 4–5, README
   `next-run` step 5): the executor, Match Check and **the overlay
   gate** reach `sqyre_vision::search` through the `TemplateSearch`
   port, which `sqyre-next-adapters` implements. The gate's old
   hand-composed capture+vision match (`gate_match.rs`) does not
   carry over as code; its behaviour (fresh/stale, anti-stuck) is
   Question 4.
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
   or are named as the exception Question 7 asks about.
6. **Android slots already landed stay landed** (owner, 2026-12-14;
   `next-app` decision 8): stop, continue, overlay-run and
   document-pick slots exist as `ShellEvents` values. This milestone
   creates no placeholder slot for a handler it does not use; if
   Question 3 answers "the overlay owns the Android host", the
   click/move/context slots are created in that commit, wired to
   real values, alongside any `ShellEvents` methods they need.
7. **The switch-over is not this milestone.** Deleting the old
   crates, handing kept crates their adapter code, reshaping the
   kept crates onto the new ports, renaming `sqyre-next-*`, and the
   parity gate's live checks (X11/Wayland/Windows/Android by hand,
   marks surface included) are the switch-over's
   (`structure/README.md`). Step 2 explicitly does not cover the
   overlay button hosts — what that leaves for Question 3, the
   answer is recorded there, not assumed here.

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
  `popup_menu`, `context_menu`, `chooser_hit`). Question 1 decides
  whether the remaining consolidation phases ride along.
- **The façade** (`MacroOverlay`, renamed only if the copy forces
  it): owns the button specs built from a snapshot the app hands
  it, the focus poller, the hub fan, relocate/context/chooser
  drains, and one `SpanCounter` whose hide/show its hosts honour.
  It takes `CaptureSession` and `OverlayDetection` **by
  constructor** — concrete ports values, never globals it installs
  (decision 3) — plus the theme, the overlay settings snapshot
  (`press_stops_run`, `buttons_in_detection`, `buttons_over_sqyre`),
  and the run-session seams of Question 7 (running-mark reader,
  stop raiser, wake). Its running mark reads the run session's
  name, not any list selection: busy, press-to-stop and the gate
  poller's pause all key off that one name (`NameKey` comparison,
  I6 — today's `eq_ignore_ascii_case` on strings does not carry
  over).
- **The gate.** The visibility poller (`ShowWhenFound` buttons):
  round-robin scheduling on a background thread, one capture +
  one `TemplateSearch` per look through the ports, the found-map
  the hosts map/unmap from without waiting for a frame. Question 4
  decides which of today's stale/anti-stuck/focus rules survive
  translation unchanged.
- **Marks and click flash.** `SelectionOutline` (four gold edges),
  `PointMarkerOverlay` (one gold square per point) over a
  `MarkSurface` pool, and the click-flash worker behind
  `SharedClickFx`'s listener — the parity gate's "search-area
  outline, point markers, click flash" surface, and the paint
  behind the Logs window's pinned find. Question 5 decides whose
  platform windows these are (copied here, or the kept capture
  surfaces behind an adapters seam).
- **The recording host.** The selection grab / frozen cover that
  owns the pointer while screen-click capture is armed, feeding
  the new bridges' `ScreenClick` values, plus the coords HUD while
  the main window is hidden. Same Question 5 seam.
- **Android (Question 3).** Either this crate's own host module
  (copied `android.rs` + `button_visibility.rs`, window calls
  through an adapters seam, taps to `ShellEvents` values) or no
  Android code here at all, with this crate owning only the
  OS-neutral spec/visibility logic the adapters or app consume.

## Commits

In the order below, one concern each. A commit marked *(Question N)*
is written to that question's lean; amend it to the owner's answer
before implementing it, and record the answer in the Questions
section (the `next-ui`/`next-app` precedent).

### 1. `next-overlay: the crate stands, host logic copied headless`

Create `sqyre-next-overlay` with its locks, and copy the OS-neutral
overlay logic (no platform windows yet): `host_common`,
`host_core`, `host_press`, `hub_dismiss`, `hub_fan`, `hub_layout`,
`os_popup`, `popup_menu`, `context_menu`, `chooser_hit`,
`pending_wake`, `focus_gate`, `button_visibility`, the gate
poller's pure tracker (`GateVisTracker`, scheduling helpers), the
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
neither yet — `sandbox` gains its bin in commit 10); and an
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
and answer exactly as copied, driven only by the sandbox or tests
until commit 9 wires the app.

Gate: standard + `make windows` + the windows-target cargo check
for this crate. Coverage floors for the copied platform files at
measured − 2 (expected low; reported, not hidden).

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
  closures, ack-and-wait semantics preserved (Question 4 may
  change the freshness half of this; the nesting never changes);
- the running mark as a reader value over the run session
  (Question 7's lean: a shared `Arc<Mutex<Option<EntityName<kind::Macro>>>>`
  the app updates on launch/finish, handed by constructor), so
  busy/press-to-stop/gate-pause read the session's macro and
  **never a list selection** — `overlay-buttons.md`: "The running
  mark follows the macro that started the run; selecting another
  macro in the list does not move or clear it";
- the stop raiser and the wake as plain closure values (Question 7),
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
  context-action types over typed ids. How positions in the
  snapshot are resolved is Question 4's second half; the lean
  there (the app resolves, on commit/settings change, never per
  frame here) is what this signature assumes.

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
paint change … repaints the button"). The brand-S coverage and the
app-icon raster source are Question 7's second half; the lean
there decides whether this commit copies the painter from the old
`sqyre-ui` brand module into this crate, takes geometry from the
theme, or both — no third copy is created silently beside
`sqyre-next-ui`'s spinner geometry.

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
Scheduling below the search — per-button interval, round-robin,
stale retry, anti-stuck hold, pause-while-a-macro-runs with
resume-clears-hits, focus eligibility — is Question 4; the lean
there preserves the copied state machine translated to ports
values (`FrameToken` equality for freshness, `WindowInfo` fields
for the window classifiers, the run-session reader for pause), and
its copied tests are the carry-over proof.

Gate: standard; `make bench` before/after recorded in the commit
message with the gate tick not grown (the `next-run` commit 4
rule, applied to the poller's search). Map duty: no new rule —
`search-detection.md` is the executor's map; if any gate rule
changes behaviour, `overlay-buttons.md` gains the rule and its
test here, in the same commit.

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
  the grab/frozen-cover and platform mark windows are Question
  5's seam — the lean there is an adapters surface over the kept
  capture windows, added here with its rows, so this crate copies
  the policy and the kept crate keeps its windows until the
  switch-over reshapes capture. The coords HUD while the main
  window is hidden is included or split off per that answer.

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

*(Question 6 — if the owner defers hub seeding past this milestone,
this commit is skipped and commit 9 wires buttons without a hub;
the Data Editor's hub row then simply does not exist yet, as
`seed.rs` already records.)*

Gate: standard. Map duty: the hub's creation/disable rules above
gain their citations here if they have none.

### 8. `next-overlay: Android buttons run through the shell's slots` *(Question 3)*

Written to the lean in Question 3: this crate owns the Android
host's logic (copied `android.rs` reconcile + `button_visibility`
rules — foreground-package gating, gate map, editor pinning,
clamp-to-display — reshaped onto ports `WindowInfo`/`WindowBinding`
matching and the run-session reader for busy/press-to-stop), while
the window calls themselves (`upsert`/`remove`/`clear`, display
size, fresh-frame wait) go through a new `sqyre-next-adapters`
surface over the kept `sqyre-android` bridge, and taps/moves/context
arrive as constructor closure values the app wires to real
`ShellEvents` methods (overlay-run and stop already exist; move and
context methods are added to `ShellEvents` in this commit if the
answer needs them — values with tests, never placeholders). The
omit/fresh-frame behaviour Question 4 settles for desktop applies
here through the same span counter.

Gate: standard + `make android-check`. Map duty:
`overlay-buttons.md` keeps Android out of scope; `docs/ANDROID.md`'s
**Overlay buttons** section is amended in this commit if ownership
wording changes ("owned by `SqyreAccessibilityService`" stays true
either way — the Kotlin service still creates the windows).

*(If Question 3 answers "adapters/app owns the Android host", this
commit shrinks to the adapters surface plus copies of the pure
visibility logic where the answer puts them, and this crate gains
no `android` module.)*

### 9. `next-overlay: the app drives the overlay from one snapshot`

Wiring (I9, I15's app side; the app half of README `next-overlay`):
`SqyreApp` builds the overlay once at startup from the same values
`Services` is built from — theme, `CaptureSession`
(`OsCapture`), the run-session slot, stop/wake closures over the
bridges/Jobs (Question 7), settings — and:

- hands the overlay's one `SpanCounter` to **both** service
  builders (`build_ui_services` and `build_run_services` in
  `services.rs` lose their per-build no-op counters;
  `set_buttons_in_detection` is pushed on settings change, through
  the settled-settings path `next-app` commit 1a built, never per
  frame);
- syncs the overlay from the derived snapshot rebuilt on commit
  (enabled buttons per program with resolved positions per
  Question 4's lean, hub satellites once commit 7 lands, relocate
  while the Data Editor's Overlay Buttons tab is the active editor
  — Question 8), and drains its queues each frame: a click launches
  through the one launch path as `Launch::Overlay` (the same error
  as every other origin for a macro that cannot run, I4); a move
  commits the button's new x/y as one undo step through the
  library door (I1); a context pick disables the button through a
  commit or opens Settings → Overlay;
- while screen-click capture is armed (`recording-input.md`),
  clears the buttons and snaps the fan shut for that frame, as the
  old shell did.

Android wiring for commit 8's closures rides here if Question 3's
lean needs app methods; desktop-first is the order (the parity
gate's Android check stays a switch-over gate).

Gate: standard (+ `make android-check` if the Android closures
land here). Lands/enforces: the app-side tests that a click queue
drained on a frame launches through the one path (fake run kit),
that a settings change reaches `set_buttons_in_detection` exactly
once, and that no frame without a commit rebuilds the overlay
snapshot (the Android-kit generation pattern, `next-app` 8a).
`sqyre-next-app`'s coverage floor is kept, never lowered; new app
files get measured − 2.

### 10. `next-overlay: the sandbox builds the new overlay alone` *(Question 2)*

Written to the lean in Question 2: port `bin/overlay_sandbox.rs`
behind this crate's `sandbox` feature (renamed only if the port
forces it), driven by constructor fakes (no capture, no run
session, scripted clicks) instead of the old `MacroOverlay::new()`
+ `sqyre_ui` fonts, and point `make overlay-sandbox` at
`-p sqyre-next-overlay --features sandbox` in the same commit. The
old sandbox binary remains buildable from the frozen tree by
cargo path until the switch-over deletes it; `bin/` holds one
`overlay_sandbox` output and it is the new crate's from this
commit on.

Gate: `make overlay-sandbox` builds; standard gate.

### 11. Consolidation, only where a map rule is still violated *(Question 1)*

Written to the lean in Question 1: the hosts were copied as they
stand (already sharing `HostHandle`/`HostCore`/`host_press` after
the old tree's Phase I work). This step is not a port of
`overlay-host-consolidation.md` Phases A–H by rote; it is one
commit per remaining drift the maps already rule on, each with its
headless test cited from `overlay-buttons.md`: press/release
everywhere (release fires the press-time decision; press elsewhere
cancels), satellites placed against the current hub whatever the
spec order, every paint change repainting (commit 4 may already
close this), tooltip on the centre monitor refreshing with text
and UI scale, hub fan arming outside-dismiss on every backend,
one busy/running classification. Measured at implementation time
against the copied `FakeHost` suites; a phase whose behaviour
already matches its rule produces no commit, and the README's
**Not covered** note on the hosts is amended only when the owner
says the consolidation is done, not before.

Gate: standard (+ windows-target check for host commits).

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
  hosts; Question 3 records what that means for Android), deleting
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
  puts it out of scope (`overlay-buttons.md`); Question 8 decides
  whether the mode flag wiring (commit 9) is this milestone's or a
  later screen's. The hosts' relocate mechanics (drag keeps the
  grab point, release saves only if moved, cancel restores) are
  copied host behaviour either way and are in.
- **Right-click context menu on Wayland and the hotkey chooser on
  Windows** — the consolidation doc's follow-up, out of scope in
  the map. The chooser that exists (X11 native; the app-side
  surface `next-app` commit 6 built) keeps its current split.
- **Updating, the converter, merge-on-rename, extra sort keys** —
  README Deferred, unchanged.

## Done

`next-overlay` is done when the commits above are in (each
conditional commit either landed as amended by its Question's
answer, or was skipped on the owner's recorded decision), each one
gated, and the README's `next-overlay` section describes only what
exists. Report to the owner:

- the commits, including which conditional commits (7, 8, 10, 11)
  landed and under which answers
- the test count from `make test`, and which gates ran on which
  commits (windows-target check for 2/4/6/11, `make android-check`
  for 8, `make overlay-sandbox` for 10) — or an explicit statement
  of any gate not run and why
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

## Questions for the owner

Evidence first, lean second; nothing below is decided by this plan.
Answering a question amends its commit (and, where it settles
wording, the README's `next-overlay` section) in the same change,
per the `next-ui`/`next-app` precedent.

1. **Host consolidation scope.** `docs/plans/overlay-host-consolidation.md`
   lists the drifts (X11/Windows fire on press, Wayland on release;
   Wayland never arms outside-dismiss; Windows repaint gaps; tooltip
   monitor/refresh; satellite ordering; per-host busy computation;
   shutdown joins) and phases A–H to unify the hosts, with Phase I
   (marks) done in the kept capture crate. Today's tree already
   shares `HostHandle`, `HostCore` and `host_press` across hosts, so
   some of that work landed before the freeze; how much remains is
   measurable only against the copied `FakeHost` suites.
   *Lean:* copy the hosts as they stand (commits 1–2), reshape only
   the seams (3–6), and let commit 11 close only the drifts a map
   rule already forbids, one commit per drift with its test —
   finishing the consolidation as a behaviour sweep, not as a
   prerequisite rewrite. *Alternative:* finish Phases C–H inside
   this milestone before wiring (bigger, later, but one host
   implementation to reason about at the switch-over, where step 2
   does not cover these hosts).

2. **The sandbox binary's fate.** `make overlay-sandbox` builds
   `crates/sqyre-overlay`'s `bin/overlay_sandbox.rs` (104 lines,
   eframe over the native host) so overlay work iterates without
   building `sqyre-app`; the README names it as this crate's proof
   (`make overlay-sandbox`), and the skeleton already allows a
   `sandbox` feature on new crates. *Lean:* port it in commit 10
   behind that feature, driven by constructor fakes, and repoint
   the make target — it is the fastest live check the hosts get
   before the app wiring, and deleting it loses that loop.
   *Alternatives:* delete the target outright (the app is the only
   harness), or leave the old binary building from the frozen tree
   until the switch-over (two sandboxes, one of them frozen).

3. **Android overlay ownership.** The Android host today is Rust in
   `sqyre-overlay` (`android.rs`, 455 lines + `button_visibility.rs`):
   its own thread upserts accessibility windows through the kept
   `sqyre-android` bridge, installs click/move/context handlers
   into that crate's globals, applies focus and image gates because
   the activity stops drawing, and taps reach `request_overlay_run`
   directly. In the new tree, `ShellEvents` (8a) already owns
   stop/continue/overlay-run/document-pick as app values and
   launches taps through the Android kit — but it has **no**
   click/move/context slots, by decision 8's no-placeholders rule.
   `overlay-buttons.md` scopes Android out ("own host"), `docs/ANDROID.md`
   keeps the Kotlin `SqyreAccessibilityService` as window owner, and
   README switch-over step 2 (kept crates take their adapter code)
   explicitly does not cover the overlay button hosts — so no later
   milestone is assigned this host by default.
   *Lean:* hybrid — this crate owns the host logic (specs,
   visibility/focus/gate rules, reconcile, paint), the window calls
   go through a new adapters surface over the kept bridge (I24: only
   adapters names `sqyre-android`), and taps/moves/context arrive as
   constructor closures the app wires to `ShellEvents` (adding real
   move/context methods there in commit 8). At the switch-over the
   crate becomes `sqyre-overlay` and the adapters surface is deleted
   when `sqyre-android` is reshaped onto the new ports — the one host
   step 2 not covering, done here instead. *Alternatives:* the host
   lives in adapters/`sqyre-next-app/src/android/` wholesale (this
   crate stays desktop-only; the logic splits across two owners), or
   this crate names the kept bridge directly (breaks I24 — would
   need a named exception, which the rules say to stop and ask about
   rather than assume).

4. **Gate behaviour changes.** The poller (`gate_poll.rs`, 946 lines)
   carries hard-won behaviour: per-button intervals with round-robin
   fairness, 50 ms stale retry, a 15–60 s anti-stuck hold so portal
   HUDs don't flicker, pause-while-a-macro-runs with resume clearing
   stale hits, focus eligibility that keeps polling through
   no-window/fullscreen blips via a last-foreign window, and a
   capture that never forces a fresh grab (to avoid stealing game
   focus) but reports whether the frame advanced. The new ports
   change the vocabulary underneath it: freshness is a `FrameToken`
   comparison, `Freshness::Latest` is the quiet capture, window
   matching is `WindowBinding::matches` (I7) with no
   our-process/transient classifiers, and search areas resolve
   through the executor's `pub(crate)` placement code this crate
   cannot name (I10). *Lean:* preserve the state machine exactly,
   translated piece by piece (token equality for fresh, the
   classifiers re-derived as pure predicates over `WindowInfo`, the
   search area and button positions resolved by the app into the
   snapshot on commit/settings change — the Android-kit pattern —
   so placement logic exists once, in the executor/app), and change
   only the search composition to the one `TemplateSearch`. *Alternatives:*
   simplify the gate to the span counter's semantics (hidden while
   any detection span is held, polled only in the foreground), or
   let this crate resolve coordinates itself by copying the
   executor's placement (a second placement implementation).

5. **Marks, grab and click-flash ownership.** The platform mark
   windows live today in the **kept** `sqyre-capture` (`MarkSurface`
   pool: X11, layer-shell, Win32; `outline_geometry` pure logic;
   `ClickFxHost` worker), while the policy (`SelectionOutline`,
   `PointMarkerOverlay`, `RecordingOverlay`'s grab/frozen-cover/HUD)
   lives in `sqyre-overlay`/`sqyre-app`. `next-run`/`next-ui` assign
   "marks surface hosts, grabs and click-effect hosts" here, and
   the Logs window already defers its desktop outline to this
   crate — but the kept windows are reachable only through adapters
   (I24), and capture's reshaping is a post-switch-over milestone.
   *Lean:* adapters gains the marks/grab surface over the kept
   capture windows in commit 6 (a `MarkSurface` pool value plus the
   grab/frozen-cover handles the recording host polls), this crate
   copies the OS-neutral policy, geometry and workers, and at the
   switch-over the surface moves with capture's reshape. The
   recording coords HUD (an egui viewport in old `sqyre-ui`) is
   included in commit 6 on the same terms. *Alternative:* copy the
   platform mark windows into this crate now (duplicating kept-crate
   window code the switch-over then deletes twice), or leave marks
   with capture entirely and give the app a marks port this crate
   does not implement (contradicts the `next-ui` assignment and the
   Logs window's deferral).

6. **Hub seeding in this milestone?** `seed.rs` records that the
   Quick Access Hub cannot be created today: a button is named
   after its macro and no macro may hold the reserved hub name, so
   `Op::create::<OverlayButton>` refuses it — "That needs a persist
   change and lands with the overlay." Old persist seeded and
   repaired the hub inside `ensure_general_program`.
   *Lean:* yes — commit 7, the one narrow persist seam (reserved-name
   creation + load-time repair through the commit door, negative
   test for every other name), because without it commit 9 wires a
   hub-less overlay and the fan — half of `overlay-buttons.md` —
   has no button to fan from in the new tree. *Alternative:* defer
   the hub (and the fan) past the switch-over, leaving commit 9 to
   plain buttons; the Data Editor's hub row then stays absent, as
   it is today.

7. **Constructor seams: wake, stop, run session, brand paint.** Four
   small seams decide whether "never names a `sqyre-next-ui` type"
   is literal:
   (a) *Wake.* Host threads today hold an `egui::Context` and call
   `request_repaint` (clicks, gate flips, focus changes, recording
   poller). The app names no egui type and cannot hand one over;
   `Jobs`' waker is `pub(crate)` to the ui crate. *Lean:* the
   constructor takes a plain wake closure (`Arc<dyn Fn() + Send +
   Sync>`); the app supplies one built on `Jobs` (a one-method
   `Jobs::wake` seam in `sqyre-next-ui`, or the closure built in
   `next-app` if `Jobs` grows it) — hosts store the closure, never
   a `Context`, and a bare repaint is never relied on where
   `Repaint::Tick` semantics are needed (the idle-window drop
   `next-ui` commit 4a fixed).
   (b) *Stop.* Press-to-stop today calls the old `StopFlag` on the
   host thread. *Lean:* a stop-raiser closure by constructor (the
   app's bridges `StopFlag::raise`, or `ShellEvents::request_stop`
   on Android) — value in, no bridges edge.
   (c) *Run session.* *Lean:* one shared slot
   (`Arc<Mutex<Option<EntityName<kind::Macro>>>>`) the app updates
   on every launch/finish (desktop jobs and adopted overlay runs
   alike, beside the mark it already keeps) and hands to the
   constructor once; busy/press-to-stop/pause read it. No per-frame
   setter, no selection input.
   (d) *Brand paint.* `raster.rs` draws the busy spinner and the hub
   shield from old `sqyre-ui` (`brand_s` stroke geometry,
   `app_icon_rgba` shield SVG), while `sqyre-next-ui` now has its
   own `pub(super)` copy of the S geometry for the egui spinner and
   says the shared native coverage "arrives with `next-overlay`".
   *Lean:* the geometry/masks move to `sqyre-next-theme` as data
   (it is look, not egui), `sqyre-next-ui` consumes them from there
   in a named seam commit, and this crate rasterizes from the same
   source — one owner for the S, two painters (egui shapes here,
   CPU coverage there) is fine, two geometries is not.
   *Alternatives:* this crate copies the painter wholesale from old
   `sqyre-ui` (duplicating the geometry a second time in the new
   tree), or the theme seam is refused and the hub shield/spinner
   paint is deferred (hub face goes blank — a visible behaviour
   cut the maps do not sanction).

8. **Relocate entry point.** Host relocate mechanics are copied
   behaviour and in scope either way (drag keeps the grab point;
   release saves only a moved button; cancel restores; a dragged
   button keeps its live position under new specs —
   `overlay-buttons.md`). What is not built in the new tree is the
   editor mode that turns it on: the old shell enabled relocate
   while the Overlay editor was open, and the new Data Editor's
   Overlay Buttons tab (commit 5) has no such mode; the map lists
   the relocate editor mode out of scope. *Lean:* commit 9 wires
   the mode flag from existing state only — relocate while the
   Overlay Buttons tab is active and a button is selected there
   (the old "callers filter to that program" contract) — and moves
   commit through the library door; no new editor chrome. *Alternative:*
   defer the mode itself (hosts copy the mechanics, the app never
   enables them this milestone, buttons are placed by x/y fields
   only until a later screen lands).

