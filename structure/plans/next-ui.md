# Plan: `next-ui`

This plan builds the `next-ui` milestone ([`../README.md`](../README.md),
section `next-ui`). It is written for an implementer working without the
conversation that made it. Decisions marked *(owner, date)* are settled.

**Status: questions answered (owner, 2026-12-13; evidence in
[Decisions](#decisions-from-the-owner-questions-2026-12-13)). One item
remains deferred: the Settings right panel (decision 4) belongs to
`next-app` and blocks nothing here. Start with the vertical slice
(commit 0), whose exit gate decides whether the rest of this plan
proceeds as written or pivots (see its pivot criteria).**

Scope: two new crates, `sqyre-next-theme` (look as data) and
`sqyre-next-ui` (the renderer, and with overlay the only egui crates in
the new tree, I19). The concrete pages and their view types are
`next-app`'s; this milestone builds the renderer mechanisms and proves
the generic walk on fixture view types shaped like the domain's (the
2026-12-11 spike did exactly this over today's `Visit` tables: all 21
blank action types, 127 fields, each label once — README `next-ui`).

Commit 0 (the vertical slice, owner, 2026-12-13) comes before the rest:
it builds final-form subsets of the theme, the renderer and
`next-app`'s Macros page (one action family), wires the library and one
launch site, and runs a copied owner macro live on X11 through the new
executor and adapters. The slice is not a throwaway prototype and adds
no interim code: each slice commit lands the first increment of the
crate and step it belongs to, in final form, and commits 1–6 complete
what the slice started without redoing it. Its gate exists so the
walk's riskiest assumptions (depth → place, tree drag and drop,
Path-as-Id widget state, live input) are proven on a real page before
the remaining renderer and pages are built on them.

Work only in the new tree, `crates/next/sqyre-next-*`. The derive change
(commit 2) touches `sqyre-next-fields-derive`, also new tree. The slice
(commit 0) and the decisions below also touch `sqyre-next-app` (the
slice's app wiring and MacroLookup/RunCatalog, pulled forward from
`next-app`) and `sqyre-next-validate` (two checks, decisions 4). The old
`sqyre-ui` is frozen: read it as the inventory of today's values and
behaviours, never change it and never depend on it.

## Before you start

Read these files first:

- [`AGENTS.md`](../../AGENTS.md) and [`crates/AGENTS.md`](../../crates/AGENTS.md): errors, logging, clippy, `#[cfg]` and git rules
- the UI Example Maps, which are the source of truth for behaviour:
  [`surfaces.md`](../../docs/examples/ui/surfaces.md),
  [`layout.md`](../../docs/examples/ui/layout.md),
  [`lists.md`](../../docs/examples/ui/lists.md),
  [`fields.md`](../../docs/examples/ui/fields.md),
  [`entities.md`](../../docs/examples/ui/entities.md),
  [`shell.md`](../../docs/examples/ui/shell.md),
  [`action-tree.md`](../../docs/examples/ui/action-tree.md),
  [`settings-preferences.md`](../../docs/examples/ui/settings-preferences.md),
  [`data-editor-forms.md`](../../docs/examples/ui/data-editor-forms.md),
  [`action-logs.md`](../../docs/examples/ui/action-logs.md),
  [`recording-input.md`](../../docs/examples/ui/recording-input.md)
- the new code you build on:
  - `sqyre-next-domain`: `FieldMut`/`FieldRef` (kind-carrying), `EntityId<K>`, `NameKey`, drafts' dirty measure
  - `sqyre-next-fields-derive`: `#[derive(Fields)]`, its trybuild cases in `sqyre-next-domain/tests/derive_fields.rs`
  - `sqyre-next-ports`: the services `Services` wraps, `diag`
  - `sqyre-next-bridges`: `Fired`, the status values the UI reads
  - `sqyre-next-persist`: `ChangeReport` (the one report the Problems store consumes, I3)
  - `sqyre-next-app/tests/architecture.rs`: `NEXT_CRATE_LAYER_EDGES`, the egui and unsafe locks
  - `crates/next/clippy.toml`: the raw-egui bans the renderer must route around
