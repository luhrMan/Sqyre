# Plan: `next-run`

This plan builds the `next-run` milestone ([`../README.md`](../README.md),
section `next-run`). It is written for an implementer working without the
conversation that made it. A decision marked **owner** is the owner's
(2026-12-12). A decision marked **Q** is a question for the owner's review
of this plan, and a recommended answer is given with it. A Q is blocking:
do not start the commit that needs it until it is answered and this file
says the answer. When something does not fit this plan, **stop and ask
the owner** (root [`AGENTS.md`](../../AGENTS.md): no silent exceptions, no
guessing at consequential choices).

Work only in the new tree, `crates/next/sqyre-next-*`. The one exception
is commit 5, which adds API to the kept `sqyre-vision` crate, plus the
additive hotkeys tap in Q2. The old tree (`crates/sqyre-*` minus the kept
crates) is frozen: read it as a reference, but never change it and never
depend on it.

## Before you start

Read these files first:

- [`AGENTS.md`](../../AGENTS.md) and [`crates/AGENTS.md`](../../crates/AGENTS.md): errors, logging, clippy, `#[cfg]` and git rules
- `.agents/skills/verify-new-code`, `.agents/skills/testing`, `.agents/skills/cross-platform`, `.agents/skills/crate-boundaries` and `.agents/skills/search-timing-consistency`
- the runtime Example Maps, which are the source of truth for behavior:
  [`global-keys.md`](../../docs/examples/runtime/global-keys.md),
  [`playback-input.md`](../../docs/examples/runtime/playback-input.md),
  [`search-detection.md`](../../docs/examples/runtime/search-detection.md),
  [`waiting-actions.md`](../../docs/examples/runtime/waiting-actions.md)
- the new code you build on:
  - `sqyre-next-validate/src/runnable.rs`: `RunnableMacro`
  - `sqyre-next-domain/src/run_options.rs`: `RunOptions`
  - `sqyre-next-domain/src/action/model.rs`: `ActionKind`, one variant per action
  - `sqyre-next-domain/src/keys.rs` and `native_keys.rs`: `Key` and the native tables
  - `sqyre-next-persist/src/library.rs`: `Library::runnable`, `MacroCheck`
  - `sqyre-next-app/tests/architecture.rs`: `NEXT_CRATE_LAYER_EDGES`
- old-tree reference only:
  - `crates/sqyre-ports/src/`: the traits this milestone replaces
  - `crates/sqyre-executor/src/`: the run, its actions and the search (`search/`)
  - `crates/sqyre-hotkeys/src/`: the router and the pure bridges
  - `crates/sqyre-app/src/app/run/mod.rs`: the two `RunKit` sites
  - `crates/sqyre-app/src/native/match_engine.rs` and `src/overlay/gate_match.rs`: the other two search orchestrations

## Rules for every commit

These are the rules of [`next-library-7-8.md`](next-library-7-8.md), and
they still apply:

- **Gate.** `make fmt && make check && make test` must pass on the tip, run through `ctx_execute`. Add `make windows` for a commit that touches `#[cfg(windows)]` code and `make android-check` for one that touches Android code.
- **Coverage.** Never lower a floor. Add a floor for each new file the README names, set to the measured value minus 2 points.
- **Git.** Author and committer are the repo owner, with no AI attribution. Subjects read `next-run: <what is now true>`.
- **Errors.** Use `thiserror` enums and keep each cause with `#[source]`. No `String` payloads (I12): a message is a `&'static str`, and a name is the typed name.
- **No globals (I9).** No `static` holding a `dyn`, no `install_*`, no `OnceLock` service. Services arrive as values. Plain-data statics (the diag log dir) are allowed, as the `next-skeleton` test already says.
- **Locks arrive with the code.** Each new crate's row in `NEXT_CRATE_LAYER_EDGES`, its `cargo deny` wrappers row, `#![forbid(unsafe_code)]` and the `crates/next/clippy.toml` bans are in the commit that creates the crate.
- **Tests** are headless: no display, portal or `/dev/input`. Unit tests go in `src/<module>/tests.rs`. Each rule you add to a map, or first make true in the new tree, gets an example line citing its test as `Test: <path>::<fn>`.
- **One idea per commit.** Gate each commit before you start the next.

