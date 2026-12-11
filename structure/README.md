# Structure: whole-codebase review and plans

Status: planned (written 2026-12-10 on `refactor/sqyre-ui`). Scope: every
crate, the Android shell, build, CI and scripts.

This folder holds a structural review of the whole workspace and one plan per
workstream that comes out of it. It does not replace
[`docs/plans/`](../docs/plans/): those plans are the history of the last
round of structural work (`structural-duplication.md`, `entity-crud.md`,
`one-field-table.md`, `overlay-host-consolidation.md`, …). Where a finding
here is something an earlier plan meant to fix but left behind, it says so
and names the step.

## How to read this folder

1. [`architecture.md`](architecture.md): the whole system as it is (crates,
   layers, dependencies, who owns which state, the main flows, the global
   state inventory), then the target and the invariants that make it one
   cohesive design. Every plan points back to an invariant there.
2. The plans, in the order below. Each one lists its findings, the evidence
   (file and line), the decisions, the steps (one step = one commit), the
   tests, the risks and when it is done.

## Plans

| # | Plan | Findings | Why first / after |
|---|------|----------|-------------------|
| 0 | [`00-verify-branch.md`](00-verify-branch.md) | S28 (part), S6 (compile) | The branch has never run CI. Nothing else can be trusted until it builds everywhere; then it merges to `main`. |
| 1 | [`01-library-integrity.md`](01-library-integrity.md) | S1, S2, S9, S10, S11, S29 | Data loss and CRUD holes. Highest user risk. |
| 2 | [`02-run-path.md`](02-run-path.md) | S3, S6, S8, S17, S18 | One way to start, configure and validate a run. |
| 3 | [`03-identity-rules.md`](03-identity-rules.md) | S4, S7, S22, S34 | One rule for "same name", "same window", "same session". |
| 4 | [`04-detection-pipeline.md`](04-detection-pipeline.md) | S5 | Match Check, overlay gate and runs answer the same way. |
| 5 | [`05-services-and-state.md`](05-services-and-state.md) | S12, S20, S21 | Replace hidden global registries with one passed-down bundle. |
| 6 | [`06-crate-boundaries.md`](06-crate-boundaries.md) | S13, S14, S15, S23, S24, S25, S26 | Make the crate graph say what the architecture says. |
| 7 | [`07-wire-formats.md`](07-wire-formats.md) | S16 | Programs get the same typed, checked format as macros. |
| 8 | [`08-error-causes.md`](08-error-causes.md) | S19 | Mechanical sweep; do it crate by crate behind the others. |
| 9 | [`09-build-and-verification.md`](09-build-and-verification.md) | S27, S28 | Keep the structure from drifting back: fewer feature sets; each invariant checked at compile time where possible, by `cargo deny` crate rules, clippy, or a test for the rest. |
| 10 | [`10-one-crud-surface.md`](10-one-crud-surface.md) | S2, S30 | Every CRUD change through `commit`, one undo, one home per CRUD operation. Needs 01 and 03; its form surfaces move with 11. |
| 11 | [`11-ui-from-types.md`](11-ui-from-types.md) | S31, S32, S33, S35, S36, S37, S38, S39, S40 | UI from types: the whole UI is one recursion over the app's root value. Each node's type picks its widget from a closed set, depth picks its panel, its path is its identity, and every interaction is an intent the app's dispatcher applies. Spacing, sizes, colours, strokes and text come from the theme; every surface is one type of one kind; egui is a dependency only of `sqyre-ui`; the Example Maps are in two tiers. Absorbs the former plans 12 and 13. Pages land with plan 10 Phase 3. |

## Decisions (owner, 2026-12-10)

