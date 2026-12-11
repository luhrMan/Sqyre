# Plan 12: one surface type, and maps in two tiers

Status: planned. Findings: S36, S37. Invariants: I18. Scope: `sqyre-ui`
(new `layout/surface/`, `layout/dialogs.rs`, `layout/focus_nav.rs`,
`widgets/popups.rs`, `widgets/context_menu.rs`, `widgets/button_rows.rs`,
`widgets/autocomplete.rs`, `widgets/fields/{combo,searchable}.rs`,
`command_palette.rs`, `add_action.rs`, `pickers/`, `action_tooltip/`,
`preview_tooltip/`, `run/prompt.rs`, `record/`, `screen_pick.rs`,
`data_editor/dialogs.rs`, `action_logs_ui/`), `sqyre-app` (`shell/`,
`hotkeys/focused_keys/`), `clippy.toml`, `sqyre-app/tests/map_citations.rs`,
`docs/examples/`. Behavior maps:
[`dismissal.md`](../docs/examples/ui/dismissal.md),
[`keyboard-focus.md`](../docs/examples/ui/keyboard-focus.md),
[`surface-sizing.md`](../docs/examples/ui/surface-sizing.md),
[`action-view-tip.md`](../docs/examples/ui/action-view-tip.md),
[`prompts.md`](../docs/examples/ui/prompts.md),
[`app-shell.md`](../docs/examples/ui/app-shell.md), and a new
`surfaces.md`.

Does for surfaces what [plan 11](11-generated-editors.md) does for forms:
one type, whose kind decides what every instance of that kind does.

## Order with the other plans

- **Phases 0–2 start any time.** They add the type, its tests and the
  key routing beside today's code.
- **Phase 3 after plan 11 Phase 6 for each surface.** Plan 11 moves a
  surface's raw layout onto `layout/` helpers; this plan then moves the
  same module onto `Surface`, so each module is rewritten once per concern.
- **New surfaces from plans 05 and 10.** The problem tooltip's first-time
  popup (plan 05 step 7) and the floating Update panels (plan 10 Phase 2)
  are built as `Surface` kinds if Phase 1 has landed, and move in Phase 3
  otherwise.
- **Phase 5 after the maps of plans 05, 10 and 11.** It reorganizes the
  maps once `problems.md` (plan 05 step 7), plan 10 step 1's map changes
  and `field-widgets.md` (plan 11 step 1) exist.
- **Plan 13 moves `layout::surface` into `sqyre-kit`.** Once screens no
  longer depend on egui, step 14's bans become compile errors there and
  only the bans inside the kit remain.
