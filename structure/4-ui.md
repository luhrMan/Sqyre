# Plan 4: UI from types

Done: clippy bans on raw `DragValue` and `ComboBox` (`841af1e2`).

**End state** (I15–I19): each value's type decides its view. The whole UI
is one walk over the app's root value; `sqyre-ui` is the only code that
draws; the app writes types, a dispatcher and the data widgets ask for.

**Fixes:** S21, S30–S33, S35–S40.

## The tree

```rust
#[derive(Fields)]
struct Sqyre<'a> {
    #[field(place = Toolbar)] run: &'a RunState,
    #[field(place = Toolbar)] undo: UndoState,
    #[field(place = Status)]  problems: &'a Problems,
    #[field(place = Pages)]   page: Page<'a>,
}
#[derive(Fields)]
enum Page<'a> { Macros(MacroPage<'a>), Data(DataPage<'a>), Settings(&'a mut Settings) }

pub fn run(options: ShellOptions, app: impl App) -> Result<(), RunError>;
pub trait App {
    fn root(&mut self) -> Root<'_>;
    fn apply(&mut self, intents: Vec<Intent>);
    fn cx(&self) -> &dyn ViewCx;   // names of a kind, images, capture, Jobs
}
pub enum Intent { Select(Path), Open(Path), Close(Path), Run(Path, Command), Confirm(Path) }
```

- **Shape → view:** struct a block, enum a choice, `Vec` a list,
  `ActionTree` a tree, `Option` a toggle, reference a picker, primitive
  its widget; each type has a row, summary and form presentation.
- **Depth → place:** a page's first level is the left panel, the selected
  node the middle, its child the right, deeper nodes surfaces.
- **Path → identity:** widget ids, renderer state, selection, drafts,
  surfaces and problem scopes are keyed by path; a rename moves state.
- **Intents** are applied after the frame; drafts edit in place; only the
  visible tree renders.

## Commands, widgets, problems

- **Placement** (`commands.md`): a collection's `New` in its list's search
  row; a row's commands in its row menu; a draft's Save / Revert in the
  Update strip of what shows it; Undo / Redo left of the right panel
  toggle; shortcuts and palette emit the same `Run`. Search row, row menu
  and Update strip are renderer types the app cannot name.
- **One widget per kind:** `edit(spec, FieldMut)` is one exhaustive match
  over `FieldKind`; leaf controls are private to `widgets/`. The walk
  hides ignored fields, puts each group in a card and advanced groups in
  one Advanced block, and shows a field read-only with a reason when
  `ViewCx` lacks its service. One `List` for every growable list. The AI
  and YAML builders share `ui::suggest`, the specs and the Update strip.
- **Problems (I17, `problems.md`).** One session-only `Problems` store of
  `Problem { severity, scope: Path, message, since }` is the only report
  API (save failures from `LibraryHandle`, run outcomes from the run). The
  renderer shows an icon at the path and at every reference to it;
  app-wide problems on one status icon; warnings dismiss, errors stay
  while their cause holds; a new problem pops its tooltip once.

## Surfaces

One `Surface`; its kind (from what opened it) decides keys, closing and
size in exhaustive matches (`surfaces.md`):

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

Children keep their parent open and close with it; only the top surface
gets keys; Esc steps back once; a page change closes surfaces first.

## The look and the boundary

- `sqyre-theme`: `Space`, `Size`, `Line`, `Radius`, `Color`, `TextRole`,
  `Tint` built only there, in ordered scales from an inventory of today's
  values; unit types for tuning; one contrast test.
- `sqyre-ui` installs spacing, visuals and fonts from the theme; `Measured`
  and sealed `Points` for sizes; `widgets::drawn` with a `Pen`;
  `Repaint::{Tick, At}` and `Waker`; typed state by path; one texture
  store.
- egui is a dependency only of `sqyre-ui` and `sqyre-overlay`; raw egui
  only in `widgets/`, `layout/`, `surface/`; `sqyre-app` tests through
  `sqyre_ui::test::Harness`.

## Steps

1. `Path`, `Intent`, dispatcher (table test), view state, presentations,
   `ViewCx` from `Services` (after plan 1 step 11, plan 3 step 3).
2. Theme types; the theme installs egui style (after plan 3 step 12;
   screenshots of every audit scene).
3. `drawn`, `Pen`, `Measured`, `Points`, units, `Repaint`, `Waker`, typed
   state, texture store.
4. `Surface` and its kinds; one fixture per kind.
5. Widgets, walk, `List`, `Problems` and icons, command placement. Table
   tests: every blank action type, settings group and entity kind renders
   each editable label once; a field shows exactly when it is not ignored.

Pages, one per commit with its plan 1 commands; each deletes the
hand-drawn code it replaces and runs the layout audit with screenshots:

6. The root: `Sqyre`, `Page`, placement.
7. Settings (after plan 2 step 5).
8. Macro page: list, meta, tree and action edit tip (one action family per
   commit), variables, builders, recorder.
9. Data Editor (after plan 1 step 24).
10. Toolbars, status, palette, logs, run prompt, permissions, startup.
11. Delete the leaf type, `host`, `BackgroundTasks`, `StatusLine`,
    `StatusBanner` and `save_error`; every widget id is a path.

Lock:

12. egui out of `sqyre-app` (`cargo deny`, `trybuild`, `architecture.rs`);
    clippy bans raw egui outside `widgets/`, `layout/`, `surface/` and
    `thread::spawn` outside `Jobs`; audit baseline empty; accessible-name
    walk.
13. Maps in two tiers (general maps per building block, screen maps for
    the rest; `map_citations.rs`); `crates/AGENTS.md`,
    `docs/DEVELOPING.md` and the UI skills describe the tree.
