# Plan 5: UI from types

Status: in progress (done: clippy bans on raw `DragValue` and `ComboBox`,
`841af1e2`). Supersedes step 12 of
[`one-field-table.md`](../docs/plans/one-field-table.md) and its "editor keeps
hand-written layout".

**End state** (I15, I16, I17, I18, I19): the type of each value decides its
view. The spec comes from the type (plan 1); the whole UI is one walk over
the app's root value; `sqyre-ui` is the only code that draws, and the app
writes types, a dispatcher and the data widgets ask for. Screens are not
code.

## Fixes

- **S21** (Low) Three status surfaces (the `Problems` store is plan 4's).
- **S30** (Med) CRUD spread over a dozen surfaces with different rules and undo (the ops and history are plan 2's).
- **S31** (Med) The call site picks the widget for a value (~25 field helpers).
- **S32** (Low) Layout rules are conventions; 128 accepted audit findings.
- **S33** (Med) Each Data Editor tab writes its own form lifecycle over string drafts.
- **S35** (Low) Spacing and sizes are literals per call site.
- **S36** (Med) Each surface implements dismissal, keys and sizing itself.
- **S37** (Low) Example Maps organized by history, not building block.
- **S38** (Med) Colours, strokes, text and drawn widgets styled per call site.
- **S39** (Med) Repaint and widget state picked per call site.
- **S40** (Med) egui is a dependency of every UI crate.

## 1. The tree

```rust
// sqyre-app: the root
#[derive(Fields)]
struct Sqyre<'a> {
    #[field(place = Toolbar)] run: &'a RunState,
    #[field(place = Toolbar)] undo: UndoState,
    #[field(place = Status)]  problems: &'a Problems,
    #[field(place = Pages)]   page: Page<'a>,
}
#[derive(Fields)]
enum Page<'a> { Macros(MacroPage<'a>), Data(DataPage<'a>), Settings(&'a mut Settings) }

// sqyre-ui: its whole public surface
pub fn run(options: ShellOptions, app: impl App) -> Result<(), RunError>; // window, theme, startup
pub trait App {
    fn root(&mut self) -> Root<'_>;            // this frame's tree, drafts included
    fn apply(&mut self, intents: Vec<Intent>);  // the dispatcher
    fn cx(&self) -> &dyn ViewCx;                // names of a kind, images, capture, Jobs
}
pub enum Intent { Select(Path), Open(Path), Close(Path), Run(Path, Command), Confirm(Path) }
```

- **Shape → view.** A struct is a block of its fields, an enum a choice and
  its variant's view, a `Vec` a list, an `ActionTree` a tree, an `Option` a
  toggle and its value, a reference a picker, a primitive its one widget.
  Each type has three presentations from the same fields: row, summary
  (tips, pills) and form.
- **Depth → place.** A page's first level is the left panel, the selected
  node the middle, its selected child the right; deeper nodes open as
  surfaces. Root fields name a shell slot (`Toolbar`, `Status`, `Pages`).
- **Path → identity.** A path (field key, `NameKey`, row id) keys widget
  ids, renderer state, selection, drafts, open surfaces and problem scopes.
  There are no hand-written ids; a rename moves the state under its path in
  the same apply.
- **State and intents.** Library data changes only by commit (plan 2);
  settings by their write-back; session data (runs, problems, logs) is
  written by services and read-only to the UI; view state is selection,
  drafts, open surfaces, queries and expansion. Drafts are edited in place;
  everything else is an intent, applied after the frame, so nothing borrows
  the library mutably while it paints. Only the visible part of the tree
  renders.

## 2. Commands where the type puts them

Each node offers its commands: its entity kind's `COMMANDS` (plan 2), its
type's own (Run, Stop, Record on a macro), Save and Revert on a draft, Undo
and Redo at the root. One placement rule puts them (its map: `commands.md`):

- A collection's `New` goes in its list's search row. Every growable list
  has one: panel lists, the macro tree (Add Action, Add else), `Rows`
  fields, icon variants, tags.
- A row's commands go in its row menu.
- A draft's Save and Revert go in the Update strip of whatever shows it:
  the left, middle or right floating panel, or a floater's header (the
  action edit tip).
- Undo and Redo go left of the right panel toggle.
- Shortcuts and the palette (the commands reachable from the selection)
  emit the same `Run` intent on the focused panel's selection.

So Settings has no Update strip (it has no draft), and a picker opened from
a draft leaves the strip where it was. **By type:** the search row, row
menu and Update strip are renderer types that only `List`, list rows and
the shell or a `Surface` construct; their items take a `Command`, whose
label and icon come only from `Command`; the app cannot name any of them.

## 3. One widget per kind

- `edit(spec, FieldMut)` is one exhaustive match over `FieldKind`: text,
  number, number expression, bounded, percent (slider), bool, enum, key and
  keys (with record), coordinate (preview and pick), window, mouse button,
  press, variable reference and value, entity reference (picker), `Rows`,
  strings, and the image tools (image, image with rectangles, mask paint,
  screen pick, area capture), which cover the atlas, search areas,
  previews and the logs gallery. A new kind without a widget does not
  compile; leaf controls are private to `widgets/`.
- **The walk** hides ignored fields (plan 1), puts each group in one card
  and advanced groups in one Advanced block last (never nested), and shows
  each field's problem icon. A widget whose service `ViewCx` lacks shows
  the field read-only with a reason.
- **One `List`** for every growable list: search row (filter, sort from
  `list-sort.md`, the list's New), `ListView` body, row menus. A `Rows`
  field is a `List` whose rows the walk recurses into.
- **The builders** share everything but their input: the AI reply opens in
  the YAML builder, `@` tokens and YAML completions read one `ui::suggest`
  built from the specs, the AI prompt lists each action's fields from its
  spec, Apply is the Update strip's Save, and both report through
  `Problems`.
- **Problems at their paths** (its map: `problems.md`, step 1). The
  renderer shows a problem icon (error beats warning; tooltip lists them)
  beside the node at its path and beside every node that refers to it (a
  macro's list row, play button, hotkey chip, overlay buttons, Run Macro
  actions); app-wide problems show on one status icon in the right panel's
  bottom toolbar (floating bottom-right while collapsed). Warnings dismiss;
  errors stay while their cause holds. A new problem pops its tooltip once
  from the widget it came from, or from the status icon if that widget is
  not shown.

## 4. Surfaces

One `Surface` type. Its kind follows from what opened it, and decides, in
one exhaustive match each, how it opens, who gets the keys, what closes it,
whether it pins and how it sizes (its map: `surfaces.md`):

| Opened by | Kind | Keys | Closes on | Sizes to |
|-----------|------|------|-----------|----------|
| Help or elided text | Hover tip | no | pointer leaves | content, held |
| A summary on hover (click pins) | Tip | when pinned | leave; pinned: outside press, Esc | content, held |
| An enum, suggestion or button popup | Popup | while open | outside the family, Esc, a pick | content, capped |
| A row menu | Menu | while open | outside press, Esc, a pick | content |
| A reference field | Picker | while on top | Esc, ✕, parent closing, page change | the right panel |
| A command that needs a confirm | Prompt | always | its buttons; Esc is Cancel | content, capped |
| A record button | Recorder | every key | its own Save / Cancel | content |
| A node deeper than the right panel | Floater | while on top | Esc, ✕ | content, capped |

A surface opened from another is its child: children keep their parent
open, close with it, and an outside press is outside the whole family
(`dismissal.md`). Only the top surface's `Keys` carries Esc, Enter and
activation keys, so shell shortcuts are one check; Esc steps back once
(clear a query, then close). Showing another page closes its surfaces
first. The app never names a kind: `Open(Path)` is enough.

## 5. The renderer and the look

- **`sqyre-theme`** (crate from plan 4) is the look as data. `Space`,
  `Size`, `Line`, `Radius`, `Color` (palette roles), `TextRole` and `Tint`
  are built only there, in ordered scales (const asserts) whose steps come
  from an inventory of today's values. Tuning numbers have unit types
  (`Duration`, `Ratio`, `PerSec`). One test checks every tint's contrast on
  every fill.
- **`sqyre-ui`** installs egui's spacing, visuals and fonts from the theme;
  sizes measured from content are `Measured`, built only in `layout/`;
  egui sizes are taken only as sealed `Points`. A self-painted widget is
  `widgets::drawn` (accessible role and name, cursor and state looks set
  from the role) and paints with a `Pen` that takes only theme types.
- **Repaint and state.** `Repaint::{Tick, At}` and a `Waker` for queues
  filled off-thread; no plain repaint. Renderer state is typed and keyed by
  path; nothing persists through egui's memory. One texture store; typed
  clipboard and window commands.
- **Boundary.** egui and its add-ons are dependencies only of `sqyre-ui`
  and `sqyre-overlay` (`cargo deny`); `sqyre-app` implements `App` and
  tests through `sqyre_ui::test::Harness`. Inside `sqyre-ui`, raw egui is
  used only in `widgets/`, `layout/` and `surface/` (clippy). The geometry
  audit has no accepted findings.
- **Later:** the overlay renders the same view types through its rasterizer
  (with `overlay-host-consolidation.md`).

## 6. Maps in two tiers

General maps, one per building block, each naming its owning type:
`views.md` (`App`, the walk), `field-widgets.md` (`FieldKind`), `lists.md`
(`List`), `surfaces.md` (`SurfaceKind`), `commands.md` (`Command`),
`problems.md` (`Problems`), `entities.md` (`entity_kind!`), `theme.md`
(`sqyre-theme`), `blocks.md` (cards), `accessible-names.md`,
`live-updates.md` (`Repaint`). Screen maps keep only what is specific to a
screen. `map_citations.rs` checks the tables that mirror code (surface,
field and entity kinds). Each map rule lands with the step that makes it
true.

## Steps

### Problems (after plan 4 step 6)

1. `problems.md` (general map: severity, icon and tooltip, where each scope
   shows, the one-time popup, bad input is kept and shown, never silently
   fixed); then `ui::problems` with `problem_icon`; the status icon and
   save failures; run outcomes on macro references and overlay buttons;
   each `StatusBanner` replaced by its widget's icon; `StatusLine`,
   `StatusBanner` and `save_error` deleted.

### The tree's model (after plan 1's derive)

2. `Path`, `Intent`, the dispatcher (table test of each intent's effect),
   view state (selection, `Draft<T>` by path), presentations, `ViewCx` from
   plan 4's `Services`.

### The renderer (after plan 4), built on the theme from its first line

3. Theme types from the inventory; the theme installs egui's spacing,
   visuals and fonts (screenshots of every audit scene).
4. `drawn` and `Pen`, `Measured` and `Points`, units, `Repaint` and
   `Waker`, typed state, the texture store.
5. `Surface` with the kinds above; one fixture of each kind driven through
   open, keys, outside press, Esc, pin and resize.
6. The widget set, the walk, `List`, problem icons and command placement.
   Table test: every blank action type, settings group and entity kind
   renders each editable label once.

### Pages onto the tree (one per commit, each with its plan 2 commands)

Each page deletes the hand-drawn code and helpers it replaces, cites its
maps, and runs the layout audit with screenshots. Until it moves, a page is
a hand-drawn leaf node.

7. The root: `Sqyre`, `Page`, placement by depth and `place`.
8. Settings (after plan 3 step 5).
9. Macro page: list, meta, tree with its search row and the action edit
   tip (one action family per commit), variables, builders, recorder.
10. Data Editor (after plan 1 step 15): programs, entity lists and forms,
    icon variants.
11. Toolbars and status; palette, logs, run prompt, permissions, startup.
12. Delete the leaf type; every widget id is a path.

### Lock

13. egui crates out of `sqyre-app` (`cargo deny`, a `trybuild` case, the
    public-items scan in `architecture.rs`); clippy bans raw egui inside
    `sqyre-ui` outside `widgets/`, `layout/` and `surface/`; audit baseline
    empty; accessible-name walk.
14. Maps in two tiers and the maps README index.
15. `crates/AGENTS.md`, `docs/DEVELOPING.md` and the `crate-boundaries`,
    `egui-layout-gotchas`, `ui-usability` and `egui-interaction-testing`
    skills describe the tree, the renderer and the boundary.

## Risks

- **Generated layouts differ** from hand layouts (grouping, order, one
  install of spacing and palette). Each move screenshots its scenes; a
  change no map allows gets its rule first.