- old-tree reference only (values and behaviour to inventory, not to copy):
  - `crates/sqyre-ui/src/theme/`: `tokens.rs` (palette, radii, strokes), `visuals.rs` (the one dark visuals), `fonts.rs` (families, text styles, `install_fonts`), `action_colors.rs`
  - `crates/sqyre-ui/src/layout/metrics.rs`: today's spacing roles
  - `crates/sqyre-ui/src/layout/`, `widgets/`, `pickers/`: today's surfaces, lists, leaf controls and their tests
  - `crates/sqyre-ui/src/widgets/test_util.rs` and the kittest suites under `widgets/`: the headless patterns the Harness replaces
  - `crates/sqyre-app/src/shell/`: how the old shell installs fonts/visuals and opens pages

## Rules for every commit

These are the rules of [`next-run.md`](next-run.md), and they still
apply:

- **Gate.** `make fmt && make check && make test` must pass on the tip,
  run through `ctx_execute`. `make windows` does not compile the new
  tree (its dist build is the old app), so also
  `cargo check -p sqyre-next-theme -p sqyre-next-ui --target x86_64-pc-windows-gnu`
  for any commit touching platform cfg in the new crates (there should
  be almost none: the renderer is OS-neutral). Android does not build
  the renderer; `make android-check` is unaffected until `next-app`.
- **Coverage.** Never lower a floor. Add a floor for each file this plan
  names (theme crate, `surface/`, the walk's match modules, placement),
  set to the measured value minus 2 points.
- **Git.** Author and committer are the repo owner, with no AI
  attribution. Subjects read `next-ui: <what is now true>`.
- **Errors.** `thiserror` enums, causes kept with `#[source]`; no
  `String` payloads (I12). `run`'s error (`RunError`) is typed.
- **No globals (I9), no app state in egui memory.** Widget state lives
  in egui's memory under the node's `Path`; app state lives in the
  app's view state. The clippy bans on `Context::data` / `Ui::data` are
  already on.
- **Locks arrive with the code.** Each new crate's row in
  `NEXT_CRATE_LAYER_EDGES`, its `cargo deny` wrappers rows,
  `#![forbid(unsafe_code)]`, its `clippy.toml` repeats of the parent
  bans, and the `deny(clippy::wildcard_enum_match_arm)` in `surface/`
  and the walk's match modules land in the commit that creates the
  code they guard.
- **Tests** are headless through the Harness (commit 2): no display,
  portal or `/dev/input`. A behaviour the maps state gets a table-test
  row or a test cited as `Test: <path>::<fn>` (rows may be cited by
  name, README step 6). What egui's own containers do (dismissal, layer
  order, modal blocking, sizing, scrolling) gets **no** map rule and
  **no** test of ours (owner, 2026-12-12).
- **Smaller reviews** (owner, 2026-12-13; decision 2 below). One step
  per commit, and step 5 splits into 5a (the form walk), 5b (lists,
  search row, menus, Update strip) and 5c (Problems, placement,
  audit-scene screenshots). `make next` builds `sqyre-next-app`: a stub
  until slice commit 0c wires the Macros page in, then the slice app;
  the remaining pages stay `next-app`'s.

## Owner decisions (do not re-ask)

From the README's `next-ui` section, all owner, 2026-12-12 unless noted:

1. **Four surfaces, egui's own containers.** Tooltip / Popup / Prompt /
   Window over `Tooltip`, `Popup`+`menu`+`ComboBox`, `Modal`, `Window`
   as egui ships them. Esc closes the top in egui's layer order; a page
   change closes surfaces first. The layer adds nothing beside opening,
   closing, keys and sizing.
2. **Depth → place, by node.** Left panel, centre, right panel, deeper
   `Window`. Depth counts nodes, not fields. No floating edit tip, no
   picker taking over a panel. Panels are plain resizable egui panels;
   only open/closed persists.
3. **Path → identity.** Segments are `EntityId<K>`s, flat; a rename or
   move changes no path; the path *is* the egui `Id`.
4. **Two edit kinds.** Entities edit a `Draft<T>` saved by the Update
   strip as one commit; settings are live and save when settled.
5. **The walk reads, never computes.** Derived data (tree rows, the
   problems index, sorted orders, dirty flags) arrives through `Root`
   from `next-app`; intents apply after the frame; a draft change emits
   `Edited(path)`.
6. **Trees are `egui_ltreeview`** (already pinned 0.9 for egui 0.36,
   whitelisted in `architecture.rs`): rows, keys, drag and drop are
   its. An Else drop becomes a `TreeNodeRef::ElseFolder` slot, never a
   domain id.
