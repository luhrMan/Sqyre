# Plan: `next-ui`

This plan builds the `next-ui` milestone ([`../README.md`](../README.md),
section `next-ui`). It is written for an implementer working without the
conversation that made it. Decisions marked *(owner, date)* are settled;
the questions at the end are open and block the commits that need them.

**Status: draft for owner review (2026-12-13). No code lands before the
answers below.**

Scope: two new crates, `sqyre-next-theme` (look as data) and
`sqyre-next-ui` (the renderer, and with overlay the only egui crates in
the new tree, I19). The concrete pages and their view types are
`next-app`'s; this milestone builds the renderer mechanisms and proves
the generic walk on fixture view types shaped like the domain's (the
2026-12-11 spike did exactly this over today's `Visit` tables: all 21
blank action types, 127 fields, each label once — README `next-ui`).

Work only in the new tree, `crates/next/sqyre-next-*`. The derive change
(commit 2) touches `sqyre-next-fields-derive`, also new tree. The old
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
- **One step per commit** (proposed; Q2). `make next` builds
  `sqyre-next-app`, which stays a stub until `next-app` wires the
  renderer in; do not wire it here.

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

## Commits

### 1. `next-ui: the look is theme data, built only in sqyre-next-theme`

Create `sqyre-next-theme` (I16). First inventory today's values —
`theme/tokens.rs` (radii 2/4/6/8, strokes 1.0/1.5/2.0, the accent-wash
palette), `theme/visuals.rs`, `theme/fonts.rs` (families and text
styles), `layout/metrics.rs` (spacing roles), `action_colors.rs` —
and rebuild them as ordered scales: `Space`, `Size`, `Line`, `Radius`,
`Color`, `TextRole`, `Tint`, with private constructors and unit types
for tuning. The theme builds the one `egui::Style` (spacing, visuals,
text styles) and the `FontDefinitions`; `install` applies both once at
startup and on a theme change. Nothing else in the new tree names a
raw size, space, colour, stroke, radius or text style.

Tests: a contrast test (every text/background pair the visuals build
meets its ratio); scale-ordering asserts in the style of today's
`tokens.rs` const asserts. Coverage floor on the crate.

**Blocked on Q1** (whether theme may depend on egui to build the
`Style`, or returns data the ui crate turns into one).

### 2. `next-ui: services, intents, and the View derive`

Create `sqyre-next-ui` with the renderer's vocabulary and no drawing
yet: `Services` (ports traits built once by the app; `Option` only for
capturer/OCR/window focuser; sinks as plain values with no-op impls;
`unavailable()` test-only), `Jobs` (`spawn`/`drain`, wakes the UI — the
one permitted `thread::spawn` site the architecture test allows),
`Path`, `Intent`, `Command`, `Place`, the `View` trait (row, summary,
form), `ViewCx` from `Services`, the `App` trait and `Frame`, and
`run(ShellOptions, app)` (the eframe shell glue: installs the theme,
drives frames, applies intents after each frame).

In `sqyre-next-fields-derive`, add `#[derive(View)]`: its only
attribute is `place`; `Fields` rejects `place`, `View` rejects
`kind`/`output`/`label`/`advanced`/`summary`/`needed`/`skip`, with
trybuild cases for both rejections and for a missing `place` where the
root type needs one.

The headless `test::Harness` (behind `test-support`) lands here over
`egui_kittest`: run frames against a fixture `App`, query by label and
role (AccessKit queries), drive keys and pointer. Screenshots come
with commit 6.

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
raw egui values. Icon source depends on **Q3**.

Tests: Harness fixtures per leaf (labelled, keyboard-operable,
focus-visible); a `Points`/`Measured` conversion table test.

### 5. `next-ui: the walk renders from the type`

