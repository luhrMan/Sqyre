# Plan: `next-app`

This plan builds the `next-app` milestone ([`../README.md`](../README.md),
section `next-app`). It is written for an implementer working without
the conversation that made it. Decisions marked *(owner, date)* are
settled; the questions at the end are not.

**Status: questions answered (owner, 2026-12-14; evidence in
[Decisions](#decisions-from-the-owner-questions-2026-12-14)).
Implementation may start at commit 1a. Three answers go against
this plan's original leans — the Settings right panel is real
(advanced settings for the basic ones), the settings file format
is fresh (not copied), and `page-macros` completes before
`page-settings` — and the commits below are written to the
answers, not the leans.**

Scope: completion of `sqyre-next-app` only — the root value, view
state, intent dispatcher, derived-data caches, `Services` wiring, the
five pages, both launch sites, and the Android shell. Two seams in
neighbouring crates were already assigned to this milestone by
earlier plans and land here: persist makes its variant paths public
(`Library::variant_files`, `next-run` decision 4) and validate gains
the Number-variable check (`next-ui` decision 4). Anything else that
turns out to need a neighbouring crate is a scope exception: stop
and ask, naming it (root [`AGENTS.md`](../../AGENTS.md)).

What is already true (the `next-ui` vertical slice, commits 0a–0d's
app side) and is completed here, never redone:

- `SqyreApp::load` in `crates/next/sqyre-next-app/src/lib.rs`: the
  library door loaded, General seeded through a commit (`seed.rs`,
  I1), adapters/bridges/jobs built once, UI and run services built
  from them (`services.rs`, with a `CancelPrompt` stub standing in
  for the prompt surface).
- `frame()` / `apply()`: poll finished jobs, ensure the selected
  action's draft, refresh problem flags only when the problems
  generation moved; dispatch `Select`, `Edited`, `Run`, and
  `MoveAction`. `Open`/`Close`/`Confirm` are ignored today.
- Derived caches rebuilt on commit and at load, never per frame
  (`refresh_derived`, the `recomputes` counter, and the test
  `frame_without_a_commit_recomputes_nothing`).
- Macro-level `Command`s (New, Duplicate, Rename, Delete), action
  Save/Revert over one `Draft<Action>`, Undo/Redo, `DismissWarnings`,
  and one launch site (`Launch::Toolbar` in `launch_selected`,
  with `RunOptions::default()` hard-coded and `Theme::brand()`
  hard-coded).
- `MacroLookup`/`RunCatalog` over a library snapshot and the
  pickers' ref options (`catalog.rs`); variant paths are
  reconstructed there from the file layout persist owns privately.
- `view.rs`: `SqyreRoot` and `PageView` with only a `Macros`
  variant; the macro list (search row, sort), the action tree, and
  the one family's form. Harness fixtures and the first audit scene
  (the Macros page) exist.

Work only in the new tree, `crates/next/`. The old tree is frozen:
read it as the inventory of today's values and behaviours, never
change it and never depend on it (I24).

## Before you start

Read these files first:

- [`AGENTS.md`](../../AGENTS.md) and [`crates/AGENTS.md`](../../crates/AGENTS.md): errors, logging, clippy, `#[cfg]`, git and done-gate rules
- [`structure/README.md`](../README.md): the `next-app` section, the
  invariant rows I1, I3, I9, I11, I14, I15, I17, I19 and I24, and a
  skim of Rules, the parity gate and the switch-over (the last two
  are context only: neither is this milestone)
- [`next-run.md`](next-run.md): "Not in this milestone" and
  decisions 4 (run reads the library through ports; persist makes
  variant paths public here) and 12 (Update waits for its milestone)
- [`next-ui.md`](next-ui.md) in full, above all decisions 4
  (unusable settings values; Number variables; the deferred
  Settings right panel), 5 (audit scenes) and 6 (egui stays 0.36
  through `next-ui`)
- the Example Maps, which are the behaviour spec (open the map
  before changing the behaviour it states, and follow its rules for
  Questions and `Test:` citations):
  [`shell.md`](../../docs/examples/ui/shell.md),
  [`settings-preferences.md`](../../docs/examples/ui/settings-preferences.md),
  [`lists.md`](../../docs/examples/ui/lists.md), and as each page
  needs it [`surfaces.md`](../../docs/examples/ui/surfaces.md),
  [`fields.md`](../../docs/examples/ui/fields.md),
  [`entities.md`](../../docs/examples/ui/entities.md),
  [`action-tree.md`](../../docs/examples/ui/action-tree.md),
  [`data-editor-forms.md`](../../docs/examples/ui/data-editor-forms.md),
  [`action-logs.md`](../../docs/examples/ui/action-logs.md),
  [`recording-input.md`](../../docs/examples/ui/recording-input.md)
- the new code you build on:
  - `sqyre-next-app/src/lib.rs` (`SqyreApp`, `frame()`, `apply()`),
    `view.rs` (`SqyreRoot`, `PageView`), `catalog.rs`, `seed.rs`,
    `services.rs`, and its tests
  - `sqyre-next-app/tests/architecture.rs`: `NEXT_CRATE_LAYER_EDGES`
    (the app's row already lists every edge this milestone needs),
    the egui and unsafe locks
  - `sqyre-next-ui`: `intent.rs` (`Command`, `Intent`, `Place`),
    the `App` trait and `Frame`, `test::Harness` behind
    `test-support` (dev-dependency only)
  - `sqyre-next-persist`: `LibraryHandle::commit` door, `Op`,
    `Draft`, `ChangeReport`, `files.rs` (`variant_file` is
    `pub(crate)` today; `prune_trash` is public and uncalled)
  - `sqyre-next-domain`: `RunOptions` ("stored in settings"),
    variables, the `kinds!` ops table the renderer reads
  - `sqyre-next-executor/src/kit.rs`: `RunKit::new`/`launch`,
    `Launch`
  - `sqyre-next-bridges`: `MacroChords`, `Recording`, `PanicKey`
  - `sqyre-next-validate`: where the Number-variable check lands
- old-tree reference only (grep for names; values and behaviour to
  inventory, never copy):
  - `crates/sqyre-app/src/app/`: `commands.rs`, `settings_sync.rs`
    (settings reaching runtime objects every frame — the shape this
    milestone must not repeat per frame), `run/mod.rs` +
    `session.rs` + `catalog.rs` (the two launch sites, the run
    session's running mark, the Android `OVERLAY_KIT`)
  - `crates/sqyre-app/src/shell/`: `settings.rs`, `toolbar.rs`,
    `macro_page.rs`, `macro_tree.rs`, `data_editor.rs`,
    `shortcuts.rs`
  - `crates/sqyre-persist/src/settings/`: the settings types and
    their file (`UserSettings` over `runtime`/`ui`/`overlay`/
    `sound`/`data`, `PanicKey`, load/save — and the `clamp()` on
    load and save that decision 4 below removes)
  - `crates/sqyre-ui/src/settings/`: the presentation inventory
    (sections, rows, permissions, updates) the pages replace
  - `crates/sqyre-android/src/`: the handler setters the Android
    shell's `ShellEvents` replaces (`set_stop_handler`,
    `set_continue_handler`, `set_overlay_run_handler`, …)

## Rules for every commit

These are the rules of [`next-ui.md`](next-ui.md) and
[`next-run.md`](next-run.md), and they still apply:

- **Gate.** `make fmt && make check && make test` must pass on every
  commit. Add `make windows` for a commit touching `#[cfg(windows)]`
  code and `make android-check` for a commit touching the Android
  shell (step 5, and any commit that makes app code Android-reached);
  `make windows` builds the old app, so also
  `cargo check -p sqyre-next-app --target x86_64-pc-windows-gnu`
  when a commit's new code is platform code. Report which gates
  ran, and say plainly when one was not run.
- **Coverage.** Never lower a floor. `sqyre-next-app` already has
  one in `scripts/coverage-floors.json`: keep it, run
  `make coverage-floors`, and give each new file this plan creates
  a floor at its measured value minus 2 points.
- **Git.** Author and committer are the repo owner, with no AI
  attribution, trailers or co-authors. Subjects read
  `next-app: <what is now true>`.
- **Final form only.** No interim code and no stub pages: a page
  that does not exist yet is absent, not a placeholder. Copies and
  moves never share a commit with behaviour changes. No backwards
  compatibility inside the new tree.
- **No silent exceptions.** No skipped test, special-case branch
  or `#[allow]` to make a case fit. Change the code so the case
  fits, usually by splitting the concept; if that is impossible,
  stop and ask, naming the exception and why.
- **Locks arrive with the code.** Any change to
  `NEXT_CRATE_LAYER_EDGES` in
  `crates/next/sqyre-next-app/tests/architecture.rs`, any
  `cargo deny` egui wrapper row in `deny.toml`, and any new
  `#![forbid(unsafe_code)]` land in the commit that creates the
  code they guard — not a later tightening. egui stays a
  dependency only of `sqyre-next-ui` and `sqyre-next-overlay`
  (I19); `sqyre-next-app` names no egui type, and the architecture
  test that says so already exists.
- **Tests** are headless through `sqyre_next_ui::test::Harness`:
  no display, portal or `/dev/input`, no real sleeps. A behaviour
  a map states gets a test cited as `Test: <path>::<fn>` or a
  named table-test row, per the maps' rules.
- **One step per commit** (the `next-ui` precedent): the pages
  below are one commit each and `page-macros` splits by action
  family. Gate each commit before starting the next.

## Owner decisions (do not re-ask)

1. **Settings unusable values stay as written** (owner,
   2026-12-13; `next-ui` decision 4). A stored value that cannot
   be used — a number outside its range, an unknown choice, an
   unknown key name — is kept as written, its row shows why, and a
   later save elsewhere does not rewrite it; choosing a usable
   value replaces it. The new settings types get **no
   clamp-on-load** (today's `clamp()` on load and save goes away);
   the effective value clamps through `Bounded` at the point of
   use, and the walk renders such a row read-only-with-reason.
   Settings decode retains an unknown choice word per field
   instead of failing the file — the deliberate exception to the
   fields map's choice rule. Round-trip test: an unusable settings
   file loads, marks its rows, and saves back unchanged until a
   value is fixed.
2. **The Settings right panel shows the advanced settings for
   the basic ones** (owner, 2026-12-14; settles the open Question
   in `shell.md`, which deferred it on 2026-12-13). Every page
   keeps a right panel: on Settings it holds the selected basic
   section's advanced fields. `page-settings` (commit 4, after
   `page-macros` — decision 5 below) lands all three panels.
3. **The slice is completed, not redone.** Root value, dispatcher,
   drafts, derived caches, `MacroLookup`/`RunCatalog` over a
   snapshot, General seeding through a commit, the toolbar launch
   site, and `page-macros` for Image Search already exist in final
   form. Each commit below extends them.
4. **Two edit kinds, the walk reads and never computes** (`next-ui`
   decisions 4–5, I15): entities edit a `Draft<T>` saved by the
   Update strip as one commit; settings are live and save when
   settled. Derived data arrives through the root from this crate;
   intents apply after the frame.
5. **The frozen tree and I19/I24 stand.** Work only in
   `crates/next/` (plus the two named seams in Scope). egui is a
   dependency only of `sqyre-next-ui` and `sqyre-next-overlay`;
   the app names no egui type. New crates reach kept crates only
   through `sqyre-next-adapters` — the Android shell included
   (step 5).
6. **The 0d live gate stays deferred** (owner, 2026-12-13). It is
   not part of this plan and no commit here may claim it.
7. **egui stays 0.36 through this milestone** (owner,
   2026-12-14). The workspace pins are shared with the frozen old
   tree, and egui-phosphor has no 0.37 release, so a bump would
   mean 0.38 with decoupled pins — bought now for a decoupling
   the switch-over performs for free. No egui bump commit here.

## Commits

In the README's listed order, as amended by the owner answers
below: `page-macros` completes before `page-settings` (decision
5), so commits 3 and 4 run in that order.

### 1a. `next-app: settings load unusable values as written and save when settled`

Completes README step 1's settings half (I15; makes
`settings-preferences.md` true in the new tree). The settings types
land here in `sqyre-next-persist` (owner, 2026-12-14), inventory
taken from `crates/sqyre-persist/src/settings/` — the groups and
values are today's, the types are written fresh for the new tree:
`#[derive(Fields)]` so the walk renders them, no `clamp()` on load
or save, an unknown choice word retained per field, and the run
tunables the old `RuntimePrefs` carried twice now present once as
the domain's `RunOptions` (I5), not duplicated. The **file format
is fresh** (owner, 2026-12-14): same file name, `settings.yaml`
under the `DataDir` persist already owns, but a new wire shape —
the new types' own keys, no compatibility shim for the old shape
(no backwards compatibility inside the new tree). Consequence,
recorded so it is chosen knowingly: a copied pre-rewrite
`settings.yaml` is not read key-by-key; its preferences take the
new defaults. Decision 1's keep-as-written and marked-row rules
apply within the new shape, and `settings-preferences.md` is
amended in this commit to say so.

The app holds the settings beside the library, loaded from the
`DataDir` at startup. A load failure is a `Problem` at the root
and at the log, never a silent default: the rest of the file still
loads, and an unusable value stays as written (decision 1).
`apply()` saves after each intent batch when the settings differ
from their last save — a gesture is a settled point, so
commit-made and form-made changes save alike, and a frame that
changed nothing writes nothing (`settings-preferences.md`:
"Saved only when settled"). A failed save says so where the
change was made when there is a surface, else at the log; nothing
drops the error.

The consumers that exist today move onto the settings in this
commit, replacing the slice's hard-codes: launches take the
stored `RunOptions` instead of `RunOptions::default()`; the panic
key reaches `bridges.panic_key` (absent key → Esc, explicit
`null` → off, unknown name kept and reported, per
`settings-preferences.md`); the macro list's sort choice persists
per list instead of living only in `macro_sort`; the frame's
theme is built through `Theme::new` from the persisted
appearance preferences (the theme crate's own doc comment
already reserves that construction for settings) instead of the
hard-coded `Theme::brand()`. Settings reaching runtime objects happens here
and on later settings changes — the old `settings_sync.rs` ran
every frame, and this crate must not repeat that shape: sync on
change, compare against what was last pushed.

Lands/enforces: the settings round-trip test of decision 1
(unusable file loads, marks its rows read-only-with-reason, saves
back unchanged until fixed); a test that a frame without a
settings change writes nothing (extends the existing
no-derived-data-per-frame test to the settings save); the panic
key's unknown-name rows from `settings-preferences.md`. The
`sqyre-next-app` coverage floor is kept and each new file gets
measured − 2. No new crate edge: app → persist and
persist → domain already stand in `NEXT_CRATE_LAYER_EDGES`, and
the fresh wire shape changes no edge.

### 1b. `next-app: every command is dispatched and enabled only where it applies`

Completes README steps 1–2 (I1, I15; fixes S2's app side and S30).
Finishes what the slice left half-done:

- **Draft truth.** A draft is dirty when its wire bytes differ
  from its base's, so a case-only rename counts (README step 1);
  today the slice compares values with `!=`. A draft whose target
  changed under it (undo, reload, a rename through another path)
  is rebased onto the new base or shown stale — never silently
  dropped or silently saved over.
- **Every `Command` dispatched** (`New`, `Duplicate`, `Rename`,
  `Delete`, `Move`, `Save`, `Revert`, `Undo`, `Redo`, plus the
  slice's `RunMacro`/`StopRun`/`DismissWarnings`) for the kinds
  that exist today — macros and actions — each mapping onto the
  `Op` its kind allows (`EntityKind::ops()`), each Save one
  `Update` commit (I1). `Intent::Confirm` stops being ignored:
  a destructive command previews first, the Prompt surface asks,
  and Confirm re-previews and commits (persist shows a preview
  across frames by keeping the ops and previewing again).
- **Enablement in one place.** One table in this crate answers,
  per command and state, whether it is enabled: running (while a
  macro runs, every command that changes it is unavailable —
  button, menu, shortcut and palette alike, `shell.md`), a
  read-only library that did not load (nothing saves; every
  change says it was not saved), no selection, a clean vs dirty
  draft, empty undo history, and a macro that does not load
  (its only command is Delete). Views read the table; dispatch
  re-checks it, so a shortcut or palette entry that arrives
  disabled is a no-op, never an error.
- `Command::Move` is **kept and wired** (owner, 2026-12-14): the
  slice's `Move => {}` silent no-op goes away. Dispatching it
  moves the named action within its list to the adjacent slot
  its path names; drag moves keep arriving as
  `Intent::MoveAction`. The keyboard entry point (tree move
  shortcuts, keys inventoried from the old shell's `shortcuts.rs`
  / `macro_tree.rs` and `surfaces.md` at implementation time)
  lands with the tree in commit 3a and emits the same
  `Run(path, Move)` — one move, however offered (`shell.md`:
  every command runs the same way from every place).

Lands/enforces: the **enablement table test** (README Enforced
by) — one row per command × state above, cited by row name from
`shell.md`; a delete-confirm Harness fixture (preview, ask,
confirm as one commit; cancel commits nothing); a dirty-by-wire
test (a case-only change enables Save). The existing
no-derived-data-per-frame test now also covers the new dispatch
paths.

### 2. `next-app: the root holds every page, toolbar tabs in shell order`

README step 3, `page-root` (I15, I19; fixes S32's placement half).
`PageView` gains the page-placement shape the README names —
`Sqyre`/`Page` with `#[derive(View)]` places — and the toolbar
gains the page tabs in `shell.md` order (Macros, Data Editor,
Settings), icon buttons naming their page, not a back
stack: the current page is the only "is it showing" state, and
leaving a page closes its surfaces first. A tab exists only for a
page that has landed: today that is Macros; Settings adds its
tab in commit 4 and Data Editor its own in commit 5, in
`shell.md`'s fixed order, no stub tabs before then. Toolbar
placement (Run/Stop, Undo/Redo left of the right-panel toggle)
and the status line move onto the completed root view types.

Lands/enforces: the **accessible-name walk** over the root,
toolbar and Macros page (every control named, as a screen reader
reads it — README Enforced by; extended by each page commit);
the root audit scene (tabs, status, macros page) into the new
empty-baseline scene list (`next-ui` decision 5: a new finding
fails, nothing carries over from the old 128). I19's locks
already exist (`cargo deny` egui wrappers cover only
`sqyre-next-ui`/`sqyre-next-overlay`; `architecture.rs` asserts
the app names no egui) — this commit adds no egui dependency and
verifies, it does not re-lock.

### 3. `page-macros` completed, one action family per commit

README step 3, `page-macros`, completing before `page-settings`
(owner, 2026-12-14; decision 5 below) (I1, I15, I17; fixes S2,
S30). The slice landed the list, tree and Image Search's form.
The rest
lands in this order, each commit final-form with its own Harness
fixtures (render, edit, Save round-trip through the draft) and
its map citations. The walk already renders every family's
fields generically (`next-ui` commit 5a); what each family commit
adds is this crate's side: the Add Action insertion for that
kind, tree row icon/label, family-specific derived options, and
`Edited`-time validation — never per-type renderer code.

- **3a. `next-app: the macro page groups its list and carries broken macros`** —
  MacroMeta form (tags, hotkey) as a draft beside the tree;
  tag-path groups with counts and the trailing Untagged group
  pinned at the end (`lists.md`); a macro that does not load
  sits under Untagged with its problem and why on hover, its
  only command Delete, and selecting it opens its YAML in the
  YAML Builder (commit 3g) — enabled by commit 1b's table. Sort
  and filter are the search row's (`lists.md`), persisted per
  list from commit 1a. The tree's keyboard move shortcuts land
  here, emitting commit 1b's `Run(path, Move)` for the adjacent
  move (keys per `surfaces.md` and the old shell inventory).
- **3b. `next-app: the input actions insert, edit and save`** —
  Move, Press, Scroll, Type, FocusWindow.
- **3c. `next-app: the flow actions insert, edit and save`** —
  Loop, Conditional, Wait, Prompt, LoopJump, SetVariable,
  SaveVariable, RunMacro (run prompt answers are page-shell's,
  commit 6; editing the Prompt action is here).
- **3d. `next-app: the detection actions insert, edit and save`** —
  OCR and Find Pixel join the slice's Image Search; ref options,
  mask-image branching (`RunCatalog::mask_file`) and match-check
  evidence read from the snapshot.
- **3e. `next-app: the iteration actions insert, edit and save`** —
  ForEachRow, ForEachCell, NavigateSelect, NavigateKey, with
  their program-entity reference options.
- **3f. `next-app: variables edit on the right, a Number must start as a number`** —
  The macro centre's four views switch at the left panel's foot
  (`shell.md`): tree, variables, AI Builder, YAML Builder.
  Variables: Declared / Runtime / Built-ins lists, a declared
  variable edits on the right, a Built-in row reads
  `name — description`. The Number check from `next-ui`
  decision 4 lands here in `sqyre-next-validate`: a declared
  Number variable whose initial value is non-empty and not a
  number is a validation error on that variable — the macro
  loads and saves, the row shows the problem, and the macro does
  not run until fixed; empty stays allowed. No walk special
  case: the field carries the problem like any other (I17).
- **3g. `next-app: the YAML Builder applies one checked macro`** —
  The macro's YAML as written (a macro that does not load opens
  marked "does not load", its error on the status line), Apply
  through `decode_macro_document` as one commit and one undo
  step; Apply under a new name renames, and Run Macro actions
  that called it follow. AI/YAML sharing of `ui::suggest`, the
  specs and the Update strip is the renderer's (`next-ui` 5b);
  this commit is the app side.
- **3h. `next-app: the AI Builder imports one checked macro`** —
  Import checks its macro and refuses a whole `db.yaml`; an
  import is a new macro, one save, one undo step (`shell.md`
  Builders).
- **3i. `next-app: the recorder inserts what it records as one commit`** —
  The recorder Prompt takes every key (`surfaces.md`; the
  renderer side is `next-ui`'s); `bridges::Recording` status
  drives the view, and stopping commits the recorded actions
  into the tree as one undo step — never an in-place edit (I1).
  Behaviour per `recording-input.md`.

Lands/enforces: the completed Macros audit scene set (list with
groups and Untagged, variables view, both builders, recorder);
a Harness fixture per family (edit → dirty-by-wire → Save is one
commit); the Number-variable problem marking its row and
blocking the run (cited from `shell.md` Variables). Coverage
floors for each new file at measured − 2, never lowered.

### 4. `next-app: the Settings page edits live settings, advanced on the right`

README step 3, `page-settings`, landing after `page-macros`
(owner, 2026-12-14; decision 5 below) (I15;
`settings-preferences.md`, `shell.md` Settings). Left: the
sections list with the settings search (everyday keywords reveal
their section and field the way every list filter does). Centre:
the selected section's basic form over the live settings — no
draft, no Update strip; each edit applies at once and saves when
settled (commit 1a), and the finest-grained such save is still
one write per settled batch, never per frame. Right: the
selected basic section's **advanced settings** (owner,
2026-12-14; settled decision 2) — the section's advanced fields
live in the right panel rather than in an Advanced block inside
the centre form, so the walk's advanced placement for settings
groups is `Right` here. Unusable stored values show read-only
with their reason (decision 1), in whichever panel holds their
field; the panic key row offers record / turn off / N/A and
shows "Unknown key …" until fixed. Appearance edits rebuild the
frame's theme live through the shell's install-on-change. The
Data section carries "reload the library from disk" (`shell.md`
Loading): a reload is a new `LibraryHandle` — history starts
empty, selection, drafts and derived caches reset against the
new snapshot (the reset the old
`settings_sync.rs::reset_after_reload` did by hand, now falling
out of replacing the handle). (The Permissions rows
`settings-preferences.md` names under Settings are commit 6's
surface and probes; this page paints no capability rows with
invented states. Updates is not here: deferred to the
switch-over, decision 7 below.)

Lands/enforces: the Settings audit scene (sections list, a
basic section form, its advanced fields on the right, an
unusable row marked); Harness tests for search reveal, the
panic-key rows, advanced-on-the-right placement, and
reload-resets-view-state.

### 5. `next-app: the Data Editor edits programs and their entities`

README step 3, `page-data` (I1; fixes S33 — one form lifecycle
for every tab, not one per tab). Left: the program list (New
program in its search row) with the editor tabs at its foot —
Programs, Items, Points, Search Areas, Masks, Atlases, Overlay
Buttons (`shell.md` Data Editor); centre: the selected program's
entities for the active tab (on Programs, the program's own
form); right: the selected entity's form over its draft, through
the same commit door as macros (I1) — including the drawing
views `next-ui` commit 6 built (mask editor, search-area and
point canvases, Match Check preview, image zoom), which until
now had no consumer: this commit is their first. Variant images
travel in their op as the create-only `Made` they are; process
icons and program files move through persist's file steps, so a
delete's files go to trash inside the same undo step. Coordinate
geometries the canvases read come from the derived cache rebuilt
on commit (the slice's `build_coord_geometries`, completed for
every entity kind), never per frame.

Lands/enforces: the Data Editor audit scene (program list, a
tab's entities, an entity form over a canvas); Harness fixtures
per tab (New in the search row, edit → Save one commit, Delete
with files to trash and undo bringing them back). The
accessible-name walk extends over this page.

### 6. `next-app: palette, logs, the run prompt and startup complete the shell`

README step 3, `page-shell` (I9, I15, I17; fixes S21's app side).
The shell chrome over the completed pages:

- **Palette and shortcuts.** Ctrl/Cmd+K lists the shell's
  commands, and with a query also macros and program entities to
  jump to — filtered like every list, listed A–Z, ranking
  nothing (`shell.md`, `lists.md`). Palette entries and
  shortcuts emit the same `Run`/`Select` intents as buttons and
  menus, gated by commit 1b's enablement table; when a shortcut
  may act at all follows `surfaces.md`. The hotkey chooser for a
  chord that fired several macros (the groups
  `bridges::partition_pending` already forms) is painted here,
  as a surface over the current page, and picking from it emits
  the same launch intent as a direct fire.
- **Logs and live values.** The action-log view over the shared
  log sink and the runtime-variables list over the live-vars
  sink (`services.rs`' `SharedSinks` already carries both; own-
  order lists, no sort — `lists.md`).
- **Run prompt.** The `CancelPrompt` stub in `services.rs` is
  replaced by the prompt surface service in both
  `build_ui_services` and `build_run_services`: a running
  macro's Prompt question is answered through the Prompt
  surface, a cancel or a stop ends the run as a stop, never an
  error (`waiting-actions.md`). No global behind it (I9): the
  service is a value the app hands to UI and runs alike.
- **Permissions.** The capability rows `settings-preferences.md`
  states (needed / not-running defaults, "only needed"
  filtering, revoke marking portal rows needed again) — surfaced
  from Settings → Permissions, with the probes built here.
- **Startup.** `sqyre_next_persist::prune_trash` is called from
  `SqyreApp::load` (trash older than `TRASH_KEEP_DAYS` goes; a
  failure is a root problem and the log, not a refused start),
  beside the seeding that already runs there.

Lands/enforces: audit scenes for the palette, the logs view and
the prompt; Harness tests that the palette filters A–Z with no
ranking and emits the same intents as the toolbar, that a prompt
answer reaches a waiting run through the surface, and that load
prunes an old trash entry (a temp `DataDir` fixture). The audit
baseline stays empty: new scenes only ever add to it by landing
above, and a new finding fails.

### 7a. `next-app: variant paths come from persist`

README step 4's catalog completion (`next-run` decision 4; I8's
spirit — one owner for file layout). `Library::variant_files`
becomes public in `sqyre-next-persist` (over `files.rs`'
`variant_file`), and `catalog.rs` stops reconstructing
`images/icons/…` strings: `RunCatalog::variant_files` and
`mask_file` ask persist. No behaviour change; the paths are
byte-identical, covered by the existing catalog tests.

### 7b. `next-app: the hotkey launches like the toolbar, and the mark follows the run`

README step 4 (I4 app side; fixes S6's two-kit half and S8). One
launch function `launch(name, Launch)` becomes the only place a
`RunKit` is built, called by the toolbar site (the slice's) and
now the hotkey site: fired macro chords are drained from
`bridges::MacroChords` (direct fires launch; a chord firing
several macros opens the chooser the bridges already group, its
surface painted by commit 6's shell). Both sites pass
`Launch::Toolbar`/`Launch::Hotkey` to the same
`RunKit::launch`, so an unrunnable macro gives the same error
from every origin (I4) — the executor's table test already holds
that at its layer; this commit holds it at the app's. The
running mark reads the run session — the one running job and
the macro it launched — independent of the list selection:
selecting another macro mid-run keeps the mark on the running
one, and Stop acts on the run, not the selection (S8).

Lands/enforces: the **running-mark test** (README Enforced by:
selecting another macro mid-run keeps the running mark), over
the Harness with a fake job; a table test that toolbar and
hotkey launches of an invalid macro surface the same problem.
The executor's existing `trybuild` case (a plain `&Macro` does
not run) and its launch-origin table test stay the type-level
lock; no new trybuild is needed unless the launch refactor
tempts a second entry point — that would be the new case.

### 8a. `next-app: the Android shell refreshes its kit on change, never per frame`

README step 5, Rust half (I9, I24; fixes S6's Android half).
`src/android/` in this crate: `ShellEvents`, one slot per FFI
boundary, replaces the old shell handlers and the `OVERLAY_KIT`
static — the slots the kept `sqyre-android` exposes today
(`set_stop_handler`, `set_continue_handler`,
`set_overlay_run_handler`, document picks; the inventory is
re-grepped at implementation time from `crates/sqyre-android/`).
Each slot is a value the app owns and hands over once; no
`static` holds a kit or a handler (I9). The overlay-run slot
launches through commit 7b's one launch function with
`Launch::Overlay`; the overlay hosts themselves are
`next-overlay`'s (see Not in this milestone). The slots in scope
are the app-level ones (owner, 2026-12-14; decision 8 below):
stop, continue, overlay-run, document picks. The overlay
click/move/context handlers are not created here — no
placeholder slots for `next-overlay` to fill later.

The Android kit — the snapshot a background overlay tap runs
from — is rebuilt only through `ShellEvents` on a library
`ChangeReport` and on settings changes, never per frame and
never by cloning the library to check: an unchanged frame
rebuilds nothing (S6: the old kit cloned the macro list every
frame). I24 stands: this crate reaches `sqyre-android` only
through `sqyre-next-adapters`; if `ShellEvents` needs a new
adapters surface, it lands in this commit with its `deny.toml`
wrapper row and any `NEXT_CRATE_LAYER_EDGES` change in the same
commit (locks arrive with the code).

Gate: `make android-check` in addition to the standard gate.
Lands/enforces: the **Android-kit-no-rebuild test** (README
Enforced by: no frame without a change rebuilds the kit — a
generation counter in the test double, asserted across frames);
a test that an overlay-run slot value launches through the one
launch path. Headless, through the Harness and handler values,
no device.

### 8b. `next-app: the Kotlin shell builds a next flavor on the new library`

README step 5, Kotlin half. `android/app/build.gradle.kts` gains
a `next` flavor with its own application id (`com.sqyre.next`,
matching the desktop binary's `app_id` in `main.rs`), loading
the new library instead of the old app's; the default flavor is
untouched. The flavor's data lives beside the new tree's, never
in the old app's directories.

Gate: `make android-check`, plus the flavor's APK build where
the Android devcontainer is present (`make android` for the
flavor); say plainly in the report if the APK build was not run.
Lands/enforces: no new Rust test — the flavor is packaging; its
proof is the build, and the parity gate's "Android `next`
flavor end to end" check stays a switch-over gate, not this
milestone's.

## After each commit

Update `structure/README.md`'s `next-app` section to say what is
now true, which type or test enforces it, and what moved — in
the style of `next-ui`. Keep its **Enforced by** true at every
point: each test named above lands in the commit that needs it.
If an Example Map gains or settles a rule (the map citations
follow the maps' own rules), amend the map in the same change.
Do not edit `structure/README.md`'s other milestones' sections
from here.

## Not in this milestone

- **`next-overlay`.** The overlay crate, its marks surface,
  grabs and click-effect hosts, and the overlay's own running
  mark: all `next-overlay`. This milestone replaces the Android
  `OVERLAY_KIT` static with a `ShellEvents` slot value; it does
  not build overlay hosts, and creates no slots for its
  handlers (decision 8 below).
- **The switch-over.** Deleting the old crates, moving kept
  crates onto the new ports, renaming `sqyre-next-*`, returning
  the data dir to `~/.sqyre`, and the parity gate's live checks
  (X11/Wayland/Windows/Android by hand) are the switch-over's,
  not this milestone's.
- **The 0d live gate.** Deferred by the owner's decision
  (2026-12-13): no commit here copies the owner's data or claims
  a live run. The YAML Builder (3g) is the mechanism a later 0d
  would use; building it is in scope, running 0d on it is not.
- **The old-to-new converter** (README Deferred). Old forms load
  as broken entries and are fixed by hand in the YAML Builder.
- **README's other deferred items:** merge-on-rename resolution
  and list sort keys beyond name order.
- **Updating**, deferred to the switch-over (owner,
  2026-12-14), amending by name the pointer in `next-run`
  decision 12 and `next-ui`'s Not-in-milestone list: no Update
  port, adapter or settings section lands here. At the
  switch-over the kept `sqyre-update` crate lands on the ports
  directly, which is where its port belongs. The README's
  Deferred list records this in the decisions change that
  accompanies this section (decision 7 below).
- **Any change to the frozen old tree**, and any new dependency
  of a new crate on an old or kept crate beyond the I24 adapters
  seam named in commit 8a.

## Done

`next-app` is done when commits 1a–8b above are in, each one
gated, and the README's `next-app` section describes only what
exists. Report to the owner:

- the commits, including the per-family `page-macros` commits
  (3b–3e) and which families each covered
- the test count from `make test`, and which gates ran on which
  commits (`make windows` / the windows-target check for any
  platform-cfg commit, `make android-check` for 8a/8b) — or an
  explicit statement of any gate not run and why
- the coverage floors: `sqyre-next-app`'s kept, each new file's
  at measured − 2, none lowered
- the audit scenes landed (root, Settings, Macros set, Data
  Editor, palette/logs/prompt) and that the baseline stayed
  empty; the accessible-name walk's result over the completed
  pages
- the Android kit-no-rebuild result and whether the `next`
  flavor APK built
- that the 0d live gate remains deferred and was not claimed
- any question you had to ask, and its answer

## Decisions from the owner questions (2026-12-14)

Each answer records what the owner chose where it differed from
the lean the evidence supported, and where the plan changed to
match. The maps and README are amended in the same change as
this section (the `next-ui` precedent).

1. **Settings right panel — advanced settings for the basic
   ones.** Settles the open Question in `shell.md` (deferred
   2026-12-13, `next-ui` decision 4). Commit 4's page view is
   Left (sections + search) + Centre (basic) + Right (the
   selected basic section's advanced fields). `shell.md` gains
   the rule and loses the Question.
2. **Settings types live in `sqyre-next-persist`** — the lean,
   confirmed. Copied inventory from
   `crates/sqyre-persist/src/settings/`, written fresh for the
   new tree (decision 3), reshaped per commit 1a. Domain keeps
   `RunOptions`, embedded once; `sqyre-ui`'s settings
   presentation is replaced by app view types, not copied.
3. **File format is fresh** — against the lean. `settings.yaml`
   under the `DataDir`, new wire shape, no compatibility shim:
   a copied pre-rewrite file's preferences take the new defaults
   rather than loading key-by-key. Decision 1's rules (unusable
   values kept as written, rows marked, no clamp) hold within
   the new shape, and `settings-preferences.md` gains the
   fresh-shape sentence in the same change. No seal, migration
   or dual reader is built for the old keys — that would be the
   backwards-compatibility shim the rules forbid.
4. **egui stays 0.36** — the lean, confirmed. No bump commit;
   the 0.38 decoupling belongs to the switch-over.
5. **Page order: `page-macros` before `page-settings`** —
   against the lean. Commits 3 and 4 swap: macros completes
   (3a–3i) on the settings store from 1a (persisted sorts,
   `RunOptions`) without the Settings page existing yet;
   Settings follows with its right panel (decision 1). Tabs
   still appear in `shell.md` order as pages land (commit 2).
   README's `next-app` step 3 list is reordered to match (the
   After-each-commit rule would otherwise keep it false).
6. **`Command::Move` is kept and wired** — against the lean.
   Commit 1b makes dispatch move the named action to the
   adjacent slot its path names (no more `Move => {}`), and
   commit 3a wires the tree's keyboard move shortcuts to emit
   the same `Run(path, Move)`; drag keeps `MoveAction`. One
   move, however offered.
7. **Updating is deferred to the switch-over** — against the
   lean. This amends by name `next-run` decision 12 ("lands
   with the milestone that shows updates") and `next-ui`'s
   pointer at `next-app`: no Update port, adapter or settings
   section in this milestone, because at the switch-over the
   kept `sqyre-update` lands on the new ports directly and its
   port belongs there. README's Deferred list records the
   deferral; `next-run.md` itself is left as history, its
   decision 12 superseded by this one.
8. **Android slots are the app-level ones only** — the lean,
   confirmed. Commit 8a creates stop, continue, overlay-run
   and document-pick slots; overlay click/move/context
   handlers are `next-overlay`'s and no placeholder slots are
   created for them.