## Owner decisions (do not re-ask)

1. **Search goes through a port.** `sqyre-next-ports` has a search trait.
   `sqyre-next-adapters` implements it over the new
   `sqyre_vision::search`. The executor never names vision, so I24 has no
   exception. At the switch-over vision implements the port itself, as
   every kept crate does.
2. **Bridges are written fresh.** The pure hotkeys modules use the old
   `sqyre_domain::Key`, so a verbatim copy would not build (rewrite rule
   1). The old hotkeys code is a reference only. The README's "copied from
   hotkeys" is corrected in the commit that adds this plan.
3. **Plan first.** No code is written until the owner has reviewed this
   file.

## Questions for the owner's review

**Q1. Where does a run read macros and programs?** The executor does not
depend on persist (README target: executor sits on ports, bridges and
vision). *Recommended:* `sqyre-next-ports` defines `MacroLookup` (README
step 3) and a read-only `RunCatalog`: programs' points, search areas and
atlases, and items with their variant files. Both are traits over the new
domain's own types. `sqyre-next-app` implements them over a `Library`
snapshot in `next-app`. Until then, the executor's tests use
`test-support` fakes in ports. Persist makes the one path function a run
needs public (`Library::variant_files(item) -> impl Iterator<Item =
PathBuf>`, built from `files.rs`). *Alternative:* the executor depends on
persist and reads `Library` directly. That adds an edge the README target
does not have.

**Q2. How do the OS hooks reach the new bridges?** The kept
`sqyre-hotkeys` sends its OS events into its own router and old bridges,
which use the old `Key`. *Recommended:* add API to the kept crate:
`OsHotkeys::tap(on_event: Arc<dyn Fn(HookEvent) + Send + Sync>)`, which
makes the router's `HookEvent` public (key down/up, button down/up,
motion, each in old types). The adapter maps each event to the new `Key`
and gives it to `sqyre_next_bridges::Router`. The old router stays as it
is for the old tree, and the new router is the one the maps describe
("one router decides"). *Alternative:* the adapter reads the old bridges'
outputs. That keeps the old router's decisions, so the new bridges would
only be a copy.

**Q3. Run-log and feedback types.** These are `ActionLogger`, highlights,
click effects and the runtime-variables sink. *Recommended:* they go into
ports now, because the executor emits them. The views that read them come
in `next-ui`. *Alternative:* the executor owns them. Then `next-ui` would
depend on the executor.

**Q4. A diag façade for the new tree.** `AGENTS.md` says diag goes through
the ports façade. *Recommended:* `sqyre_next_ports::diag`, ported fresh
from `sqyre_ports::diag`, so new-tree code never names the old one. Its
statics are plain data.

**Q5. Commit split.** *Recommended:* commits 1 to 8 below, plus 9 if anything is left over. The old
executor is about 11,000 lines, so its actions land in four commits by
family. *Alternative:* fewer, larger commits.

## Commits

### 1. `next-run: a run's services are ports, one surface per OS`

Create `sqyre-next-ports`. Its layer edges are `sqyre-next-validate` and
`sqyre-next-domain`, plus `image` from the workspace for the RGBA type
only, if it is needed. Check `cargo deny`.

- **Values.** `DesktopRect`, `MonitorSlot`, `ImageBuf` (owned RGB, with
  width, height and bytes), `RgbCapture`, `FrameToken` (a newtype for the
  old `u64` frame identity), `ProcessIcon` and `WindowInfo`.
- **Errors.** `CaptureError`, `InputError`, `FocusError`, `SearchError`,
  `OcrError`, `PromptError` and `LookupError` (`Missing { name }`,
  `Invalid { name, #[source] source: Arc<ValidateError> }`). Each is a
  `thiserror` enum, and none carries a `String`. Port the old
  `CaptureError::is_retryable` as a method.