- **Out of scope: the overlay process.** Overlay buttons, the hub fan and
  their menus are native windows in `sqyre-overlay`, owned by
  [`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md).
  Their map links `surfaces.md` for the shared rules (an outside press
  closes once).

## Decisions (owner, 2026-12-10)

1. **One surface type.** Every window, tip, popup, menu, picker, prompt and
   floating panel in the app is a `Surface`. Its kind decides how it opens,
   who gets the keys, what closes it, whether it pins and how it sizes. No
   surface writes its own Esc, outside-press or size-holding code.
2. **The map is a table of kinds.** `surfaces.md` describes each kind in one
   row, as `field-widgets.md` does for field kinds. A surface map says only
   which kind a surface is and what is specific to it.
3. **Maps in two tiers.** A general map per building block (surface, block,
   look, collection, field, command, problem, entity, live updates), each with one owning type
   in code, named in the maps README index. Screen maps keep only what is
   specific to one screen and link the general maps for the rest.
4. **Tables that mirror code are checked against it.** `map_citations.rs`
   compares a map's kind table with the enum it describes, so the two
   cannot drift.
5. **Plain hover tips are a surface kind.** Help text and elided-text tips
   are the `HoverTip` kind, shown through one helper: help comes from the
   help registry by key, an elided label passes its full text. egui's own
   tooltip calls are banned, so every tip, plain or rich, sizes and places
   by the same rules.

## Why

### S36: each surface implements dismissal, keys and sizing itself

The maps state one set of rules for every surface (dismissal, keyboard
focus, surface sizing), but the code has no surface type that applies
them. Twelve files construct raw `egui::Window`, `egui::Area` or
`egui::Popup` (`command_palette.rs`, `layout/dialogs.rs`, `widgets/popups.rs`,
`widgets/fields/{combo,searchable}.rs`, `widgets/button_rows.rs`,
`layout/pair.rs`, `layout/scroll.rs`, `screen_pick.rs`, `record/hud.rs`,
`action_tooltip/view.rs`, `action_tooltip/test_harness.rs`), and each
decides for itself:

- **Esc.** `Key::Escape` is handled at 14 sites in 10 files, each checking
  the top layer its own way.
- **Top layer and keys.** `focus_nav::is_top_layer` exists, but is opt-in:
  10 callers. Key consumption (`consume_key` / `consume_shortcut`) happens at
  37 sites in 18 files. Shell shortcuts check prompts, popups and recorders
  one by one.
- **Outside press.** `widgets::popups::parent_popup` and
  `register_nested_popup` keep a popup family together, but only 4 and 2
  files use them; the edit tip has its own `edit_tip_clicked_outside`.
- **Holding size.** Tip width ratchet is fixed surface by surface; four
  separate tests guard it (`icon_grid`, `preview_tooltip`,
  `data_editor/preview`, `widgets/tags`).
- **Closing with the page and picker takeover.** The shell asks each host
  every frame whether it has a picker open, and closes each page's popups
  by name.

A new surface gets these rules right only if its author knows every map
and helper. The bugs the maps record (a parent closing on a click in its
own menu, a closed surface keeping the keys) are this kind of miss.

### S37: maps are organized by history, not by building block

The surface rules alone span five maps (`dismissal.md`,
`keyboard-focus.md`, `surface-sizing.md`, `action-view-tip.md`,
`prompts.md`); block rules span two (`section-layout.md`,
`spacing-roles.md`); `surface-sizing.md` mixes surface rules with content
sizing (fill rows, card grids, elided text). `app-shell.md` (161 lines) is
mostly links and restated general rules, and still describes mechanism
("pages keep no open flag", "each frame the shell asks which host has a
picker open"). Nothing says which general map owns which concept, so a
rule's home is found by search.

## Design

### The type (`sqyre-ui/src/layout/surface/`) — I18

```rust
pub(crate) enum SurfaceKind {
    HoverTip,  // help and elided-text tips (decision 5)
    Tip,       // action view tip, preview tips, log finds: hover, click pins
    Popup,     // combos, searchable fields, suggestions, button popups
    Menu,      // context menus
    Picker,    // takes over the page's right panel
    Prompt,    // the one modal
    Recorder,  // key / hotkey record, macro-action and screen-click capture
    Floater,   // palette, edit tip, logs window, floating strips
}

pub(crate) struct Surface<'a> { kind: SurfaceKind, id: egui::Id, parent: Option<SurfaceId>, … }
impl Surface<'_> {
    pub(crate) fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut egui::Ui, &mut Keys) -> R) -> SurfaceResponse<R>;
}

/// This frame's surfaces in layer order: families, the key owner, the page each belongs to.
pub(crate) struct Surfaces { … }