7. **One widget per field kind**, private to `widgets/`;
   `edit(FieldMut)` is one exhaustive match. Ignored fields are hidden
   (I21). Groups are cards; advanced groups one Advanced block.
8. **Placement is the renderer's.** `New` in the search row, commands
   in the row menu, Save/Revert in the Update strip naming what they
   save, Undo/Redo left of the right-panel toggle. Search row, row
   menu and Update strip are renderer types the app cannot name.
9. **Name sort and filtering** per `lists.md`: A–Z/Z–A by `NameKey` in
   the search row, saved per list; pinned rows stay pinned; the listed
   own-order lists show no sort; every filter is a case-folding
   subsequence; the palette ranks nothing.
10. **Problems is the only report API** (I3, I17): one session store,
    icons at the path, its tree ancestors, its list row and every
    reference; warnings dismiss, errors stay; a new problem pops its
    tooltip once.
11. **`#[derive(View)]`** lives in `sqyre-next-fields-derive`, its only
    attribute is `place`, and each derive rejects the other's
    attributes (trybuild). The `App` trait takes one borrow
    (`frame() -> Frame`), never `root()` beside `cx()`.
12. **Jobs is the only way the UI starts background work** (S20);
    `Services::unavailable()` exists only under
    `cfg(any(test, feature = "test-support"))`; `Option` services only
    where a platform may lack the capability.

The questions at the end are answered under
[Decisions](#decisions-from-the-owner-questions-2026-12-13) (owner,
2026-12-13). In short: the theme stays egui-free and `sqyre-next-ui`
builds the one `egui::Style` and font definitions from theme data (1);
reviews stay small, with step 5 split 5a/5b/5c (2); the three
hand-painted action icons stay hand-painted (3); the map questions are
settled one by one (4); audit scenes are a new list, not the old
128-finding baseline (5); egui stays 0.36 through this milestone (6);
the test `Harness` sits behind `test-support` (7); and the vertical
slice (commit 0) goes first, with its exit gate (below).

## Commits

Commits 1–6 below complete what the slice (commit 0) started: where
the slice landed a subset, the later commit extends it in final form
and does not redo it.

### 0. Vertical slice: one real page, one live run (owner, 2026-12-13)

Before commits 1–6 are completed for every page, prove the walk on the
Macros page with one action family (the Image Search family: it
exercises detection fields, the targets list, a reference picker and
the search port), wired to the real library and runnable live. Four
commits, each gated, each the final-form first increment of its crate:

- **0a. Theme subset + renderer vocabulary.** The theme scales the
  Macros page needs (commit 1's types, subset of the inventory) and
  `sqyre-next-ui`'s `Services`, `Jobs`, `Path`, `Intent`, `App`/`Frame`,
  `ViewCx` and the `#[derive(View)]` change (commit 2's content, subset
  of widgets). `run` builds and installs the `egui::Style` and font
  definitions from theme data (decision 1). The `test::Harness` lands
  here, behind `test-support` (decision 7), with its smoke tests.
- **0b. Surfaces and leaf widgets the page needs.** Tooltip, Popup and
  Window (Prompt only if a confirm on this page needs it) over egui's
  containers (commit 3's subset), and leaf widgets for the field kinds
  this family uses (commit 4's subset): text, number-in-range,
  choice/enum, toggle, reference picker entry. The hand-painted action
  icons (decision 3) paint through the same `Pen` path they will keep.
- **0c. The walk on the Macros page + app wiring.** The form walk
  (commit 5a's mechanism) rendering the macro list, the action tree
  (`egui_ltreeview` rows and drag and drop), and the chosen family's
  form in the right panel; `next-app`'s root value, intent dispatcher,
  derived-data cache, and drafts for this page; `MacroLookup` and
  `RunCatalog` implemented over a `Library` snapshot (pulled forward
  from `next-app`, decision 4 in `next-run.md`); General seeding
  applied through a `LibraryHandle` commit at startup when absent
  (the open item in the README's `next-run` step 4 — seeding values
  come from domain's well-known constants, never a direct library
  edit, I1); one launch site (the toolbar Run) calling
  `RunKit::launch`. `make next` now runs this page; the other pages
  do not exist yet and are not stubbed with interim UI.
- **0d. Live gate.** Copy the owner's `~/.sqyre` into `~/.sqyre-next`
  and run `sqyre-next` on X11 (Wayland too when available): load the
  library, open a macro that uses the slice family, edit and save it
  as one commit, drag an action in the tree, and run it end to end
  through the adapters (native input, capture, search), checking the
  marks surface. Hand-fix only the copied forms the slice loads in
  the YAML Builder; count them — the count sizes the deferred
  converter (`structure/README.md`, Deferred) and belongs in the
  commit message. Headless: Harness fixtures for the page (render,
  edit, Save round-trip, rename keeps selection), a frame-cost check
  on a large macro from cached rows (the spike's claim, on the real
  walk), and a screenshot of the page as the first new audit scene
  (decision 5).

**Exit gate.** The slice passes 0d live on X11, and the Harness
fixtures pass headless. Then commits 1–6 proceed.

**Pivot criteria.** Stop and ask the owner before continuing if any
of these does not fit, rather than working around it:

- the walk needs per-type renderer code for this page's fields beyond
  the hand-written drawing views commits allow, or the picker/drag
  behaviour cannot be had from `egui_ltreeview` and the four surfaces;
- a live run through the new executor and adapters cannot run the
  copied macro (input, capture or search parity fails), or the marks
  surface cannot be shown;
- a frame on a large macro recomputes derived data or clones the
  library (I15's test), or widget state under `Path` loses selection,
  drafts or open surfaces across a rename or move.

A pivot keeps the new domain, persist, ports, bridges and executor
(they stand on their headless tests) and re-decides the UI strategy —
for example porting today's widgets onto the new theme and ports
instead of completing the generic walk. What it must not do is quietly
grow a second UI mechanism beside the walk.

### 1. `next-ui: the look is theme data, built only in sqyre-next-theme`

Create `sqyre-next-theme` (I16). First inventory today's values —
`theme/tokens.rs` (radii 2/4/6/8, strokes 1.0/1.5/2.0, the accent-wash
palette), `theme/visuals.rs`, `theme/fonts.rs` (families and text
styles), `layout/metrics.rs` (spacing roles), `action_colors.rs` —
and rebuild them as ordered scales: `Space`, `Size`, `Line`, `Radius`,
`Color`, `TextRole`, `Tint`, with private constructors and unit types
for tuning. The theme is egui-free (decision 1): it owns the values and
scales — spacing, visuals colours, text-style roles, and which font
variants the ui crate loads, said in theme types — and names no egui
type. Nothing else in the new tree names a raw size, space, colour,
stroke, radius or text style. (Slice commit 0a may have created the
subset of these scales the Macros page needs; this commit completes
the inventory and does not redo them.)

Tests: a contrast test computed from the theme's own colour values
(every text/background pair meets its ratio, no egui needed);
scale-ordering asserts in the style of today's `tokens.rs` const
asserts. Coverage floor on the crate.

### 2. `next-ui: services, intents, and the View derive`

Create `sqyre-next-ui` with the renderer's vocabulary and no drawing
yet: `Services` (ports traits built once by the app; `Option` only for
capturer/OCR/window focuser; sinks as plain values with no-op impls;
`unavailable()` test-only), `Jobs` (`spawn`/`drain`, wakes the UI — the
one permitted `thread::spawn` site the architecture test allows),
`Path`, `Intent`, `Command`, `Place`, the `View` trait (row, summary,
form), `ViewCx` from `Services`, the `App` trait and `Frame`, and
`run(ShellOptions, app)` (the eframe shell glue: builds the one
`egui::Style` and `FontDefinitions` from theme data and installs them
once at startup and on a theme change — decision 1 — drives frames,
applies intents after each frame).

In `sqyre-next-fields-derive`, add `#[derive(View)]`: its only
attribute is `place`; `Fields` rejects `place`, `View` rejects
`kind`/`output`/`label`/`advanced`/`summary`/`needed`/`skip`, with
trybuild cases for both rejections and for a missing `place` where the
root type needs one.

The headless `test::Harness` (behind `test-support`, decision 7) lands
here over `egui_kittest`: run frames against a fixture `App`, query by
label and role (AccessKit queries), drive keys and pointer. Screenshots
come with commit 5c (the first arrives with the slice, 0d).

Tests: trybuild for the derives; Harness smoke tests (a fixture frame
renders, queries find labelled controls, an intent round-trips).
Coverage floor on the crate skeleton.

### 3. `next-ui: four surfaces over egui's containers`

`Surface` and `SurfaceKind` with exhaustive matches
(`deny(clippy::wildcard_enum_match_arm)` in `surface/`): Tooltip,
Popup (incl. menu and combo), Prompt (incl. the recorder modal, which
takes every key), Window. Each kind is the plain egui container used
as egui ships it — opening, closing, keys, layer order and size are
egui's. Esc handling and page-change closing go through egui's layer
order, not a home-grown stack (S36). Raw `Window`/`Popup`/`Modal`/
`Area` appear only here (the clippy bans already say so).

Tests: one Harness fixture per kind (opens, takes keys only while top,
closes on Esc/outside press — asserted only where Sqyre decides, per
the decision above); the recorder Prompt takes every key.

### 4. `next-ui: drawing, units, and the leaf widgets`

`widgets::drawn` with a `Pen` (S38: styling lives in one place);
`Measured` and sealed `Points` for sizes; `Repaint::{Tick, At}` and
`Waker` (S39: repaint and widget state per call site goes away — state
is typed and keyed by `Path` in egui's memory); one texture store.
Leaf controls private to `widgets/`, one per need: Button (text, icon,
chip, menu), TextEdit, Checkbox, number entry (the banned raw
`DragValue`'s replacement), combo/enum choice, toggle, pill, spinner,
image view — each returning/editing through the walk's vocabulary, not
raw egui values. Action icons: glyph actions use Phosphor glyphs as
today; the three hand-painted ones stay hand-painted through the `Pen`
path (decision 3).

Tests: Harness fixtures per leaf (labelled, keyboard-operable,
focus-visible); a `Points`/`Measured` conversion table test.

### 5a. `next-ui: the walk renders a form from its type`

The generic form walk (I15, I21 hiding, S31): shape → view (struct a
block, enum a choice, `Vec` a list, `ActionTree` a tree, `Option` a
toggle, reference a picker, primitive its widget); depth → place
(panels are egui's plain resizable panels, deeper nodes `Window`
surfaces); `edit(FieldMut)` as one exhaustive match; ignored fields
hidden; groups in cards, advanced in one Advanced block; a field whose
service `ViewCx` lacks — or whose stored settings value is unusable
(decision 4) — shows read-only with its reason. Every saved type's view
is the derived one from commit 2's trait over its `Fields` table — no
per-type renderer code. (The slice's 0c landed this mechanism for one
family; this commit completes it for every blank type.)

With it, in `sqyre-next-validate`: the Mouse Move smooth-order check
(smooth low at most smooth high, only while Smooth is on — decision
4), so the walk shows it as a `Problem` like every other check.

Tests (via the Harness): every blank action type, settings group and
entity kind renders each editable label once; a field shows exactly
when not ignored. Coverage floors on the walk's match modules.

### 5b. `next-ui: one list, its search row, menus and Update strip`

The list machinery the walk stands on: one `List` for every growable
list (`egui_ltreeview` for grouped lists and the action tree,
`ScrollArea::show_rows` over rows cached at commit for long ones), the
search row with its sort choice and subsequence filter, the row menu,
the Update strip, name sort exactly as `lists.md` states (decision
9). AI/YAML builders share `ui::suggest`, the specs and the Update
strip.

Tests: reversing a sort keeps groups, pinned rows and the selection;
the sort choice survives a restart (driven through a fixture `App`
that persists it); a field whose service is lacking stays read-only
with its reason. Coverage floor on placement.

### 5c. `next-ui: problems land on their paths, audit scenes screenshot`

`Problems` (decision 10) rendered at the path, its tree ancestors, its
entity's list row and every reference, with the dismissal and
pop-once rules. The new audit-scene list (decision 5): Harness
fixtures named for the maps' examples and pages, screenshots for
every scene, and a new baseline that starts empty — a new finding
fails, nothing is carried over from the old 128-finding baseline.

Tests: a problem at a deep path marks its ancestors and referencing
rows; screenshots of every audit scene.

### 6. `next-ui: the views where drawing is the content`

Hand-written `View` impls only where drawing is the content, treated
by the walk exactly like derived ones: mask painting, search-area and
cell drawing, the Match Check preview (heat map from the search port's
`MatchMap`), the image zoom. Each carries the map citations its screen
map already states (`data-editor-forms.md`, `action-tree.md`). The mask
view branches on the one question the catalog already answers — does
this mask have an image file (`RunCatalog::mask_file`, the query the
executor uses)? While it does, the image wins and the shape geometry
is not shown; removing the image falls back to the shape settings,
which stay stored (decision 4 — no kind is stored on the mask).

Tests: Harness fixtures per drawing view (the interaction-testing
cookbook: hover, drag, keys), cited from their maps.

## After each commit

Update `structure/README.md` `next-ui` to say what is now true, which
type or test enforces it, and what moved to `next-app`. Keep
`**Enforced by**` true at every point. If `AGENTS.md`, `crates/AGENTS.md`
or a skill's guidance tables changed (surface/layout helpers now point
at `sqyre-next-ui`), update them in the same commit.

## Not in this milestone

- The app itself: root value, derived-data caches, intent dispatcher,
  drafts and view state, the pages (`page-root`, `page-settings`,
  `page-macros`, `page-data`, `page-shell`), `MacroLookup`/`RunCatalog`
  over the library, General seeding — all `next-app`, except the
  slice's first increments (0c), which land there early and are
  completed, not redone, by `next-app`.
- The overlay: marks surface hosts, grabs, click-effect hosts —
  `next-overlay`. This milestone's `Services` is what it will be
  handed, and its theme is this theme.
- Updating (`next-app`/`next-ui` per decision 12 of `next-run`: the
  Update port lands with the milestone that shows updates — here that
  means the status surface type may be designed now, its port impl in
  `next-app`).
- Any change to the old `sqyre-ui` or the old app.

## Done

`next-ui` is done when the slice (commit 0) passed its live gate and
commits 1–6 (with 5 split 5a/5b/5c) are in, each one gated, and the
README's `next-ui` section describes only what exists. Report to the
owner:

- the commits, including the four slice commits
- the slice's live-gate result (0d): what ran on X11, how many copied
  owner forms needed hand-fixing, and whether any pivot criterion
  fired
- the test count from `make test`
- the contrast-test result and the audit-scene screenshots
- any question you had to ask, and its answer

## Decisions from the owner questions (2026-12-13)

Each answer records the owner's lean and, where the lean was
conditional ("what is less code?"), the measurement that settles it.
The maps carry the behaviour consequences; this section is the
record of why.

1. **I19 vs the theme's `Style` — the theme stays egui-free.**
   `sqyre-next-ui` builds the one `egui::Style` and the
   `FontDefinitions` from theme data and installs them (commit 2's
   `run`). The theme owns values, scales and text-style roles, which
   font variants to load being said in theme types. I19 and the
   `cargo deny` wrappers stand as written; no egui dependency is
   admitted to the theme. (The README's I16 row and `next-ui` step 1
   are worded to match.)
2. **Commit split — smaller reviews.** One step per commit, step 5
   split into 5a (form walk), 5b (lists, search row, menus, Update
   strip) and 5c (Problems, placement, audit scenes), plus the
   slice's four commits (0a–0d) before commit 1.
3. **Action icons — the three hand-painted ones stay hand-painted.**
   Measured in today's `icons/action.rs` (461 lines): the image-search
   painter is 37 lines, mouse drag 19, grid 12 — about 70 lines with
   their helper, sharing the stroke sizing and `Pen` path the
   custom-drawn mouse button and keycap already need, so switching
   saves only those lines. Phosphor (0.14, already pinned) has no
   picture-frame-with-lens glyph and no mouse-with-motion-trails
   glyph — `MAGNIFYING_GLASS`, `MOUSE`, `GRID_FOUR`/`SQUARES_FOUR` are
   different pictures — and the lens painter carries a tuned
   hollow-at-fractional-scale behaviour with its own test. Glyph
   actions keep their Phosphor glyphs as today; commit 4's icon
   widget paints the three through `Pen`.
4. **Open map Questions — settled as follows** (each map's Questions
   section is amended in the same change as this plan):
   - **Else on files without its flag: keep the rule.** A saved action
     whose Else already has children stays enabled. It is already
     implemented once, in the new domain
     (`Action::else_folder_visible`: unset shows Else only when it has
     children), and the executor already gates on that one method, so
     the walk adds no code of its own. Storing Else's state on every
     action would relocate the same special case to load-time
     normalisation and churn the wire format and golden fixtures for
     no behaviour gain; dropping the case would hide the Else children
     of pre-flag files until re-enabled.
   - **Mouse Move smooth low ≤ high: yes, while Smooth is on.** The
     check lives in `sqyre-next-validate` (with 5a) as a field problem
     on the low field, following the fields map's "must be between"
     rule; while Smooth is off both fields are unused — hidden,
     unchecked, kept (I21). Today's platform fallback (Linux takes
     the low when high < low; Windows ignores both for duration)
     stays as the runner's behaviour for values loaded before the
     check existed, but such a macro no longer validates clean.
   - **Masks: no stored kind; the image still wins.** A mask keeps its
     rectangle/circle shape settings and its optional image file;
     while the image file exists it is the mask, and removing it falls
     back to the shape settings, which stay stored. Storing a kind
     (image included) as a third shape value could not hold both the
     image and the fallback shape, and classifying legacy masks would
     need a load-time file scan plus op coupling when the image is
     set or removed — more code, in persist, for every consumer. The
     one consumer that branches today already asks the catalog
     (`mask_file`, the same query the executor runs); commit 6's
     hand-written mask view asks it too and hides the geometry while
     an image is set ([data-editor-forms.md](../../docs/examples/ui/data-editor-forms.md),
     Masks).
   - **Settings unusable values: yes, every setting.** A stored value
     that cannot be used — a number outside its range, an unknown
     choice, an unknown key name — loads as written, its row shows
     why, and a later save elsewhere does not rewrite it; choosing a
     usable value replaces it. This generalises the panic-key rule
     and matches how action fields keep and mark out-of-range values.
     Two consequences the implementer must honour: the new settings
     types (copied into the new tree by `next-app`) get **no
     clamp-on-load** — today's `clamp()` on load and save goes away,
     the effective value clamps through `Bounded` at the point of use,
     and the walk renders such a row read-only-with-reason until the
     user sets a usable value (5a); and settings decode retains an
     unknown choice word per field instead of failing the file (the
     deliberate exception to the fields map's choice rule, which
     governs macro and program files). Round-trip test: an unusable
     settings file loads, marks its rows, and saves back unchanged
     until a value is fixed.
   - **Settings right panel: deferred to `next-app`.** Still open in
     `shell.md`; the owner's lean is advanced settings for the basic
     ones. It affects only `page-settings`' `Place` examples, so it
     blocks neither the slice nor 5a, and no fixture may invent
     content for it.
   - **Number variables: yes, refuse.** A declared Number variable
     whose initial value is non-empty and not a number (integer or
     decimal) is a validation error on that variable: the macro loads
     and saves, the Variables row shows the problem, and the macro
     does not run until the value is fixed. An empty initial value
     stays allowed (no starting value). Text and Auto variables are
     unaffected. The check lives in `sqyre-next-validate`; the
     Variables view shows it. It lands with `next-app`'s
     `page-macros` variables (not the slice's first family), and the
     walk needs no special case: the value field carries the problem
     like any other field check.
5. **Audit scenes — a new list.** Scenes are Harness fixtures named
   for the maps' examples and pages (`sqyre-next-ui` tests, 5c; the
   first is the slice page, 0d), with a new baseline that starts
   empty. The old layout-audit baseline (128 accepted findings) is
   not carried over scene-for-scene; `next-app`'s "audit baseline
   empty" then means the new baseline stays empty and a new finding
   fails the test.
6. **egui version — stay on 0.36 through this milestone.** The spike,
   `egui_ltreeview` 0.9 and `egui_kittest` 0.36 all target it. A bump
   to 0.37 (ltreeview 0.10) is its own commit after `next-ui` and
   before the switch-over, gated by `make windows` and
   `make android-check`.
7. **Harness gating — confirmed as proposed.** `sqyre_next_ui::test`
   sits behind the `test-support` feature (one of the only two
   features the skeleton allows new crates); `next-app` enables it
   only as a dev-dependency, never a normal dependency, which the
   `make check` feature scan already fails on. `cfg(test)` alone
   cannot serve cross-crate tests, so the feature is the mechanism.