- **Traits.** All are object-safe and `Send + Sync` where a run thread
  holds them:
  - `Input`: the old `AutomationBackend`, over the new `Key` and
    `MouseButton`, returning `InputError`.
  - `ScreenCapturer`: one RGB path. It keeps `capture_search_area_rgb(rect,
    fresh) -> (RgbCapture, DesktopRect, FrameToken)` and has no RGBA
    default, so the old "override this on every backend" note goes.
  - `CaptureSession`: one trait whose methods are the 19
    `CaptureStatusHooks` closures (ready, opening, dead, grants, cursor,
    monitors, picker, revoke, nudge, frame cache, suspend, frame count).
  - `OverlayDetection`: `enter() -> DetectionSpan` (a guard; nesting is
    counted by the implementation) and `set_buttons_in_detection(bool)`.
    These replace `detection_span.rs`'s statics and the omit hooks.
  - `HeldInputs`: `release_all()`. This replaces `PROCESS_INPUT`.
  - `WindowFocuser`: `list() -> Vec<WindowInfo>` and `activate(&WindowInfo)`
    only (I7).
  - `MonitorLayout`.
  - `TemplateSearch` (owner decision 1): `search(&SearchInput) ->
    Result<SearchOutput, SearchError>`. `SearchInput` and `SearchOutput`
    are ports values in new-domain types. They mirror commit 5's vision
    types.
  - `Ocr`: `recognize(&ImageBuf) -> Result<OcrRecognition, OcrError>`.
  - `MacroLookup`: `get(&NameKey) -> Result<RunnableMacro, LookupError>`.
    It returns the kept value and never validates (README step 3).
  - `RunCatalog` (Q1).
  - `ContinueWaiter` and `RunPrompt`: over a `&StopSignal` (below), not
    `&AtomicBool`.
  - The Q3 feedback ports.
- **`StopSignal`.** A read-only view of the stop flag, so the run can only
  read it. The bridges own `StopFlag` (commit 3), and the executor and the
  waits read a `StopSignal`. This way ports does not depend on bridges.
- **`linux` module.** `LinuxSessionKind`, the portal remote input and the
  X11 input traits move under `sqyre_next_ports::linux` (S23). Nothing
  Linux-only sits at the root.
- **`diag`** (Q4).
- **`test-support` feature.** Fakes for every trait (a `SolidCapturer`, a
  recording `Input`, a map-backed `MacroLookup` and `RunCatalog`, a scripted
  `TemplateSearch`). Normal deps never turn it on.

**Tests:** the errors' `Display`; `DesktopRect` geometry, ported with its
tests; each fake behaves as its trait documents. Extend the `next-skeleton`
"no `static` `dyn`" test to cover ports.

### 2. `next-run: a window binding has one answer on every OS`

In ports. This fixes S7.

- `WindowBinding { process_path, window_title }` is built from the domain's
  `FocusWindow` fields. Then:
  - `WindowBinding::matches(&WindowInfo) -> bool`.
  - `pick(&[WindowInfo]) -> Option<&WindowInfo>`, ported from
    `sqyre-capture/src/window_match.rs`: the title first, then the first
    path match.