/// The keys a surface may read this frame; empty unless it owns them.
pub(crate) struct Keys<'a> { … }
```

- **The kind decides, in one match per question.** Opens on, takes the
  keys, closes on, pins, sizes to: each is one exhaustive match over
  `SurfaceKind`, so a new kind does not compile until it answers all five.
- **Families.** A surface opened from another names it as `parent`.
  Children keep their parent open and close with it, and an outside press
  is outside the whole family. This replaces `parent_popup`,
  `register_nested_popup` and `edit_tip_clicked_outside`.
- **Keys through `Surfaces`.** Each frame `Surfaces` knows the top surface
  in layer order (today's `is_top_layer` rule, applied once). Only that
  surface's `Keys` carries Esc, Enter and activation keys; the others get an
  empty `Keys`. A `Recorder` owns every key. Shell shortcuts read the
  shell's `Keys`, which is empty whenever any surface owns the keys, so
  "no prompt, popup or recorder is open" is one check, not a list. A focused
  text field keeps egui's own text editing.
- **Esc steps back once.** Esc goes to the top surface's kind: a surface
  with a query clears it first, then closes; a `Recorder` decides itself
  (it stops or records the key). Closing other than by a confirm is Cancel.
- **Size.** The kind's sizing (hug the content, cap at the viewport, hold
  still frame to frame, reserve a footer) is applied by `Surface` from
  `surface-sizing.md`'s rules and plan 11's size scale. Per-surface ratchet
  guards go.
- **Pages and pickers.** A surface belongs to the page it opened on;
  showing another page closes that page's surfaces in `Surfaces`, before
  anything paints. A `Picker` takes over its page's right panel while open;
  the shell reads that from `Surfaces` instead of asking each host.

### The kind table (draft; step 1 confirms it)

| Kind | Opens on | Takes the keys | Closes on | Pins | Sizes to |
|------|----------|----------------|-----------|------|----------|
| Hover tip | hover | no | pointer leaves | no | content, held |
| Tip | hover | when pinned | pointer leaves; when pinned: outside press, Esc | click | content, held |
| Popup | press on its anchor | while open (↑ / ↓, Enter, Esc) | outside press of the family, Esc, a pick | no | content, capped by the viewport |
| Menu | right press, Shift+F10 | while open | outside press, Esc, a pick | no | content |
| Picker | its parent asks | while on top (search focus on open) | Esc, ✕, its parent closing, leaving the page | no | the right panel |
| Prompt | a command asks | always (blocks the window) | its buttons, Esc as Cancel | no | content, capped by the window |
| Recorder | a record button | every key | its own Save / Cancel / stop | no | content |
| Floater | a command or click | while on top | Esc, ✕ | no | content, capped by the window |

### Maps in two tiers (decisions 2–4)

| General map | Building block | Owning type | From |
|-------------|----------------|-------------|------|
| `surfaces.md` | Surface | `layout::surface::Surface` | `dismissal.md`; `keyboard-focus.md` (layer, Esc and Enter); `surface-sizing.md` (surface size); `action-view-tip.md` (hover and pin); `prompts.md` (the modal) |
| `blocks.md` | Block | `layout::Section`, cards | `section-layout.md`, `surface-sizing.md` (fill rows, fixed media, elided text) |
| `theme.md` | Look | `sqyre-theme` (scales, palette, text roles) | `spacing-roles.md`, with plan 11 step 18k's palette, stroke, radius and text-role rules |
| `lists.md` | Collection | `layout::List` (plan 11) | itself, `surface-sizing.md` (card grids), the search row (plan 11 step 11a) |
| `field-widgets.md` | Field | `widgets::form` (plan 11) | plan 11 step 1 |
| `commands.md` | Command | plan 10's `Command` | itself, `prompts.md` (when to ask, verbs) |
| `problems.md` | Problem | `ui::problems::Problems` (plan 05) | plan 05 step 7 |
| `entities.md` | Entity | `Library::commit` | itself |
| `accessible-names.md` | Names and help | the help registry | itself |
| `live-updates.md` | Repaint | `kit::Repaint` (plan 13) | plan 13 step 1 |

- **Screen maps** (`app-shell.md`, `data-editor-forms.md`,
  `action-tree.md`, `action-logs.md`, `action-view-tip.md`,
  `image-search-targets.md`, `settings-preferences.md`,
  `recording-input.md`) say which kind each surface is and keep only what
  is specific to the screen. `app-shell.md` drops its mechanism lines.
- **The README index** lists general maps with their building block and
  owning type, then the screen maps, then the runtime maps.
- **Checks.** `map_citations.rs` already fails on a backticked name that is
  not in `crates/`, so the index's owning types must exist. It also reads
  `surfaces.md`'s kind table and compares its first column with
  `SurfaceKind`'s variants (words joined: "Hover tip" ↔ `HoverTip`). The
  same check later covers `field-widgets.md` against `FieldKind` and
  `entities.md`'s Kinds table against the entity kinds.

## Steps

### Phase 0: behavior first

1. **Inventory.** Every surface in `sqyre-ui` and `sqyre-app`: raw
   `Window` / `Area` / `Popup`, every hover tip, every Esc, outside-press,
   key-consume and size-holding site. Classify each surface by kind; the
   table goes in the commit message. The owner reviews the kind table
   before Phase 1.
2. **`surfaces.md`.** The kind table and the general rules (top layer owns
   the keys, families, Esc steps back once, closing other than by confirm
   is Cancel, size and hold still, pages close their surfaces), with their
   examples, moved from `dismissal.md`, `keyboard-focus.md`,
   `surface-sizing.md`, `action-view-tip.md` and `prompts.md`. Behavior
   only: keyboard-focus's lines about egui layer order and "a raw app-wide
   Escape consume" become "a closed surface never keeps the keys" and "Esc
   closes only the top surface". `dismissal.md` is deleted; the others keep
   what is theirs and link `surfaces.md`.

### Phase 1: the type

3. **`layout::surface`.** `SurfaceKind`, `Surface`, `Surfaces`, `Keys`, with
   the five matches. A headless table test drives one fixture surface of
   each kind through open, keys, outside press, Esc, pin and resize, and
   checks each row of the kind table. `surfaces.md` examples cite it.
4. **Kind-table check.** `map_citations.rs` compares `surfaces.md`'s table
   with `SurfaceKind`.

### Phase 2: keys through surfaces

5. Shell shortcuts and `hotkeys/focused_keys` read the shell's `Keys` from
   `Surfaces`; delete the per-shortcut checks for open prompts, popups and
   recorders. `keyboard-focus.md`'s shortcut examples cite the new test.
6. Lists, autocomplete and the field widgets take `&mut Keys` from their
   surface instead of reading input.

### Phase 3: move every surface (one commit per surface family)

7. Popups: combos, searchable fields, suggestion dropdowns, button popups.
8. Menus: every context menu.
9. Pickers and Add Action; the shell reads the open picker from `Surfaces`.
10. Tips: action view tip, preview tips, log finds.
10a. Hover tips (decision 5): `Surface::hover_tip(response, tip)`, where the
    tip is a help-registry key or an elided label's full text. Move the
    `on_hover_text` / `on_hover_ui` calls (about 64 in 35 files) a few
    modules per commit; `accessible-names.md` gains the rule that every
    hover tip goes through it.
11. Prompts: confirms, the run prompt, the Data Editor dialogs.
12. Recorders: key / hotkey record, macro-action capture, screen pick, the
    record HUD.
13. Floaters: palette, edit tip, logs window, floating strips; plan 10's
    Update panels and plan 05's problem popup if they predate Phase 1.

Each commit deletes that surface's own Esc, outside-press and size-holding
code, and turns its ratchet test into a row of step 3's table test.

### Phase 4: lock

14. Clippy bans `egui::Window::new`, `egui::Area::new`, `egui::Popup::*`,
    `egui::Modal::new` and `egui::InputState::{consume_key,
    consume_shortcut, key_pressed}` outside `layout::surface` (inner
    `#![expect]` there), and egui's tooltip calls
    (`Response::{on_hover_text, on_hover_text_at_pointer, on_hover_ui,
    on_hover_ui_at_pointer, on_disabled_hover_text, on_disabled_hover_ui}`,
    `egui::containers::show_tooltip*`) everywhere but `layout::surface`.
    Delete `parent_popup`,
    `register_nested_popup`, `edit_tip_clicked_outside` and the public use
    of `is_top_layer` / `focused_in_layer`. Plan 13 step 13 removes the
    bans that only guarded screens.