The generic walk (I15, I21 hiding, S31): shape → view (struct a block,
enum a choice, `Vec` a list, `ActionTree` a tree, `Option` a toggle,
reference a picker, primitive its widget); depth → place (panels are
egui's plain resizable panels, deeper nodes `Window` surfaces);
`edit(FieldMut)` as one exhaustive match; ignored fields hidden;
groups in cards, advanced in one Advanced block; a field whose service
`ViewCx` lacks shows read-only with its reason. Every saved type's
view is the derived one from commit 2's trait over its `Fields` table —
no per-type renderer code.

Then the list machinery the walk stands on: one `List` for every
growable list (`egui_ltreeview` for grouped lists and the action tree,
`ScrollArea::show_rows` over rows cached at commit for long ones), the
search row with its sort choice and subsequence filter, the row menu,
the Update strip, name sort exactly as `lists.md` states (decision 9),
and `Problems` (decision 10) rendered at path, ancestors, list row and
references. AI/YAML builders share `ui::suggest`, the specs and the
Update strip.

Tests (the README's table tests, via the Harness): every blank action
type, settings group and entity kind renders each editable label once;
a field shows exactly when not ignored; reversing a sort keeps groups,
pinned rows and the selection; the sort choice survives a restart
(driven through a fixture `App` that persists it); a problem at a deep
path marks its ancestors and referencing rows; screenshots of every
audit scene (Q5). Coverage floors on placement and the walk's match
modules.

### 6. `next-ui: the views where drawing is the content`

Hand-written `View` impls only where drawing is the content, treated
by the walk exactly like derived ones: mask painting, search-area and
cell drawing, the Match Check preview (heat map from the search port's
`MatchMap`), the image zoom. Each carries the map citations its screen
map already states (`data-editor-forms.md`, `action-tree.md`).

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
  over the library, General seeding — all `next-app`.
- The overlay: marks surface hosts, grabs, click-effect hosts —
  `next-overlay`. This milestone's `Services` is what it will be
  handed, and its theme is this theme.
- Updating (`next-app`/`next-ui` per decision 12 of `next-run`: the
  Update port lands with the milestone that shows updates — here that
  means the status surface type may be designed now, its port impl in
  `next-app`).
- Any change to the old `sqyre-ui` or the old app.

## Done

`next-ui` is done when commits 1–6 are in, each one gated, and the
README's `next-ui` section describes only what exists. Report to the
owner:

- the commits
- the test count from `make test`
- the contrast-test result and the audit-scene screenshots
- any question you had to ask, and its answer

## Questions for the owner

1. **I19 vs the theme's `Style`.** I19 says egui is a dependency only
   of `sqyre-next-ui`/`sqyre-next-overlay`, enforced by `cargo deny`.
   README step 1 says the theme *builds* the one `egui::Style` and the
   font definitions — which means `sqyre-next-theme` depends on egui
   (types only, no rendering). Amend I19 (and the deny wrappers) to
   admit theme for constructing types, or keep theme egui-free and
   have `sqyre-next-ui` build the `Style` from theme data (the theme
   then owns values and scales, the ui crate owns the egui objects)?
A: What do you recommend? the sqyre-next-ui owning it seems intuitive.
2. **Commit split.** One step per commit (6 commits) as proposed, or
   crate-per-commit with the walk split further (form, then lists)?
   Step 5 is the largest; splitting it is cheap if you prefer smaller
   reviews.
A: prefer smaller reviews
3. **Action icons.** The deferred README question: do the hand-painted
   icons in today's `icons/action.rs` (image-search lens, mouse drag,
   grid) become Phosphor glyphs (`egui-phosphor` 0.14 is already
   pinned), leaving keycap and mouse button custom-drawn — or stay
   hand-painted? Decides commit 4's icon widget.
A: Depends on how much code it is to hand paint these
4. **Open map Questions that touch this milestone** (each is a red card
   in its map today):
   - `action-tree.md`: Else children on files saved before Else could
     be disabled — keep the rule or store Else's state everywhere?
A: what is less code?
   - `action-tree.md`: must Mouse Move's smooth low be ≤ its high?
A: i think so?
   - `data-editor-forms.md`: should a mask say which kind it is
     (image/circle/rect), or does the image still win whenever present?
     (Affects commit 6's hand-written mask view.)
A: what is less code? can this be simplified?
   - `settings-preferences.md`: should every setting keep an unusable
     stored value and mark its row, as the panic key does? (Affects
     the walk's read-only-with-reason rendering.)
A: yes?
   - `shell.md`: what does Settings show in its right panel?
     (Mostly `next-app`; affects the `Place` examples only.)
A: not sure yet
   - `shell.md`: should Variables refuse a non-number initial value
     for a Number variable? (`next-app` owns it; noted here so the
     walk's field validation is not designed against the wrong rule.)
A: yes?
5. **Audit scenes.** README's Enforced-by ends with "screenshots of
   every audit scene". Which scene list is canonical — the old
   layout-audit baseline (128 findings, `next-app` owns emptying it) —
   and do next-ui's screenshots replace it scene-for-scene, or start
   from the maps' examples?
A: new one
6. **egui version.** Stay on 0.36 for this milestone (the spike, the
   pinned `egui_ltreeview` 0.9 and `egui_kittest` 0.36 all target it),
   with a 0.37 bump (ltreeview 0.10) as its own later commit — or bump
   first? Proposed: stay.
A: stay for now
7. **Harness gating.** `sqyre_next_ui::test` behind the `test-support`
   feature (so `next-app`'s tests can use it as a dev-dependency),
   never enabled by a normal dependency — the `make check` script
   already fails if one does. Confirm.
A: what is your recommendation?