- Path comparison takes a `PathCase` value (`Sensitive` or `Insensitive`,
  where `Insensitive` also folds `\` to `/`). `PathCase::NATIVE` is the one
  `#[cfg]` const, in a `#[cfg]` module beside the shared logic, so tests run
  both cases on any OS.
- `pub fn focus(focuser: &dyn WindowFocuser, binding: &WindowBinding) ->
  Result<(), FocusError>`, which lists, picks and activates. It is the
  only way to focus a binding.

**Tests:** a table of binding × window × `PathCase`; the title preferred
over the path; nothing found gives `FocusError::NotFound`. Coverage floor
on `window_binding.rs` (README).

### 3. `next-run: hook events reach the UI through pure bridges`

Create `sqyre-next-bridges` (owner decision 2). Its edges are
`sqyre-next-ports` (for `StopSignal`) and `sqyre-next-domain`.

- **`StopFlag`**, which owns the flag and hands out a `StopSignal`.
- **`Router::route(HookEvent) -> Effects`.** `HookEvent` and `Effects`
  are new-domain values: keys, buttons and motion. Each rule in
  `global-keys.md` is one branch:
  - Esc goes to the first taker: recording, then screen click, then popup,
    then failsafe, then panic key.
  - A lone-Esc pause resumes and does not stop.
  - A stop runs before the waits, chords and recording.
  - A panic key with no Ctrl or Shift stops the run.
  - Right Ctrl is `rctrl`.
  - evdev sends no motion.
- **Bridges** for continue wait, macro chords, recording, screen click,
  popup escape and pointer latches. Also `format_chord` (the README calls
  it `format_hotkey`) and the chooser grouping from `pending.rs`.
- No threads and no OS calls. Waits block on a condvar that the test drives.

**Tests:** one per `global-keys.md` rule, each cited in the map. Also one
per `overlay-buttons.md` "Hotkey chooser" rule, the pending groups.

### 4. `next-run: the executor runs only a RunnableMacro`

Create `sqyre-next-executor`. Its edges are ports, bridges, validate and
domain. It is written fresh: the old executor runs `&mut Macro` and old
domain types.

- `pub fn run(macro_: &RunnableMacro, kit: &RunKit) -> Result<(),
  RunError>`. It takes no `&mut Macro`. The run's state (runtime variables,
  monitor-scaled coordinates, the loop stack) is the executor's
  `RunState`.
- **Run Macro.** It looks up `MacroLookup::get(&NameKey)`. Its errors are
  `RunError::NoRoot`, `Cycle { stack: Vec<EntityName<kind::Macro>> }`,
  `DepthExceeded { max: NonZeroU32 }` (from `RunOptions::run_macro_depth`)
  and `InvalidMacro { name, #[source] source }`. This fixes S3 and S18.