### Phase 5: maps in two tiers (after plans 05, 10 and 11 wrote theirs)

15. `blocks.md` from `section-layout.md` plus `surface-sizing.md`'s
    content rules; `theme.md` from `spacing-roles.md`; card grids into `lists.md`;
    `prompts.md`'s when-to-ask and verbs into `commands.md`. Delete the
    emptied maps.
16. Screen maps keep only what is specific to them; `app-shell.md` loses its
    mechanism lines and restated general rules.
17. README index: general maps with building block and owning type, then
    screen maps, then runtime maps. Extend the kind-table check to
    `field-widgets.md` and `entities.md`. Update the `egui-layout-gotchas`,
    `ui-usability` and `egui-interaction-testing` skills to point at
    `surfaces.md` and `layout::surface`.

## Questions

None open. Whether plain hover tips are a surface kind was answered on
2026-12-10: they are (decision 5).

## Tests

- Kind table test: every kind through open, keys, outside press, Esc, pin
  and resize (step 3); the four per-surface ratchet tests become its rows.
- Keys: with each kind on top, shell shortcuts get no keys; with none,
  they do (step 5).
- Families: a press inside a child keeps the parent open; a press outside
  the family closes all of it once (from `dismissal.md`'s examples).
- Pages: showing another page closes the last page's surfaces before
  anything paints (from today's `leaving_a_page_closes_its_popups`).
- `map_citations.rs`: the kind table matches `SurfaceKind` (step 4).

## Risks

- **Behavior changes at the edges.** Surfaces that handled Esc or outside
  presses their own way will follow their kind instead. Step 1's inventory
  lists every difference; one the maps do not already allow gets a map
  rule (or a new kind) before its surface moves.
- **Keys plumbing.** Passing `Keys` into lists and widgets touches many
  signatures (step 6). It is mechanical, and the alternative (each widget
  reading input) is what S36 is.
- **egui upgrades.** `Surface` is the one place that wraps egui's window,
  area and popup APIs, so an egui change lands there once instead of in
  twelve files.

## Done when

- Every window, tip, popup, menu, picker, prompt, recorder and floating
  panel in the app is a `Surface` of one kind; no module outside
  `layout::surface` constructs an egui window, area, popup or tooltip, or
  reads Esc / Enter / shortcut keys from input (I18). Every hover tip goes
  through `Surface::hover_tip`.
- `surfaces.md` describes each kind in one row, checked against
  `SurfaceKind`; `dismissal.md` is gone.
- The maps README lists one general map per building block with its owning
  type; screen maps keep only what is specific to their screen.
