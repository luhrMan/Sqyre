# Plan 11: UI from types

Status: in progress (done: clippy bans on raw `DragValue` and `ComboBox`,
`841af1e2`). Supersedes step 12 of
[`one-field-table.md`](../docs/plans/one-field-table.md) and its "editor keeps
hand-written layout".

**End state** (I15, I16, I18, I19): the type of each value decides its
view. Each field is declared once, on its type; the whole UI is one walk
over the app's root value; `sqyre-ui` is the only code that draws, and the
app writes types, a dispatcher and the data widgets ask for. Screens are not
code.

## 1. The spec is the type

`#[derive(Fields)]` (new proc-macro crate `sqyre-fields-derive`; `syn`,
`quote`, `proc-macro2`) replaces `field_list!`, `action_fields!` and the
`f(...)` rows. It generates `FIELDS`, `Visit` (destructuring without `..`,
so every field is accounted for) and `ignores` (plan 12's rule per type
stays an impl; the derive ORs in each flattened member's), as the macros
do today. Everything else is read from the type:

| Spec fact | From |
|-----------|------|
| Wire key | serde (`rename`, `rename_all`, `skip`, `flatten`); unsupported serde attributes are derive errors; a drift test against serde stays permanently |
| Default | serde `default`, which plan 12's `wire_default!` makes equal to `Default`; the derive generates the test that `T::default()` writes only required keys |
| Kind | the field type's `FieldType` impl (`bool` → `Bool`, `Vec<Key>` → `Keys`, a `WireEnum` → `Enum`, `EntityName<K>` → `Ref(K)`, `CoordRef<K>` → `Coord(K)`, `Vec<T: Fields>` → `Rows`, …), with `#[diagnostic::on_unimplemented]` |
| Label | the field name made readable (`continue_key` → "Continue key") |
| Help (tooltip) | the field's `///` doc comment; an editable field without one is a derive error |
| Order in a form | declaration order (YAML output follows it) |
| Group (one card) | a nested struct, flattened on the wire (as `WaitTilFoundConfig` and `MatchOrder` already are) |
| Icon | the value's kind, action type or entity kind |
| Editable | the type: an `ActionTree` is a tree node, not a form field |

The attribute set is closed: kind narrowing where one type carries several
kinds (`kind = number_expr | number | bounded(..)`, `output = Role`,
each checked against the type by a generated `const` assert naming the
field), `label = ".."` to override, `advanced` on
a group, `summary` (the fields a row, tip and pill show), `skip`, and
`place` on the root's fields. A special case becomes a new type mapped onto
an existing widget, never a new attribute. `String`s whose kind matters
become `#[serde(transparent)]` newtypes: `EntityName<K>`; `VarName`, for
every variable a field names (Save Variable's variable and Navigate
Select's inputs included); `CoordRef<K>` (`Point`, `Area`, `Cells`:
program, name and cells parsed once); and `Rgb`, with `ColorSource` where
a variable may stand in for the colour.

## 2. The tree

```rust
// sqyre-app: the root
#[derive(Fields)]
struct Sqyre<'a> {
    #[field(place = Toolbar)] run: &'a RunState,
    #[field(place = Toolbar)] history: History,
    #[field(place = Status)]  problems: &'a Problems,
    #[field(place = Pages)]   page: Page<'a>,
}
#[derive(Fields)]
enum Page<'a> { Macros(MacroPage<'a>), Data(DataPage<'a>), Settings(&'a mut Settings) }

// sqyre-ui: its whole public surface
pub fn run(options: RunOptions, app: impl App) -> Result<(), RunError>;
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
  ids, renderer state, selection, drafts, open surfaces and problem scopes
  (plan 05). There are no hand-written ids; a rename moves the state under
  its path in the same apply.
- **State and intents.** Library data changes only by commit (plan 10);
  settings by their write-back; session data (runs, problems, logs) is
  written by services and read-only to the UI; view state is selection,
  drafts, open surfaces, queries and expansion. Drafts are edited in place;
  everything else is an intent, applied after the frame, so nothing borrows
  the library mutably while it paints. Only the visible part of the tree
  renders.

## 3. Commands where the type puts them

Each node offers its commands: its entity kind's `COMMANDS` (plan 10), its
type's own (Run, Stop, Record on a macro), Save and Revert on a draft, Undo
and Redo at the root. One placement rule puts them:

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

## 4. One widget per kind

- `edit(spec, FieldMut)` is one exhaustive match over `FieldKind`: text,
  number, number expression, bounded, percent (slider), bool, enum, key and
  keys (with record), coordinate (preview and pick), window, mouse button,
  press, variable reference and value, entity reference (picker), `Rows`,
  strings, and the image tools (image, image with rectangles, mask paint,
  screen pick, area capture), which cover the atlas, search areas,
  previews and the logs gallery. A new kind without a widget does not
  compile; leaf controls are private to `widgets/`.
- **The walk** hides ignored fields, puts each group in one card and
  advanced groups in one Advanced block last (never nested), and shows each
  field's problem icon (plan 05). A widget whose service `ViewCx` lacks
  shows the field read-only with a reason.
- **One `List`** for every growable list: search row (filter, sort from
  `list-sort.md`, the list's New), `ListView` body, row menus. A `Rows`
  field is a `List` whose rows the walk recurses into.
- **The builders** share everything but their input: the AI reply opens in
  the YAML builder, `@` tokens and YAML completions read one `ui::suggest`
  built from the specs, the AI prompt lists each action's fields from its
  spec, Apply is the Update strip's Save, and both report through
  `Problems`.

## 5. Surfaces

One `Surface` type. Its kind follows from what opened it, and decides, in
one exhaustive match each, how it opens, who gets the keys, what closes it,
whether it pins and how it sizes:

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
open, close with it, and an outside press is outside the whole family. Only
the top surface's `Keys` carries Esc, Enter and activation keys, so shell
shortcuts are one check; Esc steps back once (clear a query, then close).
Showing another page closes its surfaces first. The app never names a kind:
`Open(Path)` is enough.

## 6. The renderer and the look

- **`sqyre-theme`** (plan 06) is the look as data. `Space`, `Size`, `Line`,
  `Radius`, `Color` (palette roles), `TextRole` and `Tint` are built only
  there, in ordered scales (const asserts) whose steps come from an
  inventory of today's values. Tuning numbers have unit types (`Duration`,
  `Ratio`, `PerSec`). One test checks every tint's contrast on every fill.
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

## 7. Maps in two tiers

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

### 11.1 The derive (right after plan 01)

1. `sqyre-fields-derive` with `FieldType`, kind inference and `fits`, and
   key, label, help, order and groups from the type; `trybuild` cases for
   each derive error, asserting our messages, not rustc's.
2. `EntityName<K>`, `VarName`, `CoordRef<K>` and `Rgb` (golden round-trip
   unchanged).
3. Row and nested structs, then `ActionKind`; delete `field_list!`,
   `action_fields!` and the `f(...)` rows. Golden YAML re-blessed once for
   declaration order.

### 11.2 The tree's model

4. `Path`, `Intent`, the dispatcher (table test of each intent's effect),
   view state (selection, `Draft<T>` by path), presentations, `ViewCx` from
   plan 05's `Services`.

### 11.3 The renderer (after plans 05 and 06), built on the theme from its first line

5. Theme types from the inventory; the theme installs egui's spacing,
   visuals and fonts (screenshots of every audit scene).
6. `drawn` and `Pen`, `Measured` and `Points`, units, `Repaint` and
   `Waker`, typed state, the texture store.
7. `Surface` with the kinds above; one fixture of each kind driven through
   open, keys, outside press, Esc, pin and resize.
8. The widget set, the walk, `List`, problem icons and command placement.
   Table test: every blank action type, settings group and entity kind
   renders each editable label once.

### 11.4 Pages onto the tree (one per commit, each with its plan 10 commands)

Each page deletes the hand-drawn code and helpers it replaces, cites its
maps, and runs the layout audit with screenshots. Until it moves, a page is
a hand-drawn leaf node.

9. The root: `Sqyre`, `Page`, placement by depth and `place`.
10. Settings (after plan 02 step 4).
11. Macro page: list, meta, tree with its search row and the action edit
    tip (one action family per commit), variables, builders, recorder.
12. Data Editor (after plan 07): programs, entity lists and forms, icon
    variants.
13. Toolbars and status; palette, logs, run prompt, permissions, startup.
14. Delete the leaf type; every widget id is a path.

### 11.5 Lock

15. egui crates out of `sqyre-app` (`cargo deny`, a `trybuild` case, the
    public-items scan in `architecture.rs`); clippy bans raw egui inside
    `sqyre-ui` outside `widgets/`, `layout/` and `surface/`; audit baseline
    empty; accessible-name walk.
16. Maps in two tiers and the maps README index.
17. `crates/AGENTS.md`, `docs/DEVELOPING.md` and the `crate-boundaries`,
    `egui-layout-gotchas`, `ui-usability` and `egui-interaction-testing`
    skills describe the tree, the renderer and the boundary.

## Risks

- **Generated layouts differ** from hand layouts (grouping, order, one
  install of spacing and palette). Each move screenshots its scenes; a
  change no map allows gets its rule first.
- **The derive re-implements serde's key rules;** the drift test keeps them
  equal.
- **Pressure on the attribute set.** Adding an attribute changes this plan
  first.
- **Domain carries UI facts** (labels, help, groups, summary), never sizes
  or looks.