- **Actions in this commit:** Loop, Conditional, LoopJump, SetVariable,
  SaveVariable, Wait (timed and continue key), Prompt and RunMacro. Each
  blocking wait returns promptly on stop (`waiting-actions.md` "Every
  wait"), and cancelling a Prompt stops the run.
- **Run kit** (README step 4). `RunOptions` (domain) and `RunServices`
  (the ports values the run uses) take the place of `ExecDeps`'
  setters. `RunKit::new(options, services, macros: Arc<dyn MacroLookup>,
  catalog: Arc<dyn RunCatalog>)` is the one constructor. A `Launch`
  enum (`Hotkey`, `Toolbar`, `Overlay`, `RunMacro`) names the origin. The
  app calls `RunKit::launch(Launch, &NameKey)` in `next-app`, from both
  sites. This fixes S6 and S17.
- **Trybuild:** `tests/run/a_plain_macro_does_not_run.rs` (`run(&Macro,
  …)`, E0308), with the `.stderr` pinned.

**Tests:** the README's table test, where every `Launch` origin of an
invalid macro gives the same error and names the invalid sub-macro; a
cycle and the depth limit; a stop during each wait; the Prompt cancel. Add
a coverage floor on the file that holds `RunKit` and `run`.

### 5. `next-run: one search, in vision`

This commit is in the kept `sqyre-vision` and is additive. It changes
nothing the old tree uses.

- `pub fn search(input: SearchInput<'_>) -> Result<SearchOutput,
  SearchError>`. It composes what the three old orchestrations (the
  executor's `search/image.rs`, `native/match_engine.rs` and
  `overlay/gate_match.rs`) each compose: blur, scale, cached
  template and mask, match, and peaks. `SearchInput` has one field per
  choice those sites make. Every field is a value, with no
  "the caller blurred it" flag.
- `make bench` (`vision_hot_paths`, `template_match`) before and after.
  Record both in the commit message. The gate's tick cost must not grow
  (README).
- In the new tree, the deny row for `sqyre-match` loses
  `sqyre-next-adapters`, so only vision depends on match (I8, new tree).

**Tests:** a parity test on a fixture: `search` gives the same peaks and
scores as the old composition (`match_template_file` plus
`find_peaks_for_method`) for each method, scale and mask. Add a coverage
floor on `search.rs`.

### 6. `next-run: input actions and Focus Window`

In the executor. The actions are Move, Press, Scroll, Type and FocusWindow.
FocusWindow goes through `ports::focus` (commit 2).

- The delays follow `playback-input.md`: the global delay, then the mouse
  delay or the keyboard delay. The domain's `meta.rs` already answers which
  one applies, so the executor reads that answer.
- One Scroll turns three notches.
- When the macro ends, however it ends, `release_held_inputs` calls
  `HeldInputs::release_all`.

**Tests:** a recording `Input` fake checks the sequence and the delays for
the map's "moves, clicks, scrolls, presses a key, types and waits"
example. The citation goes beside the domain one.

### 7. `next-run: detection actions wait, retry and stop alike`

In the executor. The actions are ImageSearch, OCR, FindPixel, ForEachRow,
ForEachCell, NavigateSelect and NavigateKey. They call `TemplateSearch`,
`Ocr` and `ScreenCapturer` through ports.

- One detection loop is shared by all three searches
  (`search-detection.md`):
  - Once, Until appears and Until disappears.
  - One final search after a timeout.
  - A capture or resolve failure is a miss that is logged and retried.
  - A frame and region that have not changed reuse the last result, and
    input forces a fresh frame.
  - A blank action searches `General~Monitor 1 Center Square`.
- The limits follow `waiting-actions.md` "Detection waits": Wait seconds,
  Interval, Max iterations and the loop limit.
- `{var}` expands before refs and targets resolve.

**Tests:** one per rule of both maps, each with a scripted
`TemplateSearch` and a fake clock (no sleeps), each cited in the map.

### 8. `next-run: adapters map the kept crates onto the ports`

Create `sqyre-next-adapters`. It is the only new crate that names a kept
crate (I24). Its edges are capture, input, hotkeys, vision, update,
android (Android target only), ports and bridges. It maps each kept type to
the new one in one place (`map.rs`), with a table test for each mapping
(`Key`, `MouseButton`, `PlaneFlip`, `MatchMethod`, `DesktopRect`, errors).

The adapters, one module each:

- `OsCapturer` and `CaptureSession` over capture.
- `Input` and `HeldInputs` over input.
- `WindowFocuser` and `MonitorLayout` over capture.
- `TemplateSearch` and `Ocr` over vision.
- The OS hotkey hooks over hotkeys (Q2: this needs the additive
  `OsHotkeys::tap` in the kept crate, in this commit).
- Update.

There are no new globals. Wherever the kept crate keeps a global of its
own (`shared_capturer`), the adapter holds the handle it returns.

**Gate:** add `make windows` and `make android-check`.

**Tests:** the mapping tables; the hook tap feeding a `Router` gives the
same effects as the bridges' own tests (headless, by calling the tap
directly).

### 9. `next-run: the README describes what is built`

Update `structure/README.md` `next-run` to say what is true, which type or
test enforces it, and what moved to `next-ui` or `next-app`, in the style
of `next-library`. Keep `**Enforced by**` true: the trybuild case, the
table test, search parity, and the coverage floors on `RunnableMacro`,
`WindowBinding` and `search`. If the guidance tables changed, update
`AGENTS.md` too.

Commits 1 to 8 each update the README step they make true, as in
`next-library`. Commit 9 is only needed if something is left over. Skip it
if nothing is.

## Not in this milestone

- Implementing `MacroLookup` and `RunCatalog` over the library, and the
  two launch sites: `next-app`.
- Match Check and the overlay gate calling `TemplateSearch`: `next-ui` and
  `next-overlay`. The port and the vision function exist after this
  milestone.
- The marks surface, grabs and click-effect hosts: `next-overlay` and
  `next-ui`.
- Any change to the old executor or the old ports.

## Done

`next-run` is done when commits 1 to 8 are in, each one gated, and the
README's `next-run` section describes only what exists. Report to the
owner:

- the commits
- the test count from `make test`
- the bench numbers from commit 5
- each Q, with the answer it got