| Question | Decision | Where |
|----------|----------|-------|
| How are branches built before merging? | No CI trigger change. This branch merges to `main` once plan 00 is green on Linux, Windows and Android (revised 2026-12-10); later plans branch from `main` and land through PRs into it, which CI builds. Until that merge the owner runs CI on the branch and reports failures. | 00, 09 |
| Undo after a YAML Apply that renamed a macro | Superseded by the CRUD decision below: every change, including YAML Apply and tree edits, goes through `commit`, with one library-wide undo that reverses a rename by a rename. | 01, 10 |
| Scope of CRUD consistency | Everything through `commit`, no exceptions: actions, variables, macro meta, YAML/AI Builder, and every entity kind. | 10 |
| Where CRUD operations live | One home each (revised on 2026-12-10): Create / Add in the search row of the list it adds to; every growable list has a search row, including the macro tree and lists inside forms; Update (Save / Revert) in a floating panel of each of the left, middle and right panels, except the action edit tip, which keeps Save / Cancel in its own header; Delete / Duplicate / Rename in row menus only; Undo / Redo left of the right panel toggle. Each acts on its own panel's selection. | 10 |
| Growable lists | One `layout::List` for all of them (search row with filter, sort and Add; `ListView` rows; row menus); the list helpers it replaces are deleted. | 11 |
| Errors and warnings | One session-only `Problems` store, always shown as an icon with a tooltip: widget-local validation on its widget; a macro's problems (failed run, load error) on every reference (list row, play button, hotkey, overlay buttons, Run Macro actions); app-wide problems on one status icon in the right panel's bottom toolbar (floating bottom-right while collapsed). Warnings are dismissable; errors stay while their cause holds. A new problem pops its tooltip once from the widget it came from. Replaces `StatusLine`, `save_error` and every `StatusBanner`. | 05, 02 |
| AI and YAML Macro Builders | Two views, one of everything else: one YAML editor (the AI reply opens in the YAML builder), one suggestion source, prompt schema from the field specs, one save path (Apply), one status. | 11 |
| Shortcuts and palette | Aliases that run the same command as the button or menu item, on the focused panel's selection. | 10 |
| Saving form edits | Drafts until Save / Revert (side by side, enabled while dirty) in the floating Update panel of the panel showing the form; macro meta, Variables, the builders and Data Editor forms use the middle one; the action edit tip saves from its own header; one Save = one commit = one undo step. | 10 |
| Undo / Redo | In the top toolbar row, immediately left of the right panel toggle (Ctrl+Z / Ctrl+Shift+Z aliases); one library-wide history, cleared when the library is reloaded, imported or moved. | 10 |
| Undo of a delete that removes files | Not undoable: a commit that deletes any file (an item, mask, atlas or icon variant, or a program that owns one) says so in its confirm and clears undo and redo. | 10 |
| Adding or removing a row inside a draft | Done in the `Rows` widget itself; an edit of the draft, saved with Save. | 10, 11 |
| Where `RunnableMacro` lives | `sqyre-validate`; `sqyre-ports` gains a `validate` edge so `MacroLookup` can return it. | 02 |
| How invariants are enforced | Compile-time first: types, visibility and `cargo deny` crate rules; clippy bans next; tests only for what neither can express. Each plan step that establishes an invariant lands its check in the same commit. No code lands ahead of its plan step. | 09, all |
| Crate edges plan 06 removes (`overlay → ui`, `executor / ui → hotkeys`) | No `cargo deny` rule for `sqyre-ui` or `sqyre-hotkeys` until plan 06 removes those edges; no exception list. | 06, 09 |
| What the overlay receives from plan 05 | Ports traits (`CaptureSession`, `OverlayDetection`) at construction, and macro problems as data on `OverlayButtonSpec` (like `busy`), pushed by the app's overlay sync. Never `Services` or another `sqyre-ui` type. | 05, 06 |
| Field kinds the type cannot say | An attribute on the field (`#[field(output = Row)]`, `#[field(coord = Area)]`), checked against the type by a generated const assert. | 11 |
| Screen caps | Plain files through a persist function, not entities. | 01 |
| Name comparison | One `NameKey` for every user name (macros, variables, programs and every entity kind): the `caseless` crate's canonical caseless match (full case folding with normalization), everywhere. Revised 2026-12-10 from simple case folding on macro names only. | 03 |
| Existing duplicate names at load (same `NameKey`) | The second one makes its smallest keepable unit a broken entry (the macro, or the program that holds the entity); the user renames it. | 03 |
| Hotkey tag filters | Stay in settings. `LibraryHandle::commit` takes a required `LiveHolders` (the filters included), so no caller can leave them out; the settings owner saves `settings.yaml` when the report says they changed. | 01 |
| Name of the run tunables | `RunOptions` (limits and run switches), not `RunLimits`. | 02 |
| Hook-to-UI bridges | New `sqyre-bridges` crate. | 06 |
| Overlay's theme dependency | New `sqyre-theme` crate: the look as plain data, no egui. | 06 |
| Field spec declaration | Derived from the type: `#[derive(Fields)]` in a new `sqyre-fields-derive` proc-macro crate replaces `field_list!` / `action_fields!`; wire key from serde, kind from the type, the rest from `#[field(...)]`. Newtypes for entity references (`EntityName<K>`) and variable outputs (`VarName`). | 11 |
| Editor-only builds | Removed everywhere (desktop and Android): `native-runtime` stops being a feature. | 09 |
| `overlay-buttons` feature | Deleted. | 09 |
| `hooks` feature | Becomes a platform check (`not(target_os = "android")`). | 09 |
| CRUD under a picker | The draft that opened the picker keeps its Save / Revert in the middle floating panel. | 10 |
| CRUD on Settings | None (no floating Update panel). | 10 |
| How forms are built | Generated from the field spec: a walk over the value's fields, one widget per kind, placement and modes (`ignores`) from the spec. Reverses one-field-table's "editor keeps hand-written layout". | 11 |
| Percent fields | A `Percent` kind whose one widget is a slider; the sound volume is the first. | 11 |
| Bare `ui.label` | Banned outside `layout/` and `widgets/`; static text uses `text::*`. | 11 |
| Where raw egui layout may live | Only `layout/` and `widgets/`; surfaces use `layout/` helpers. | 11 |
| Spacing and sizes | Two theme scales: every pad, gap and margin is a spacing step (the theme installs egui's `Spacing` from it), every fixed size a size step; computed sizes come from `layout/` helpers; only `layout/` and `widgets/` apply them. Reverses "spacing is egui's defaults". | 11 |
| How the scales are enforced | Typed: `Space` and `Size` are newtypes only the theme constructs, measured sizes a `layout/` type, and every egui size goes through them. Distances in points (gesture distances too) are on the size scale; other tuning numbers have unit types (`Duration`, ratio, rate). No opt-out marker or exception list. | 11 |
| UI from types | The whole UI is one recursion over one root value: every element is the view of a node chosen by its type (struct → block, enum → choice, `Vec` → list, reference → picker), depth decides the panel, a node's path is its identity, interactions are intents applied by one dispatcher, and attributes are a closed set. Four kinds of state: library, settings, session, view. | 11 |
| Surfaces | One `Surface` type; its kind (hover tip, tip, popup, menu, picker, prompt, recorder, floater) decides how it opens, who gets the keys, what closes it, whether it pins and how it sizes. No surface writes its own Esc, outside-press or size-holding code. Plain hover tips are a kind too: egui's tooltip calls are banned, and help comes from the registry by key. | 11 |
| Example Map layout | Two tiers: one general map per building block (node, surface, block, look, collection, field, command, problem, entity, live updates) with one owning type named in the maps index; screen maps keep only what is specific to a screen. Tables that mirror code are checked against it. | 11 |
| One look | Every colour is a palette role, every stroke and corner a step, all text a text role and tint, all types only the theme constructs; the theme alone sets egui's visuals; self-painted widgets go through one constructor that sets their accessible role, name and cursor. | 11 |
| UI enforced by compilation | Three crates by concern: `sqyre-theme` (the look as data, no egui), `sqyre-ui` (the renderer, the only crate with egui besides the overlay), `sqyre-app` (root tree, view state, dispatcher, wiring; no UI code). No screens crate. Repaints name their reason; renderer state is keyed by path and type. | 11 |
| Field labels | Short names everywhere; a settings row's sentence becomes its tooltip. | 11 |
| Form field order | An explicit `Place.order` hint; field lists stay in wire order. | 11 |
| Data Editor tools (atlas grid, mask, area capture) | Field kinds, so every Data Editor form is generated. | 11 |

No questions are open.

## Findings index

IDs are `S1`… so they do not collide with `A`–`M` in
`docs/plans/structural-duplication.md`. "Confirmed" means seen in code (and,
for S6, reproduced with the compiler). "Suspected" says what would confirm it.

| ID | Sev. | Finding | Plan | Confidence |
|----|------|---------|------|------------|
| S1 | High | A `programs:` section that fails to parse becomes an empty catalog at load; the next save writes only what is in memory, deleting every program from `db.yaml`. Broken macros are kept; broken programs are not. | 1 | Confirmed by reading; plan adds the repro test |
| S2 | High | Undo restores a macro's **name** in place (`MacroMetaSnap::apply_to`). After a YAML-builder Apply that renamed the macro, Undo renames it back without `Library::commit`: no reference walk, no uniqueness check, history keyed under the wrong name. | 1 (stopgap), 10 | Confirmed |
| S3 | High | Sub-macros run through Run Macro are never validated; top-level runs and hotkey bindings are. | 2 | Confirmed |
| S4 | High | Macro names are unique case-sensitively, but run-by-name, overlay, cycle check and `uses_screen_capture` compare case-insensitively, and the executor's lookup is exact. | 3 | Confirmed |
| S5 | High | Three image-search orchestrations: executor Image Search, app Match Check, app overlay gate. Finding H shared only the inner call; the overlay gate was never covered. | 4 | Duplication confirmed; drift suspected (plan adds a parity test) |
| S6 | High | `RunKit` is built field by field twice; the Android copy no longer compiles (`&[Macro]` into `Vec<Macro>`, reproduced). The Android kit clones the whole library every frame. | 0, 2 | Confirmed |
| S7 | Medium | Windows Focus Window matches by exact title and path; Linux focus, overlay visibility and hotkey focus tags use `window_matches_binding` (aliases, shared exe). The same macro focuses on Linux and fails on Windows. | 3 | Confirmed |
| S8 | Medium | The overlay's "running macro" comes from the list selection, which the user can change mid-run; the run keeps its own `running_macro_slot`. | 2 | Confirmed |
| S9 | Medium | Two commit front doors (`Workspace::commit`, `DataEditor::commit`) with different live holders and error surfaces; two load paths (`app/load.rs`, `settings/data.rs`) built by hand. | 1 | Confirmed |
| S10 | Medium | The UI writes and deletes entity files outside `commit` (process icons, screen caps); `ProgramCatalog::clear_process_icon(&self)` deletes files from a read borrow. | 1 | Confirmed |
| S11 | Medium | `Database` and `Library` are two in-memory models; `Database` has public fields and a `RefCell` cache; every commit clones the library and rewrites all of `db.yaml` on the UI thread. | 1 | Confirmed (cost inferred) |
| S12 | Medium | Platform services reach the UI and executor through at least six global registries (`CaptureStatusHooks`, overlay hide hooks, `ui::host` `OnceLock`, Android handlers, `OVERLAY_KIT`, `PROCESS_INPUT`, overlay omit hook). | 5 | Confirmed |
| S13 | Medium | `sqyre-hotkeys` mixes pure bridges with OS hooks; the executor depends on it for two pure functions; with `hooks` on, the UI's build pulls in `sqyre-capture`. | 6 | Confirmed |
| S14 | Medium | `sqyre-capture` exposes `pub mod linux`, reached by overlay and hotkeys; pure window-matching rules live there. | 6 | Confirmed |
| S15 | Medium | `sqyre-overlay` depends on all of `sqyre-ui` for theme, brand, icons, log and wake. | 6 | Confirmed |
| S16 | Medium | Program entities are persist types parsed by hand from `serde_yaml::Value`; macros are domain types with typed serde and `wire_check`. Two wire-format styles, and programs have no schema check. | 7 | Confirmed |
| S17 | Medium | Run limits are defined twice (persist `i32`, executor `usize`); `ExecDeps` mixes six tuning values with fifteen optional services. Leftover of finding D. | 2 | Confirmed |
| S18 | Medium | `validate_macro` is called from about six places in ui and app; there is no single "runnable" gate. | 2 | Confirmed |
| S19 | Low | About 130 `map_err(\|e\| X(e.to_string()))` sites (capture 49) and one `pub struct X(pub String)` error, against `crates/AGENTS.md`. | 8 | Confirmed |
| S20 | Low | Background work: nine bare `thread::spawn` + channel pairs in the UI, a separate `BackgroundTasks` in the app. | 5 | Confirmed |
| S21 | Low | Three status surfaces (`save_error`, `StatusBanner`, `StatusLine`); the app mirrors a failure into two of them by hand. | 5 | Confirmed |
| S22 | Low | `sqyre-hotkeys` reads `XDG_SESSION_TYPE` / `WAYLAND_DISPLAY` itself instead of `LinuxSessionInfo`. Leftover of finding M. | 3 | Confirmed |
| S23 | Low | Linux-only types (`LinuxInput`, `X11Input`, COSMIC detection) sit at the top of the OS-neutral `sqyre-ports`. | 6 | Confirmed |
| S24 | Low | `sqyre_ui::demo_data` is public and ungated but only tests use it; the demo icon store is checked on the production icon path. | 6 | Confirmed |
| S25 | Low | Alias wrappers and cross-crate re-exports the rules forbid (`persist::is_safe_fs_entity_name`, persist re-exporting serialize/domain, hotkeys re-exporting domain). | 6 | Confirmed |
| S26 | Low | `wasm32` cfgs and WASM comments survive PR #195 (WASM editor removed). | 6 | Confirmed |
| S27 | Low | The Android JNI contract is method names and signatures as strings on the Rust side; nothing checks them against the Kotlin shell. | 9 | Suspected risk (names match today) |
| S28 | Medium | CI runs only for `main` and PRs into it, so this 937-commit branch has never been built by CI; the desktop editor-only feature set is never checked; `overlay-buttons` is an empty feature gating 28 sites. | 0, 9 | Confirmed |
| S29 | Low | `Library` runtime edits (recorded points, monitor layout, General seed) change the catalog outside `commit`. Documented, but it is the same kind of exception S2 exploits. | 1 | Confirmed |
| S30 | Medium | CRUD is spread over about a dozen surfaces (list top bars, row menus, form Save buttons, the action edit tip, the Variables view, YAML Apply, tree chrome, dialogs) with different confirms and undo: tree edits have per-macro undo outside `commit`, entity commits have none. | 10 | Confirmed |
| S31 | Medium | The call site picks the widget for a value: about 25 overlapping field helpers, 34 direct `widgets::TextEdit` and 22 `Checkbox::new` calls outside `widgets/`; raw `DragValue`, `Slider` and `ComboBox` are not linted. | 11 | Confirmed |
| S32 | Low | Layout rules are conventions: 65 `ui.horizontal`, 10 `allocate_ui*`, 8 `Frame`, 9 `set_width` and 101 bare `ui.label` outside `layout/` and `widgets/`; the geometry audit baseline accepts 128 findings. | 11 | Confirmed |
| S33 | Medium | Each Data Editor tab writes its own form lifecycle (nine `FormState`, seven `EntityForm` impls) over a bag of string drafts parsed at Save. | 11, 10 | Confirmed |
| S34 | Medium | Name rules differ by kind: macros are unique exactly (S4), variables compare ASCII case-insensitively (`domain/src/variables.rs:177`), programs and entities exactly, although entity names are file names (`images/icons/{Item}~{Variant}.png`) that collide on case-insensitive file systems (Windows, macOS). | 3 | Confirmed by reading; collision not reproduced |
| S35 | Low | Spacing and sizes are picked per call site: spacing is egui's defaults with no scale, 109 literal `f32` / `Vec2` constants in `sqyre-ui` sit outside `theme/` and `layout/`, `FLOATER_MIN_*` and `ICON_SIZE` live in `layout/` though the map says theme, and `HAIRLINE_STROKE` duplicates `STROKE_HAIRLINE`. | 11 | Confirmed |
| S36 | Medium | Each surface implements dismissal, keys and sizing itself: 12 files construct raw `egui::Window` / `Area` / `Popup`; Esc is handled at 14 sites in 10 files; the shared helpers are opt-in (`is_top_layer` 10 callers, `parent_popup` 4 files, `register_nested_popup` 2); tip width ratchet is guarded per surface by four separate tests. | 11 | Confirmed |
| S37 | Low | Example Maps are organized by history, not by building block: surface rules span five maps, block rules two; `surface-sizing.md` mixes surface and content sizing; `app-shell.md` restates general rules and describes mechanism; nothing says which map owns which concept. | 11 | Confirmed |
| S38 | Medium | Colours, strokes, text and drawn widgets are styled per call site: 37 `Color32` uses in 22 files, 25 `Stroke::new` in 12, 31 text-colour overrides; text styles mixed per call (32 `RichText`, 89 font and galley calls in 31 files); 152 painter and 74 allocate / interact calls in about 30 files, each setting its own accessibility info and cursor or not. | 11 | Confirmed |
| S39 | Medium | Repaint and widget state are picked per call site: about 120 repaint calls in 40 files (78 plain, which can be dropped on an idle Wayland window and freeze an animation); 33 egui-memory reads and writes in 11 files keyed by hand-made ids (75 from string literals); 10 files load their own textures. | 11 | Confirmed |
| S40 | Medium | egui is a dependency of every UI crate (`sqyre-app` alone has 300 `egui::` uses in 38 files), so every UI rule is a clippy ban, a scan or a map rule that an `#[expect]` can lift and a new egui API escapes. | 11 | Confirmed |

## Order and dependencies

```text
00 verify branch ──► merge to main ──► 01 library integrity ──► 02 run path ──► 04 detection pipeline
                                           │                        │
                                           ├──► 03 identity rules ◄──┘
                                           │          │
                                           └──────────┴──► 10 one CRUD surface
                                                                   │ Phase 2, then surfaces move with 11
one-field-table 7–11 ──► 11 generated editors ◄────────────────────┘
                          ▲ Phase 4 after 02 step 5; Phase 5 after 07 steps 2–3
11 Phase 1D (derive, steps 3a–3g) ──► 03 step 5a, 07 step 3, 10 step 3
05 services and state ──► 06 crate boundaries ──► 07 wire formats
                                    │
08 error causes (rolling, per crate, after its crate's structural plan)
09 build and verification (feature removal and correct-edge crate rules early;
   each other check lands with the plan step it guards)
```

- **00 before everything.** Without a green branch build on every target,
  the later commits cannot each be shown correct. The owner runs CI on the
  branch and reports failures; once 00 is green the branch merges to
  `main` (owner, 2026-12-10), and later plans branch from `main` so CI
  builds each PR.
- **01 before 02 and 03.** 02's validation gate and 03's name rule are both
  enforced in `Library::commit`; 01 makes it the only door.
- **11 Phase 1D right after 01.** The derive is groundwork for three other
  plans: 03 step 5a uses `EntityName<K>` and `VarName` (11 step 3c), and
  07 step 3 and 10 step 3 need 11 steps 3a–3b. Land it before any of them.
- **11 can start now.** Its walk reads one-field-table's `FieldSpec` and
  `visit_mut` (steps 7–11, done), and its tree model (Phase 1E: paths,
  intents, view state) lands before the walk. Each surface moves once:
  plan 10 Phase 2 (commands, the Update panels) lands first, then the
  surface becomes a node of the tree in the same commit as its plan 10
  Phase 3 step. Taking egui out of the app (Phase 11) waits for every page
  and for 06 step 6 (the theme as data). Settings (Phase 4) waits for 02 step 5 (`RunOptions`); entity forms
  (Phase 5) wait for 07 steps 2–3 (domain entity types with
  `#[derive(Fields)]`, which need 11's derive, steps 3a–3b). `ViewCx` comes from 05's `Services` and `Jobs`.
- **10 after 01 and 03.** It routes every CRUD change through 01's
  `LibraryHandle` and targets macros by 03's `NameKey`. Its Phase 0 (the
  Example Map rules) can start any time.
- **02 before 04.** The shared search function takes 02's `RunOptions`.
- **05 before 06.** Splitting crates is cheap once services are passed down
  instead of installed into globals.
- **08** goes crate by crate, each right after the plan that touches that
  crate most, so a file is churned once.
- **09:** removing the `native-runtime` and `overlay-buttons` features can go
  early (it shrinks every later diff), and so can the `cargo deny` rules
  for crate edges that are already right. Every other check (a type,
  visibility, a crate rule, a clippy ban, or the one remaining
  architecture test) lands in the plan step whose invariant it guards.

## Rules for every commit (all plans)

From [`AGENTS.md`](../AGENTS.md) and the earlier plans, restated so each plan
can point here:

- One concern per commit. `make fmt && make check && make test` pass on each.
  Commit each unit as soon as it is correct.
- Moves and renames never share a commit with behavior changes.
- A behavior change cites a rule in the relevant Example Map
  ([`docs/examples/`](../docs/examples/)) and adds a headless test in the
  same commit; `map_citations.rs` checks the citation.
- No backwards compatibility: change APIs, call sites and on-disk schemas
  directly (update `sqyre-validate` and the serde round-trip tests).
- Windows-only code is checked by `make windows`; Android code by
  `make android-check` (Android devcontainer). The Desktop devcontainer has no
  NDK, so Android steps rely on the owner's CI runs and reported failures.
- Each commit gets an explicit pass/issues review verdict
  (`.agents/skills/commit-quality-review`).

## Not covered

- Algorithms inside `sqyre-match` and `sqyre-vision` (kernels, FFT, OCR
  preprocessing) were read for structure only, not for correctness or speed.
- Per-widget egui layout code in `sqyre-ui` (`layout/`, `widgets/`, `tree/`)
  was checked for patterns (status, confirms, threads, file access), not line
  by line. Plan 11 now owns the whole UI: the tree, widgets, surfaces and layout;
  `docs/plans/painting-simplification.md` (done) and `list-sort.md` own
  painting and list sorting.
- Live behavior on X11, Wayland, Windows and Android was not exercised.
- `docs/plans/overlay-host-consolidation.md` Phases A–H are open and remain
  the plan for the overlay button hosts; nothing here repeats them.
