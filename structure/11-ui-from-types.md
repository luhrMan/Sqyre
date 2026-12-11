# Plan 11: UI from types

Status: in progress. Step 2 is done (2026-12-10, `841af1e2`). Findings:
S31, S32, S33, S35, S36, S37, S38, S39, S40. Invariants: I15, I16, I18,
I19, I20. Scope: new `sqyre-fields-derive`; `sqyre-domain`
(`action/fields.rs`, `action/model.rs`); `sqyre-persist` (settings and
entity field structs); all of `sqyre-ui`, which becomes the renderer;
`sqyre-app` (the root tree, view state and the intent dispatcher; every
egui use leaves it); `sqyre-theme` (plan 06); `Cargo.toml`, `deny.toml`,
`clippy.toml`; `sqyre-app/tests/` (layout audit, `architecture.rs`,
`map_citations.rs`); `docs/examples/`. Behavior maps:
[`section-layout.md`](../docs/examples/ui/section-layout.md),
[`spacing-roles.md`](../docs/examples/ui/spacing-roles.md),
[`surface-sizing.md`](../docs/examples/ui/surface-sizing.md),
[`dismissal.md`](../docs/examples/ui/dismissal.md),
[`keyboard-focus.md`](../docs/examples/ui/keyboard-focus.md),
[`action-view-tip.md`](../docs/examples/ui/action-view-tip.md),
[`prompts.md`](../docs/examples/ui/prompts.md),
[`action-tree.md`](../docs/examples/ui/action-tree.md),
[`settings-preferences.md`](../docs/examples/ui/settings-preferences.md),
[`data-editor-forms.md`](../docs/examples/ui/data-editor-forms.md),
[`app-shell.md`](../docs/examples/ui/app-shell.md), and new
`field-widgets.md`, `views.md`, `surfaces.md` and `live-updates.md`.

Builds on [`one-field-table.md`](../docs/plans/one-field-table.md) steps
7–11 (done: the `FieldSpec` table, `visit_mut`, `ActionKind::ignores`),
**reverses its decision that the editor keeps hand-written layout** (owner,
2026-12-10), and supersedes its step 12. It absorbs the former plans 12
(one surface type, maps in two tiers) and 13 (egui behind one crate)
(owner, 2026-12-10).

**The model.** The whole UI is one recursion over one tree (decision 18).
The app's state is one root value. Every element on screen is the view of
a node, chosen by the node's type; every node is named by its path; every
interaction is an intent that one dispatcher applies after the frame. The
renderer (`sqyre-ui`) is the only code that draws, and the only crate that
calls egui. The app writes types, a dispatcher and the data widgets ask
for; it has no UI code.

## Order with the other plans

- **Starts now.** Phases 1–3 need only one-field-table steps 7–11. The
  derive (steps 3a–3g) lands before Phase 2, so the walk is built on the
  final form of the spec. It also lands before plan 03 step 5a
  (`EntityName<K>`, `VarName`), plan 07 step 3 and plan 10 step 3, which
  use it, so Phase 1D runs right after plan 01.
- **Phase 1E before Phase 2.** Paths, intents and view state land before
  the walk, so the walk is built on them.
- **Phase 5D after Phase 5C.** The palette, strokes, radii, text roles and
  drawn widgets take `Points`, so they follow the scales. Phase 11 then
  takes egui out of the app, which turns the bans outside `sqyre-ui` into
  compile errors.
- **Phases 8 and 9 start after Phase 1E.** The surface type, keys,
  repaint and renderer state are independent of the pages. A surface
  family moves (step 29) after Phase 6 has moved its module's layout, so
  each module is rewritten once per concern. The problem tooltip's popup
  (plan 05 step 7) and the floating Update panels (plan 10 Phase 2) are
  built as surface kinds if step 26 has landed, and move in step 29
  otherwise.
- **Every surface moves once (Phase 10).** A page step lands with its plan
  10 Phase 3 steps and the form steps named in the next bullet.
- **Phase 11 after Phase 10 and plan 06 step 6.** It needs every page on
  the tree and the theme as data.
- **Phase 12 after the maps of plans 05 and 10 and step 1.** It reorganizes
  the maps once `problems.md`, plan 10 step 1's changes and
  `field-widgets.md` exist.
- **Phase 13 after Phase 11,** with
  [`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md),
  which owns the overlay process.
- **Form surfaces move once, with plan 10.** Plan 10 Phase 2 (`Drafts`,
  the Update panels) lands first. Then each form surface (action tip, Variables,
  macro meta, Data Editor forms) becomes a generated form over its draft in
  the same commit as its plan 10 Phase 3 step: steps 6 and 11–13 here ride
  with plan 10 step 11, step 17 with step 16, step 18 with steps 9 and 12,
  and step 11b moves each panel list with its plan 10 step (8, 10, 12, 15,
  16, 17).
  Until plan 10 Phase 2 lands, Phase 2–3 work here stays on the walk,
  the widgets and their tests, not on moving a live surface.
- **Phase 4 after plan 02 step 5.** Settings store `RunOptions` (`Bounded`
  fields) directly; its `#[derive(Fields)]` is written once, on that type.
- **Phase 5 after plan 07 steps 2–3.** Program entities become domain
  types that `#[derive(Fields)]`; the walk uses them.
- **Scales and plan 06.** Phase 5C needs nothing from the other plans.
  The scales are written in `theme/scale.rs`; plan 06 step 6 moves them
  into `sqyre-theme` with the tokens, whichever lands first.
- **Services from plan 05.** `ViewCx` is built from `Services` (plan 05
  step 4); widgets that work in the background (area capture, match
  previews, icon loads) use `Jobs` (step 6). A widget that lands before
  them uses today's `host::get()` and moves with plan 05's panel commit.

## Decisions (owner, 2026-12-10)

1. **Editors are generated from the spec.** A form is a walk over its
   value's fields (`Visit::visit_mut`): each field the value does not ignore
   is edited by the one widget for its kind, placed by its spec. No form has
   per-field code. This covers the action edit tip, Settings groups, Data
   Editor entity forms, macro meta and the variable editor.
2. **Supersedes one-field-table's "editor keeps its hand-written layout".**
   Mode-dependent sections come from `ActionKind::ignores` (and each
   struct's `ignores`), which already says which fields a mode leaves unused
   and that the editor hides them.
3. **Percent is a kind with a slider.** `FieldKind::Percent(Bounded)` has
   one widget, a themed slider in `widgets/`; the sound volume is the first
   field of that kind, and raw `egui::Slider` is banned.
4. **Static text is linted.** `Ui::label` is banned outside `layout/` and
   `widgets/`; static text goes through the `text::*` helpers.
5. **Raw layout only in `layout/` and `widgets/`.** No surface module keeps
   raw egui layout: the shell, tree, lists, pickers, logs, previews and
   overlays express theirs through `layout/` helpers, adding helpers where
   none fits.
6. **Labels are short names; the description is the tooltip.** `FieldSpec.label`
   is the short name that forms, pills and validate messages use. A
   settings row's sentence ("Highlight the currently executing action")
   becomes that field's help, shown as its tooltip.
7. **Editor order is an explicit hint.** `Place.order` sets the order fields
   appear in a form; field lists stay in wire order.
8. **Data Editor tools are kinds.** Atlas members (`Rows` with a grid face),
   the mask shape and preview (`Mask`) and the search-area capture
   (`AreaImage`) are field kinds, so every Data Editor form is generated.
9. **Rows are edited in their widget.** A `Rows` widget is a growable list
   (decision 12): it adds rows from its search row and removes one from
   that row's menu (plan 10 decision 3). Both edit the open draft, saved
   with the form's Save and undone with it. They run plan 10's `Command`
   type so labels, confirms and enablement match every other CRUD control.
10. **The spec is derived from the type.** A `#[derive(Fields)]` proc macro
   in a new crate, `sqyre-fields-derive`, replaces `field_list!` and
   `action_fields!`: each field is written once, on its struct or enum
   variant, with a `#[field(...)]` attribute beside its `#[serde(...)]`.
   The wire key is serde's `rename` (or the field name), the kind is
   inferred from the field's type where the type says it, and the
   attribute gives the rest (label, kind overrides, `unit`, `show`,
   `required`, `needed`, `place`). `String` fields whose kind matters to the
   editor become newtypes (decision 11).
11. **Newtypes where a `String` is not just text.** Entity references and
   variable outputs get domain newtypes (`EntityName<K>` per entity kind,
   `VarName` for outputs), `#[serde(transparent)]` so files do not change;
   their kind is inferred. Free text stays `String` (`Text`). Window paths
   become the `Window` kind (step 10).
12. **One list widget for every growable list.** Every list the user can
   add to (panel lists, the macro tree, `Rows` fields, icon variants, tags,
   `Strings` and `Keys` fields) is one `layout::List`: a search row
   (filter, sort from [`list-sort.md`](../docs/plans/list-sort.md), and the
   list's Add), the rows (`ListView`), and each row's menu (Delete,
   Duplicate, Rename, Remove). The list helpers it replaces are deleted.
13. **The builders share everything but their input.** The AI Macro
   Builder (plain language with `@` references) and the YAML Macro Builder
   (YAML text) stay two views; behind them there is one of each:
   - **One YAML editor.** The AI builder's reply is pasted into a new YAML
     builder draft ("Open in YAML Builder"); its own import box, Validate
     and Import buttons and `PromptBuilderOutcome::ImportMacro` go.
   - **One suggestion source.** `@` tokens and YAML completions read one
     `ui::suggest` built from the derived field specs, the catalog and the
     macros.
   - **One schema.** The AI prompt describes each action type's fields from
     its derived spec (keys, kinds, required, ranges) beside the
     `action_type_table` taxonomy, so the AI is told what the wire check
     accepts.
   - **One save path.** Apply turns the draft into ops and commits once
     (plan 10 step 13), as the middle floating panel's Save.
   - **One problem icon.** A builder's YAML check and import report are
     widget-local problems: they show on the builder's own problem icon
     (plan 05), not in a banner.
14. **Spacing and sizes are theme scales.** Every pad, gap and margin is a
   step of one spacing scale, and every fixed size in points (icon and
   thumbnail sides, control widths, dialog and floater minimums, pane widths
   and caps) a step of one size scale, both in the theme beside `RADIUS_*`
   and `STROKE_*`. The theme installs egui's `Spacing` from the spacing
   scale; spacing other than that is a named role on a step. Sizes that
   depend on content, egui's style or the viewport are computed by `layout/`
   helpers from the scales. Only `layout/` and `widgets/` apply either
   scale. Reverses `spacing-roles.md`'s "spacing is egui's defaults, no
   spacing token scale" (owner, 2026-12-10).
   **The scales are types** (owner, 2026-12-10): `Space` and `Size` are
   newtypes only the theme can construct, measured sizes are a `layout/`
   type, and every egui call that takes a size or a space takes one of
   them. Every distance in points is on the size scale, gesture distances
   included; a number that is not in points has a unit type (`Duration`,
   a ratio, a rate). No bare float names a size, a space or a tuning
   value, so no check needs an opt-out.
15. **Hand-drawn widgets have one constructor** (owner, 2026-12-10). A
   widget that paints itself (pills, tree rows, icon grid cells, previews,
   the atlas view, screen pick, action icons) is `widgets::drawn`. It
   takes its size, accessible role and name, and what it senses, and
   paints through a `Pen`. The constructor sets the accessibility info,
   the cursor and the hover and press looks from the role and the theme,
   so no drawn widget can leave them out. The `Pen` draws only with
   palette colours, stroke and radius steps, text roles and `Points`.
16. **One theme decides every colour, stroke and corner** (owner,
   2026-12-10). Colours are named palette roles; stroke widths and corner
   radii are steps of two scales. All three are types only the theme can
   construct, like `Space` and `Size`. The theme installs egui's visuals
   from the palette for every widget state, so egui's own widgets and
   drawn widgets look alike, and the overlay's rasterizer reads the same
   palette. No surface sets a colour, a stroke or visuals of its own.
17. **All text has one styling: text roles** (owner, 2026-12-10). Every
   string the app shows (labels, buttons, field values, list rows, tips,
   painted and elided text) is drawn with a `TextRole` (size, weight,
   family) and a `Tint` (a palette colour valid for text). The theme
   installs the fonts and the role table. `RichText`, `FontId`,
   `TextStyle` and `LayoutJob` are used only in `text/`. Today's `text::*`
   helpers (`caption`, `title`, `blurb`) become roles. Step 18k's
   inventory fixes the role list.

   Decisions 14–17 are **enforced by compilation** (owner, 2026-12-10):
   by types first, then clippy on raw egui calls until Phase 11 removes
   egui from the app, after which those calls do not compile there.
18. **The whole UI is one recursion over one tree** (owner, 2026-12-10).
   The app's state is one root value, and every element on screen is the
   view of a node, chosen by the node's type: a struct is a block of its
   fields, an enum a choice and its variant's view, a `Vec` a list, a tree
   a tree, an `Option` a toggle and its value, a reference a picker, a
   primitive its one widget. Pages, panels, toolbars, tips, prompts, the
   palette, logs, the recorder, permissions and startup are nodes too.
   Decision 1 is the form case of this rule.
19. **Four kinds of state, each changed one way.** Library data through
   `Library::commit` (plan 10), undoable; settings through their
   write-back; session data (run state, problems, logs, previews), written
   by services and read-only to the UI; view state (selection, drafts, the
   open prompt and surfaces, queries, what is expanded). Drafts are edited
   in place; every other change is an intent.
20. **A node's identity is its path** (`programs › "Fishing" › items ›
   "Rod"`). Widget ids, renderer state, selection, open surfaces and
   problem scopes (plan 05) key on paths. There are no hand-written ids.
21. **Interactions are intents.** The widgets emit a few intents: select,
   open or close a surface, run a command, move a node, save or revert a
   draft. The app's one dispatcher applies them after the frame; changes
   to the library go through plan 10's commands. Rendering only reads.
22. **Placement comes from the tree.** Depth decides the panel: a page's
   first level in the left panel, the selected node in the middle, its
   selected child in the right; deeper levels open as surfaces. Root
   fields name a shell slot (`place = Toolbar`, `Status`, `Pages`). The
   attributes are a closed set (group, advanced, order, editable,
   summary, place): a special case becomes a new type mapped onto an
   existing widget, never a new attribute or a hand-drawn view.
23. **Three presentations of a type.** Row (one line in a list), summary
   (tips, the view tip, pills) and form (editing) come from the same
   fields; `#[field(summary)]` (today's `Show`) picks the row and summary
   fields.
24. **A closed widget set.** `FieldType` maps each value type onto one of
   the renderer's widgets (decision 10's kinds); domain types never add a
   widget. The data a widget needs (the names of a kind, images, a
   capture) comes from the app through `ViewCx`. The image tools are
   widgets of the set (image, image with rectangles, mask paint, screen
   pick), which covers the atlas, search areas, previews and the logs
   gallery.
25. **One surface type** (owner, 2026-12-10). Every window, tip, popup,
   menu, picker, prompt, recorder and floating panel is a `Surface` of one
   kind (hover tip, tip, popup, menu, picker, prompt, recorder, floater),
   which decides how it opens, who gets the keys, what closes it, whether
   it pins and how it sizes. No surface writes its own Esc, outside-press
   or size-holding code. Plain hover tips are a kind: help comes from the
   help registry by key, an elided label passes its full text, and egui's
   tooltip calls are banned.
26. **Maps in two tiers** (owner, 2026-12-10). A general map per building
   block (node, surface, block, look, collection, field, command,
   problem, entity, live updates), each with one owning type named in the
   maps README index. Screen maps keep only what is specific to one
   screen and link the general maps. A map table that mirrors code (the
   surface kinds, the field kinds, the entity kinds) is checked against it
   by `map_citations.rs`.
27. **egui only in the renderer** (owner, 2026-12-10). `sqyre-theme` is the
   look as plain data (plan 06), `sqyre-ui` the renderer (widget set,
   surfaces, shell, the walk) and the only crate besides the overlay that
   depends on egui, `sqyre-app` the root tree, view state, dispatcher,
   `ViewCx` data and wiring. A raw egui call outside `sqyre-ui` does not
   compile; `cargo deny` keeps the egui crates (`egui`, `eframe`,
   `egui-phosphor`, `egui_ltreeview`, `egui_kittest`) to `sqyre-ui` and
   `sqyre-overlay`. No screens crate: screens are not code.
28. **Repaint names its reason; renderer state is typed** (owner,
   2026-12-10). A repaint is an animation tick, a deadline or a `Waker` for
   a queue another thread fills, always paced; nothing calls egui's repaint
   directly. State only the renderer keeps (scroll, hover, open popups,
   query text) is keyed by path and a type that names its value; nothing
   persists through egui's memory.
29. **The overlay renders the same types, later.** Once the theme is data
   and the walk is in `sqyre-ui`, the overlay's button faces and hub menu
   become a second renderer of the same view types through its
   rasterizer (Phase 13).

## Why

### S31: the call site picks the widget for a value

What control edits a value is decided at each call site, not by what the
value is. About 25 helpers overlap: `text_field`, `num_text_field`,
`num_entry`, `bounded_field`, `scalar_field`, `var_ref_field`,
`num_or_var_field`, `combo_enum`, `combo_str`, `labeled_searchable_combo`,
`Checkbox`, `SettingsRows::{checkbox, check, num, num_reset, labeled_num,
labeled, num_row}`, `chord_hotkey_field`, `yaml_value_field`, and five
`*_picker_row`s. Outside `widgets/`, `widgets::TextEdit::*` is called 34
times and `Checkbox::new` 22 times. A `String` that is a process path, a
variable name or a window title is edited however that call site chose.
`clippy.toml` banned raw egui `Button` / `TextEdit` / `Checkbox`, but not
`DragValue`, `Slider` or `ComboBox` (step 2 banned `DragValue` and
`ComboBox`; `Slider` waits for step 3 because `settings/sound.rs` still
uses a raw one).

Each editor also restates facts the spec already holds: `edit.rs` hides
Move's smooth fields with `if *smooth`, which `ActionKind::ignores` already
says; labels and ranges are looked up by key at each call site.

### S32: layout rules are conventions, not checks

`section-layout.md` and `spacing-roles.md` state the rules (two header
levels, one card, separators from the layout, egui spacing, Advanced not
nested). Nothing stops a call site from building its own: outside `layout/`
and `widgets/` there are 65 `ui.horizontal` (34 files), 10 `allocate_ui*`, 8
`egui::Frame::*`, 9 `set_width`, and 101 bare `ui.label`. The geometry audit
(`sqyre-app/tests/common/layout_audit.rs`) catches overlap and clipping at
ten window sizes, but its baseline holds 128 accepted findings (113
`clipped_h`, 11 `overlap`, 3 `word_split`, 1 `clipped_screen_v`).

### S33: each Data Editor tab has its own form lifecycle

Nine `FormState` impls and seven `EntityForm` impls each write `load`,
`is_dirty`, `is_valid`, `to_value` and `reset`, over a `FormDrafts` bag of
`String`s (`drafts.rect.top`, `drafts.rows`) that `to_value` parses at Save.

### S35: spacing and sizes are picked per call site

Spacing is egui's defaults with no scale, so a surface that needs other
spacing writes its own number (`CARD_GAP`, `PILL_ICON_GAP`, `EDGE_PAD`,
`TARGET_THUMB_GAP`). Fixed sizes are the same: outside `theme/` and
`layout/`, `sqyre-ui` holds 109 literal `f32`, `Vec2` and `[f32; 2]`
constants (the palette's `MAX_WIDTH`, the gallery's `CARD_MIN` /
`CARD_MAX`, `TAG_DRAFT_WIDTH`, `list_choice`'s `PANE_W`,
`RUNTIME_EMPTY_H`). The map said chrome sizes come from the theme, but
`FLOATER_MIN_*` lives in `layout/dialogs.rs` and `ICON_SIZE` in
`layout/metrics.rs`, and `layout/separators.rs` keeps a `HAIRLINE_STROKE`
beside the theme's `STROKE_HAIRLINE`. Some of the 109 tune behavior
(loupe zoom, HUD flip hysteresis, swipe thresholds), not placement.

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

### S38: colours, strokes, text and drawn widgets are styled per call site

Counted outside `theme/`, `layout/` and `widgets/`:

- **Colours and strokes.** 37 `Color32` uses in 22 files, 25 `Stroke::new`
  in 12 files, and 31 text-colour overrides outside `theme/`. The theme has
  31 colour constants in `tokens.rs` but nothing requires them.
- **Text.** Styles are picked per call: `TextStyle::{Body, Small,
  Monospace, Button, Heading}` and `.strong()`, `.small()`, `.weak()`,
  `.monospace()`, `.italics()`, `.heading()` are mixed freely. There are
  32 `RichText` calls and 89 font, galley and layout-job calls in 31 files.
  `text/` has helpers, but they are optional.
- **Drawn widgets.** 152 painter calls and 74 allocate / interact calls
  in about 30 files (`icons/action.rs` 21, `screen_pick.rs` 11,
  `data_editor/preview/atlas.rs` 10, …). Each one sets its own
  accessibility info (13 `widget_info` calls) and cursor (17
  `set_cursor_icon` calls), or leaves them out.

### S39: repaint and widget state are picked per call site

- **Repaint.** About 120 repaint calls in 40 files outside `layout/`,
  `widgets/` and `theme/`: 78 plain `request_repaint()` and 42
  `request_repaint_after`. Comments in `toolbar.rs:95` and
  `widgets/spinner.rs:10` record that a plain repaint can be dropped on an
  idle Wayland window and freeze an animation, and `host/wake.rs`'s
  `DrainWaker` exists because one repaint does not drain a queue there.
  Each caller decides again which of the three it needs.
- **Widget state.** 33 temp reads and writes of egui's memory in 11 files
  outside the wrappers, keyed by 146 hand-made `Id::new` calls (75 from
  string literals). `vars/num_or_var.rs` keeps a `bool` under `mode_id`
  and another under `mode_id.with("focus_var")`; the value's type is
  checked only at run time, and two widgets can share a key by accident.
  Three call sites persist through egui's memory instead of settings.
- **Textures.** `load_texture` is called in 10 files; `icons/cache.rs`
  owns most textures, the others load and free their own.

### S40: egui is a dependency of every UI crate

`sqyre-ui` and `sqyre-app` both depend on egui; `sqyre-app` alone has 300
`egui::` uses in 38 files (`shell/`, `app/`, `hotkeys/`, `permissions/`,
`startup/`, `android/`, `overlay/`, `services/tray/`). So every rule
about how the UI is built is a clippy ban (13 today, about 40 once this plan's bans land), a source scan or a map rule. Each new rule grows the ban list,
an `#[expect]` can lift any ban, and a new egui API is allowed until
someone bans it.

## Design

Each rule is enforced in three layers: **lint** (clippy bans the raw egui
call), **type** (visibility makes the wrong call impossible to write), and
**test** (a headless walk checks what types cannot).

### The tree (decisions 18–24) — I15

```rust
// sqyre-app: the root (sketch)
#[derive(Fields)]
struct Sqyre<'a> {
    #[field(place = Toolbar)] run: &'a RunState,
    #[field(place = Toolbar)] history: History,
    #[field(place = Status)]  problems: &'a Problems,
    #[field(place = Pages)]   page: Page<'a>,
}
#[derive(Fields)]
enum Page<'a> { Macros(MacroPage<'a>), Data(DataPage<'a>), Settings(&'a mut Settings) }

// sqyre-ui: the renderer's public surface
pub fn run(options: RunOptions, app: impl App) -> Result<(), RunError>;
pub trait App {
    fn root(&mut self) -> Root<'_>;              // this frame's tree, drafts included
    fn apply(&mut self, intents: Vec<Intent>);    // the dispatcher
    fn cx(&self) -> &dyn ViewCx;                  // names, images, capture
}
pub struct Path(Vec<Segment>);                    // field key, name key, row id
pub enum Intent {
    Select(Path), Open(Path, SurfaceKind), Close(Path),
    Run(Path, CommandId), Move { from: Path, to: Path, index: usize },
    Save(Path), Revert(Path),
}
```

- **The walk renders the tree.** From the root, each node's type picks its
  presentation and widget; depth and `place` pick where it goes. Only the
  selected path and the visible rows of each list render, so a frame costs
  what is on screen.
- **Drafts are view state.** A form's value is the draft at its path,
  edited in place by the walk; Save and Revert are intents. Everything
  else that changes state is an intent too, applied after the frame, so
  nothing borrows the library mutably while it paints.
- **Commands come from the node.** Each node lists its commands: the
  entity kind's (plan 10: New, Duplicate, Rename, Delete) and its type's
  own (Run, Stop and Record on a macro). The renderer places each in its
  home (plan 10 decision 3: search row, row menu, Update panel, toolbar);
  the palette is the list of commands reachable from the selection.
- **Paths outlive frames.** A rename changes a path; the dispatcher
  rewrites the view state and renderer state under it in the same apply.
- **Problems at paths.** A problem's scope is a path (plan 05); its icon
  shows beside every node at or referring to that path.
- **What the app writes.** The root types, the dispatcher and `ViewCx`.
  `help(key)` and `icon(key)` stay in `sqyre-ui` as exhaustive matches over
  the derive's `FieldKey` enums (step 4).
- **Pages move one at a time.** Until its page step lands, a page is a
  hand-drawn leaf node; each page step deletes its leaf, and step 44
  deletes the leaf type. This is the plan's one transitional path and has
  no other user.

### The spec is derived from the type (decisions 10, 11)

```rust
// sqyre-fields-derive (proc-macro = true; syn, quote, proc-macro2)
#[derive(Serialize, Deserialize, Fields)]
#[fields(ignores = ActionKind::ignores)]      // the mode rule stays an impl
pub enum ActionKind {
    Wait {
        #[serde(rename = "waitmode", default, skip_serializing_if = "is_default_wait_mode")]
        #[field(label = "Mode", place(order = 0))]
        mode: WaitMode,                       // kind: Enum (WaitMode: WireEnum)
        #[serde(default = "default_wait_time")]
        #[field(label = "Time", kind = number_expr, unit = "ms", show = tree)]
        time: ScalarValue,                    // ScalarValue alone is Value; the attr narrows it
        #[serde(rename = "continuekey", default, skip_serializing_if = "Vec::is_empty")]
        #[field(label = "Continue keys", needed, show = tree)]
        continue_key: Vec<Key>,               // kind: Keys
        // …
    },
    #[field(flatten)]                         // boxed data: its own derive
    ImageSearch(ImageSearchData),
}
```

- **What it generates** is what the macros generate today: `Fields`
  (`FIELDS` and, for `ActionKind`, `ActionType::fields()`), `Visit`
  (`visit` / `visit_mut` destructuring without `..`, `ignores`) and the
  `const` `FieldSpec` table. Every consumer (wire check, completions,
  validate, reference walk, bindings, pills, the walk) is unchanged.
- **Kind from the type, where the type says it.** A domain trait
  `FieldType` gives each value type its kind (`bool` → `Bool`, `String` →
  `Text`, `Key` → `Key`, `Vec<Key>` → `Keys`, `Vec<String>` → `Strings`, a
  `WireEnum` → `Enum(T::WIRE)`, `EntityName<K>` → `Ref(K::KIND)`,
  `ScalarValue` → `Value`, a `Vec<T: Fields>` → `Rows(T::FIELDS)`). The
  `Vec` impls do not overlap: `Fields` is a domain trait and neither `Key`
  nor `String` implements it, which coherence can see.
- **Where the type cannot say it, an attribute does** (owner, 2026-12-10).
  The same type carries different kinds in different fields, so these are
  attributes, not inference:
  - `VarName` (an output variable) → `#[field(output = Row)]` etc.; the
    `BindingRole` differs per field (`OutputX`, `Row`, `Atlas`, `Ref`, …).
  - `CoordinateRef` → `#[field(coord = Point)]` / `Area`; the program
    entity kind differs per field.
  - `ScalarValue` narrowed to `number_expr`, `number` or
    `bounded(Bounded::…)`.
  A field of those types without its attribute is a derive error
  ("`output_row: VarName` needs `#[field(output = …)]`").
- **How the compile errors actually arise.** A proc macro sees tokens,
  not types or trait impls, so it cannot itself tell that a type lacks
  `FieldType` or that a `kind =` does not fit. The derive makes the
  compiler say it:
  - **Missing `FieldType`:** the generated table names
    `<T as FieldType>::KIND`, emitted with `quote_spanned!` at the field's
    type, and `FieldType` carries
    `#[diagnostic::on_unimplemented(message = "`{Self}` has no field kind", label = "add `impl FieldType` or a `#[field(kind = …)]`")]`
    (stable; toolchain 1.100). The error points at the field.
  - **A `kind` / `output` / `coord` that does not fit:** per field, the
    derive emits
    `const _: () = assert!(FieldKind::fits(<T as FieldType>::KIND, &OVERRIDE), "field `time`: kind number_expr does not fit ScalarValue");`
    `FieldKind::fits` is a `const fn` (a `match` on the two kinds; no
    `PartialEq` needed). The message is a literal the derive writes, so it
    names the field.
  - **Attribute syntax** (unknown key, wrong form): `syn::Error::new_spanned`
    from the derive itself.
- **Domain uses its own derive.** The generated code names
  `::sqyre_domain::…`; domain adds `extern crate self as sqyre_domain;` so
  the same expansion works inside domain and in persist and ui.
- **Key from serde.** The derive reads `#[serde(rename)]`, `rename_all`
  (`ActionKind` uses `tag = "type", rename_all = "lowercase"`), `skip` and
  `flatten`, and rejects serde attributes it does not model (`with`,
  `untagged`, `alias`) with a derive error, so it cannot silently guess a
  key. It re-implements serde's renaming, so the drift test (what serde
  writes vs. the visit's keys, for a filled value of every type) is kept
  permanently, not just for Phase 1D.
- **Every field is accounted for.** The generated `visit` destructures
  without `..`, and a struct field that is not a spec field needs
  `#[field(skip)]`: a new field without either does not compile, which the
  hand-written `field_list!` row list could not guarantee.
- **`FieldKey` per type.** The derive also emits one enum per type
  (`ActionFieldKey::WaitTime`, …) and `FieldSpec.key_id`. The UI's
  `help(key)` and `icon(key)` are exhaustive `match`es over these enums, so
  a new editable field without help or an icon does not compile. This
  replaces the help/icon coverage fitness test (plan 09 check 7).
- **Ranges** stay `Bounded` constants named in the attribute
  (`kind = bounded(Bounded::MAX_ITERATIONS)`): float bounds cannot be
  const generic parameters.
- **Where it lives.** `sqyre-fields-derive` depends only on `syn`, `quote`
  and `proc-macro2` (already in the tree through `serde_derive`); domain
  re-exports the derive. It is a leaf in the layer table, below domain.

### The spec says everything a form shows (domain)

`FieldSpec` gains what the editor needs to place a field, beside `Show`
(which already says where a value shows outside the editor):

```rust
pub struct FieldSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub needed: bool,
    pub show: Show,
    pub unit: Option<&'static str>,
    pub place: Place,            // new
}

/// Where the editor puts a field. Fields with the same group, in a row,
/// share one card; Advanced fields go in the form's one Advanced block.
pub struct Place {
    pub group: Option<&'static str>,   // `None`: the field's own card
    pub advanced: bool,
    pub editable: bool,                // false: not edited in a form (`root`, `subactions`, `elseactions`)
    pub order: u8,                     // position in the form; ties keep list order
}
```

- **Order is a hint.** `Place.order` sets a field's position in its form;
  field lists stay in wire order, and pills keep the order they have
  today. Fields without a hint keep list order (decision 7).
- **Modes are `ignores`.** A field its value ignores is hidden. Each
  struct's `ignores` is the only mode rule; the hand-written `if` in the
  editor goes away.
- **Widgets that are not plain fields become kinds.** Extras that sit beside
  a field today belong to its kind's widget: the coordinate preview to
  `Coord`, "Record a key" to `Key`, the process-window picker to a new
  `Window` kind (path and title as one value). Click's button picker and the
  press toggle become `MouseButton` and `Press` kinds, not combos. Data
  Editor tools are kinds too: atlas members are `Rows` with a grid face, a
  mask's shape and preview are a `Mask` kind, a search area's capture is an
  `AreaImage` kind (decision 8). A percent is a `Percent` kind with a
  slider (decision 3).
- **Composites recurse.** Condition clauses, prompt questions, assignments
  and list columns are `Rows`; `RowList::row_mut` gives each row as a
  `Visit`, and the walk recurses with the same placement rules. The `Rows`
  widget owns its rows' Add (header) and Remove (row menu) (decision 9).

### One walk paints every form (UI) — I15

```rust
// sqyre-ui/src/widgets/form.rs
pub(crate) fn form(ui: &mut egui::Ui, value: &mut dyn Visit, cx: &dyn ViewCx) -> FormResponse;
```

- **The walk is the only form.** It reads `ignores` first, then
  `visit_mut`; consecutive fields of one group go in one `wrapped_card`; a
  field with no group gets its own `card`; Advanced fields go in one
  `Disclosure` after the rest, so Advanced is never nested.
- **Problems at the field.** Each field widget shows its validate result
  as plan 05's `problem_icon` with the message in its tooltip, popped once
  when the problem is new.
- **One widget per kind.** `edit(spec, FieldMut)` is one exhaustive match:
  a new `FieldKind` without a widget does not compile. Labels come from
  `spec.label` (a short name), help from the `help` table by key, shown as
  the tooltip (decision 6), icons from a UI table by
  key (exhaustive matches over the derive's `FieldKey` enums, so a missing
  help or icon does not compile).
- **Only `widgets/` builds controls.** Leaf controls (`widgets::TextEdit`,
  `Checkbox`, `num_entry`, combos, pickers) become `pub(in crate::widgets)`;
  the layout helpers the walk uses (`card`, `wrapped_card`, `Disclosure`)
  become `pub(in crate::widgets::form)` once no surface needs them. Clippy
  bans the raw egui controls everywhere.
- **No pairing to get wrong.** `visit_mut` pairs each spec with its value
  in a macro whose visits destructure without `..`, so there is no call site
  where a spec meets the wrong value.
- **Services the widgets need** (catalog, icons, previews, pickers,
  recording targets, `Jobs`) travel in one `ViewCx`, built once per form
  by the host from plan 05's `Services`. A widget that needs a service the host did not give shows the field
  read-only with a reason, and a test covers each host.
- **Settings and entity forms are values too.** The settings structs and the
  entity field structs `#[derive(Fields)]`.
  A Settings group is a struct (or a slice of one); its rows are its fields.
  The keywords and gates of `settings_section!` stay, keyed by field.

### Lists (decision 12)

Today a growable list is built from whichever helpers its author chose:
`layout::search_list`, `layout::list_view` (`ListView`), `list_row`,
`list_nav`, `row_ids`, `widgets::search_row`, `search_field`,
`list_choice`, `context_menu`, the edit tip's `list_header` and
`remove_row_menu`, and the tag chip editor (about 3.7k lines across
`layout/list*`, `search_list.rs`, `row_ids.rs`, `list_choice.rs`,
`tags*`, `context_menu.rs`). Lists inside forms have no search at all.

```rust
// sqyre-ui/src/layout/list.rs
pub(crate) struct List<'a, T> { id, items: &'a mut Vec<T>, kind: ListKind }
impl<T: ListItem> List<'_, T> {
    pub(crate) fn show(self, ui: &mut egui::Ui, cx: &mut ListCx) -> ListResponse;
}
pub(crate) trait ListItem {
    fn name(&self) -> &str;                 // what search and the Name sort match
    fn row(&mut self, ui: &mut egui::Ui, cx: &mut ListCx) -> egui::Response;
    fn menu(&self) -> &'static [Command];   // plan 10: Delete, Duplicate, Rename, Remove
}
```

- **One search row.** Filter, the list's sort menu (`list-sort.md`), and
  its Add (plan 10's `New` command). A list with one Add kind shows one
  button; the macro tree shows Add Action and Add else.
- **One row.** `ListView` stays the body (keyboard nav, stable row ids,
  selection); each row's menu comes from `ListItem::menu`, run through plan
  10's dispatcher.
- **Rows fields are lists.** The `Rows` widget is a `List` whose items are
  row values walked by the form (decision 9); `Strings`, `Keys`, tags and
  atlas members are lists with their own row faces (chips, a grid).
- **Delete what it replaces.** `search_list`, `search_row` used as a list
  header, `list_header`, `remove_row_menu`, the tag chip editor's add/remove,
  and each panel's hand-built top bar.

### Layout — I16

- **Forms.** Forms have no layout code; the walk's placement rules are the
  `section-layout.md` rules, tested once in `widgets/form.rs`.
- **Surfaces.** The shell, tree, lists, pickers, logs, previews and overlays
  arrange other things, so they keep code of their own, but only through
  `layout/` helpers (decision 5). Clippy bans raw layout and bare labels
  outside `layout/` and `widgets/`:
  `Ui::{horizontal, horizontal_wrapped, vertical, with_layout, allocate_ui,
  allocate_ui_with_layout, scope, group, set_width, set_min_width,
  add_space, separator, collapsing, heading}`, `egui::Frame::{new, group,
  none, canvas}`, `egui::Grid::new`, `egui::ScrollArea::*`,
  `egui::CollapsingHeader::new`, `Ui::label` (decision 4). `layout/` and
  `widgets/` each carry inner
  `#![expect(clippy::disallowed_methods, reason = …)]` on the modules that
  wrap egui. The bans reach the whole workspace; outside `sqyre-ui` they hit
  three test labels in `sqyre-app/src/shell/mod.rs`, one label in
  `sqyre-app/src/android/preview_app_shot.rs` (both move to `text::*`) and
  the overlay sandbox binary, which already carries a reasoned `#[expect]`.
  The overlay has no other egui layout, so plan 06 taking it off `sqyre-ui`
  leaves nothing that needs `layout/`.
- **Test.** The geometry audit's baseline may only shrink: a new finding
  already fails. Phase 7 empties it scene by scene, then adds two checks:
  every focusable control's accessible name is a spec label or a button
  label, and controls in one card row share a baseline.

### Spacing and sizes (decision 14) — I16

```rust
// sqyre-ui/src/theme/scale.rs (sqyre-theme after plan 06)
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub struct Space(f32);            // pads, gaps, margins
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub struct Size(f32);             // sides, widths, minimums, point distances
impl Space { const fn new(pt: f32) -> Self; pub const fn pt(self) -> f32; }
impl Size  { const fn new(pt: f32) -> Self; pub const fn pt(self) -> f32; }
pub const SPACE_SM: Space = Space::new(/* from the inventory */);
pub const SIZE_ICON: Size = Size::new(/* … */);
const _: () = assert!(SPACE_XS.pt() < SPACE_SM.pt() /* && … */);  // like RADIUS_*

// sqyre-ui/src/layout/measured.rs
pub(crate) struct Measured(f32);  // built only in `layout/`, from egui and the scales
pub(crate) trait Points: sealed::Sealed { fn pt(self) -> f32; }  // Space, Size, Measured

// sqyre-ui/src/units.rs: one type per unit the inventory finds
pub(crate) struct Ratio(f32);     // zoom, gains, hysteresis, viewport fractions
pub(crate) struct PerSec(f32);    // settle rates, scroll speeds and friction
// times are `std::time::Duration`
```

- **Two scales, few steps.** Step values come from clustering what the
  code uses today (Phase 5C inventory), not from a design guess; the
  const asserts keep each scale ordered, as they do for `RADIUS_*` and
  `STROKE_*`.
- **Only the theme constructs a step.** `Space::new` and `Size::new` are
  private to the theme module (to the `sqyre-theme` crate after plan 06),
  so a surface cannot write a size; it can only name a step. Reading a
  step's points (`pt`) is public: extracting a number is harmless,
  constructing one is not.
- **Measured sizes are their own type.** A size from content, egui's style
  or the viewport is a `Measured`, built only inside `layout/`
  (`layout::metrics`, `layout::shell`'s side fractions, the
  `surface-sizing.md` rules). Scale values keep their type under the
  operations that stay on the scale (sum, a whole-number multiple,
  `min` / `max`); any other arithmetic is a `layout/` helper that returns a
  `Measured`.
- **Every egui size goes through `Points`.** The `layout/` and `widgets/`
  helpers that take a size (25 take an `f32` or `Vec2` today) take
  `impl Points`, and each egui call that takes a size or a space
  (allocation, min / desired / exact sizes, image sizes, painter shapes
  with a radius or stroke) gets a wrapper in `layout/` or `widgets/` that
  takes `impl Points`. A `Ratio`, `PerSec` or `Duration` is not `Points`,
  so a tuning value cannot become a size.
- **The theme installs spacing.** `theme::apply` sets egui's `Spacing`
  (item spacing, button padding, window and menu margins, indent, scroll
  bar spacing) from the spacing scale, so plain egui widgets follow it.
  Its doc comment ("egui defaults own `item_spacing`…") goes.
- **Roles are named steps.** `PILL_PAD`, a thumbnail gap, card padding and
  the pointer gap are roles whose values are `Space` steps, each with a
  test.
- **Gesture distances are sizes.** Swipe's commit and resistance
  distances, the image view's pan edge and scroll notch are distances in
  points, so they are `Size` steps, compared against the measured drag.
- **Lint.** Clippy bans the raw egui sizing calls outside `layout/` and
  `widgets/`, and the style setters (`Ui::spacing_mut`, `Ui::style_mut`,
  `Context`'s style setters) and `egui::Margin::{same, symmetric}` outside
  `theme/`.
- **Test.** Types cannot stop `layout/` and `widgets/` from handing egui a
  literal, since they call it raw. A source scan in
  `sqyre-app/tests/architecture.rs` fails on a bare float constant (`f32`,
  `Vec2`, `[f32; 2]`, `Margin`) anywhere in `sqyre-ui` outside `theme/`,
  and on a float literal passed as the size or space of an egui call in
  `layout/` or `widgets/`. Every tuning number is typed by its unit, so
  the scan has no opt-out. Its baseline may only shrink and is empty at
  the end of Phase 5C.

### One look: palette, strokes, text roles, drawn widgets (decisions 15–17) — I19

```rust
// theme (sqyre-theme after plan 06): built only here, like Space and Size
pub struct Color(Color32);   // a palette role
pub struct Line(f32);        // stroke widths (today's STROKE_*)
pub struct Radius(f32);      // corner radii (today's RADIUS_*)
pub enum Tint { Text, Weak, Accent, Ok, Warn, Danger /* … */ }   // text colours
pub enum TextRole { Title, Heading, Body, Field, Caption, Mono /* … */ }

// sqyre-ui/src/widgets/drawn.rs
pub(crate) struct Drawn<P: Points> { size: P, role: A11yRole, name: Name, sense: Sense }
pub(crate) fn drawn<P: Points>(ui: &mut egui::Ui, spec: Drawn<P>,
    paint: impl FnOnce(&mut Pen, Look)) -> Response;
pub(crate) struct Pen<'a> { … }  // rect, circle, line, path, text(TextRole, Tint), image(Texture)
```

- **Palette.** Roles replace `tokens.rs`'s colour constants and
  `action_colors.rs`. `RADIUS_*` and `STROKE_*` become the `Radius` and
  `Line` scales with their ordering asserts. `Color::rgba()` is public so
  the overlay's rasterizer paints from the same palette.
- **Visuals installed once.** `theme::apply` sets egui's visuals for every
  widget state (inactive, hovered, active, open, selection, window, popup,
  tooltip) from the palette. Decision 14 already bans the style setters
  outside `theme/`.
- **Text roles.** `text::styled(role, tint, s)` is the one way to make
  styled text. Every widget that shows text takes a role and a tint;
  painted text goes through `Pen::text`; elision and centering take a
  role. Italics, underline and other variants exist only as roles the
  inventory finds.
- **Contrast once.** A tint is a palette colour valid for text, so one
  test checks every tint against every surface fill (WCAG AA, 4.5:1).
- **Drawn widgets.** `drawn` sets the accessibility info from the role
  and the `Name` (from the help registry or a label, per
  `accessible-names.md`), sets the cursor from the role (a button gets a
  pointing hand, a splitter a resize cursor), and gives the paint closure
  the theme's `Look` for the widget's state, so drawn widgets react the
  same way egui's do. `Pen` takes only `Color`, `Line`, `Radius`,
  `TextRole`, `Tint` and `Points`.
- **Lint until Phase 11.** Clippy bans `Color32`'s constructors and
  constants, `Stroke::new`, `CornerRadius`'s constructors, the
  `RichText`, `FontId`, `TextStyle` and `LayoutJob` types, `Ui::painter`,
  `Ui::allocate_*`, `Ui::interact`, `Response::widget_info` and
  `Context::set_cursor_icon` outside `theme/`, `text/` and
  `widgets/drawn.rs`. Phase 11 turns each ban into a compile error outside
  `sqyre-ui`.

### Surfaces (decision 25) — I18

In `sqyre-ui/src/layout/surface/`.

```rust
pub(crate) enum SurfaceKind {
    HoverTip,  // help and elided-text tips (decision 25)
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
  `surface-sizing.md`'s rules and the size scale (decision 14). Per-surface ratchet
  guards go.
- **Pages and pickers.** A surface belongs to the page it opened on;
  showing another page closes that page's surfaces in `Surfaces`, before
  anything paints. A `Picker` takes over its page's right panel while open;
  the shell reads that from `Surfaces` instead of asking each host.

### The kind table (draft; step 24 confirms it)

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

### Maps in two tiers (decision 26)

| General map | Building block | Owning type | From |
|-------------|----------------|-------------|------|
| `views.md` | Node | `sqyre_ui::App` and the walk | new: type shape → presentation, depth → panel, place slots, paths, intents |
| `surfaces.md` | Surface | `layout::surface::Surface` | `dismissal.md`; `keyboard-focus.md` (layer, Esc and Enter); `surface-sizing.md` (surface size); `action-view-tip.md` (hover and pin); `prompts.md` (the modal) |
| `blocks.md` | Block | `layout::Section`, cards | `section-layout.md`, `surface-sizing.md` (fill rows, fixed media, elided text) |
| `theme.md` | Look | `sqyre-theme` (scales, palette, text roles) | `spacing-roles.md`, with step 18k's palette, stroke, radius and text-role rules |
| `lists.md` | Collection | `layout::List` | itself, `surface-sizing.md` (card grids), the search row (step 11a) |
| `field-widgets.md` | Field | `widgets::form` | step 1 |
| `commands.md` | Command | plan 10's `Command` | itself, `prompts.md` (when to ask, verbs) |
| `problems.md` | Problem | `ui::problems::Problems` (plan 05) | plan 05 step 7 |
| `entities.md` | Entity | `Library::commit` | itself |
| `accessible-names.md` | Names and help | the help registry | itself |
| `live-updates.md` | Repaint | `layout::repaint::Repaint` | step 32 |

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

### egui only in the renderer (decision 27) — I20

| Crate | Concern | egui |
|---|---|---|
| `sqyre-theme` | the look as data: palette, scales, text roles, fonts, brand | no |
| `sqyre-ui` | the renderer: the walk, the widget set, surfaces, the shell, repaint, renderer state, the texture store | yes |
| `sqyre-app` | the root tree, view state, the dispatcher, `ViewCx` data, wiring | no |

- **The public surface names no egui type.** `sqyre-ui` exports `run`,
  `App`, `Path`, `Intent`, `ViewCx`, `SurfaceKind` and the theme's types;
  the app never holds a `Ui`. Stable Rust cannot mark a dependency private
  (Cargo's `public-dependency` is unstable), so one scan in
  `architecture.rs` fails on an egui type in `sqyre-ui`'s public items;
  the denied `exported_private_dependencies` lint replaces it once that
  is stable.
- **Tests.** `sqyre_ui::test::Harness` (feature `test-support`) wraps
  `egui_kittest` and finds widgets by accessible name and role, so the
  app's tests need no egui.

### Repaint and renderer state (decision 28)

- **Repaint.** `Repaint::{Tick(Duration), At(Instant)}` and a `Waker`
  (today's `DrainWaker`, which keeps nudging until its queue drains). A
  `Tick` repaints at its pace while the animated widget shows and stops
  when it does not; `At` serves deadlines; services get a `Waker` from
  `App`. There is no plain repaint, so the idle-window freeze is fixed
  once. The overlay gets its wake-up from the app as a callback (plan 06).
- **Renderer state.** `trait State { type Value }`, keyed by path and type:
  two kinds of state cannot collide, and a value's type is checked when it
  compiles. The three uses of egui's persisted memory move to settings.
- **Texture store.** `icons/cache.rs` becomes the one store: handles by
  key, freed after they go unused. The other nine loaders use it.
- **Clipboard and window.** `copy(text)`, which never logs what it copies,
  and a typed subset of window commands (focus, minimize, title, close).
  The cursor is set only from a drawn widget's role (decision 15).

## Steps

### Phase 0: behavior first

1. **Example Maps.** New general map `field-widgets.md`: the kind → widget
   table; one label per field; help and icon by key; hidden when ignored;
   each field's default. Placement only maps the spec onto
   `section-layout.md`: a group's fields share a card and advanced fields go
   in the form's Advanced block; what a card and Advanced are (one card,
   Advanced last and never nested) stays in `section-layout.md`, linked,
   not restated. Because every form is the
   walk, the field rules other maps state for one surface become
   field-widgets rules for every form, and move there with their examples:
   - `action-tree.md`'s **Number ranges**, **Field checks** (one label shared
     by the editor, its checks and its pick buttons; "set" / "record" /
     "add"; fields unused in the current mode are neither checked nor
     shown) and **Pills and tip** (pills in editor order, units, "Not set").
     `action-tree.md` keeps the tree: row menu, drag and drop; its edit tip
     is generated (cites the walk's tests).
   - `var-ref-fields.md` folds in as the section for the `{var}` value and
     variable-name kinds (chips when idle, token autocomplete, unknown
     names warn); the map is deleted and the index links the section.
   - `waiting-actions.md`'s "each mode hides the other's fields" is the
     ignored-field rule, and Prompt's question pickers (point list,
     search-area cells, item grid, atlas list, text) are the field kinds'
     widgets: both link field-widgets. A blank action's defaults (Wait's
     Timed duration in `waiting-actions.md`, a detection's Center Square
     region in `search-detection.md`) are its fields' defaults, stated in
     field-widgets.
   `settings-preferences.md`: rows are a group's fields.
   `data-editor-forms.md`: entity forms are generated.

### Phase 1: lint the remaining raw controls

2. Done (`841af1e2`): ban `egui::DragValue::new` and
   `egui::ComboBox::{from_id_salt, from_label, new}`.
3. `widgets::percent_slider` (themed, help tip) and ban
   `egui::Slider::new`; the sound volume row uses it (it becomes the
   `Percent` kind's widget in step 5, decision 3).

### Phase 1D: derive the field spec (before Phase 2)

3a. **Crate.** `sqyre-fields-derive` with the derive generating `Fields`
   and `Visit` for structs; workspace deps `syn`, `quote`, `proc-macro2`
   (`cargo deny`, `make machete`); domain's `extern crate self as
   sqyre_domain`; expansion tests (`trybuild` compile-fail cases: unknown
   attribute, unsupported serde attribute, kind that does not fit the type,
   a missing `FieldType`, an output or coord field without its attribute,
   a field with neither spec nor `#[field(skip)]`).
3b. **`FieldType`** in domain for the value types, with
   `#[diagnostic::on_unimplemented]`; `const fn FieldKind::fits`;
   `FieldKind` inferred where the type says it, from `output` / `coord` /
   `kind` attributes where it does not.
3c. **Newtypes** `EntityName<K>` and `VarName`, `#[serde(transparent)]`,
   each with a private field and `key() -> &NameKey` (plan 03),
   one commit per field family (references, then outputs), with the
   golden round-trip unchanged. `VarName` has no role parameter: the role
   stays on the field (`#[field(output = …)]`).
3d. **Row and nested structs** (`ConditionClause`, `ConditionBlock`,
   `VariableAssignment`, `PromptQuestion`, `ListColumn`, `WaitTilFoundConfig`,
   `MatchOrder`, detection data structs) move from `field_list!` to the
   derive; the expansion is compared with the old `FIELDS` by a test that
   lives for this phase only.
3e. **Enums:** the derive on `ActionKind` (variants, `flatten`, `ignores`)
   generates `ActionType::fields()` and the visits; delete `action_fields!`.
3f. **Delete `field_list!`**, `f(...)` row helpers and the phase-only
   comparison test; `fields.rs` keeps `FieldSpec`, `FieldKind`, `Show`,
   `FieldRef` / `FieldMut`, `Bounded` and `FieldType`.
3g. **Rules.** `crates/AGENTS.md` and the `crate-boundaries` skill: a
   field is added once, on its type, with `#[field(...)]`.

### Phase 1E: the tree's model (before Phase 2)

3h. **`Path`.** Segments (field key, entity name key, row id), built by the
   walk; tests: a node keeps its path across frames, and a rename intent
   moves the state under the old path to the new one.
3i. **`Intent` and the dispatcher.** The intent enum in `sqyre-ui`; the
   app's dispatcher applies a frame's intents in order after the frame
   (headless table test: each intent's effect on the view state and the
   library).
3j. **View state.** The app's `ViewState` (selection per collection path,
   drafts by path, the open prompt and surfaces) and the renderer's typed
   state keyed by path (decision 28).
3k. **Presentations.** `Show` becomes row / summary / form, set by
   `#[field(summary)]`; the walk takes a presentation (decision 23).
3l. **`ViewCx`** replaces `FieldCx`: the names of a kind, images, capture
   and the services widgets need, built by the app from plan 05's
   `Services`.

### Phase 2: the walk, on flat action types

4. `Place` in `FieldSpec`, set by `#[field(place(...))]` (all `None` / not advanced / editable except
   `root`, `subactions`, `elseactions`; `order` set where today's editor
   order differs from list order). The derive's `FieldKey` enums land
   here, with the UI's `help` and `icon` as exhaustive matches over them:
   a missing help or icon is a compile error (no table test needed).
5. `widgets::form` and `edit` over `FieldMut`, each kind wrapping today's
   helper; table test: every blank `ActionType` renders through the walk
   with each editable label once.
6. Move the action types whose editor is already a flat list of fields
   (Type, Loop, While, RunMacro, SaveVariable, ForEachRow, ForEachCell,
   LoopJump, Prompt message) to the walk; delete their arms in `edit.rs`.
   One commit per handful, each with a layout-audit run; lands with plan 10
   step 11 (the tip's draft, saved by its own header Save).

### Phase 3: kinds for what is not a plain field yet

7. `MouseButton` and `Press` kinds (Click, Key).
8. `Key` widget with Record (Key, Wait continue key, hotkeys).
9. `Coord` widget with preview and picker (Move, ForEachCell, detection
   search areas).
10. `Window` kind (FocusWindow).
11. Placement hints on Move (smooth group, Advanced), Wait, detection
   branches (`WaitTilFoundConfig`, `MatchOrder`), Image Search, OCR, Find
   Pixel, Navigate; move each to the walk and delete its arm, one action
   family per commit.
11a. **`layout::List`** (decision 12): search row with filter, sort and
   Add; `ListView` body; row menus from plan 10's `Command`. Tests for
   search, Add, row menu and keyboard nav on a fixture list; the
   `lists.md` map gains the rule "every growable list has a search row
   with its Add" and becomes the one home of the search row: its layout
   (now in `lists.md`), focus on open (now in `keyboard-focus.md`), the
   Settings filter (`settings-preferences.md`) and each panel's search row
   (`app-shell.md`) are stated there once and linked from the others.
11b. Move the panel lists to it, each in the commit of its plan 10 Phase 3
   step (macro list 8, macro tree 10 with its new search row, Variables 12,
   programs 15, entity lists 16, icon variants 17); delete
   `search_list` and each panel's hand-built search row with its last user.
12. `Rows` widget as a `List` recursing into conditions, assignments,
   prompt questions and list columns, with Add (search row) and Remove (row
   menu) through plan 10's `Command`
   (decision 9); delete `clauses_editor`, `assignments_editor`,
   `prompt_questions_editor`, `list_columns_editor`, `list_header` and
   `remove_row_menu`. `Strings`, `Keys` and tags become lists in the same
   step (tag chip editor's add/remove deleted).
13. Delete `edit.rs`'s per-kind match and the helpers it was the last user
   of; leaf controls become `pub(in crate::widgets)`.

### Phase 4: Settings from specs

14. `#[derive(Fields)]` on the settings structs, with placement for
   Advanced rows.
15. `settings_section!` keys rows by field; each group paints with the
   walk; each row's sentence becomes its field's help (tooltip) and its
   label a short name (decision 6); delete `SettingsRows`'s field helpers
   and the group painters.

### Phase 5: entity forms (with plan 10 steps 6 and 16, after plan 07)

16. The `Mask`, `AreaImage` and atlas-member kinds and their widgets, over
   the domain entity types (with `#[derive(Fields)]`) plan 07 steps 2–3 add
   (decision 8).
17. Each tab's form is the walk over its typed draft (plan 10 step 6),
   landing with plan 10 step 16. Delete `FormState`, `EntityForm`,
   `FormDrafts` and `data_editor/forms/*`.
18. Macro meta (plan 10's `MacroMeta`) and the variable editor (a derived
   `VariableDecl` replacing `VARIABLE_DECL_FIELDS`) through the walk,
   landing with plan 10 steps 9 and 12. `MACRO_FIELDS` becomes the
   `MacroMeta` table plus `root`, so the wire check reads the same list.

### Phase 5B: builders (decision 13)

18a. **`ui::suggest`**: one suggestion source from the derived specs,
   catalog and macros; the YAML builder's completions (`context.rs`) and
   the AI builder's `@` tokens (`collect_suggestions`,
   `filter_suggestions`, `push_catalog_suggestions`) read it; delete the
   copies. After Phase 1D.
18b. **Prompt from the spec.** `build_prompt` lists each type's fields from
   `ActionType::fields()`; a snapshot test pins the prompt. After Phase 1D.
18c. **One YAML editor.** "Open in YAML Builder" takes the AI reply into a
   new YAML draft; delete the AI builder's import box, its Validate /
   Import buttons and `PromptBuilderOutcome::ImportMacro`. The
   `app-shell.md` macro-builders rules change in the same commit (import
   validation becomes the YAML builder's).
18d. **One save path**, with plan 10 step 13: Apply produces ops and is the
   middle floating panel's Save.
18e. **One problem icon**, with plan 05 step 7: both builders report their
   check through `Problems` on the builder's icon; their `StatusBanner`s
   go.

### Phase 5C: spacing and size scales (decision 14)

18f. **Inventory.** Every number in `sqyre-ui` that places or tunes
   something: literal constants, `add_space(n)`, `Margin::*`, spacing
   writes, the sizes in `layout/`, and literals passed to egui sizing and
   painter calls. Classify each as spacing role, fixed size (gesture
   distances included), measured size, or tuning by unit (time, ratio,
   rate); the table goes in the commit that adds the types. Update
   `spacing-roles.md` examples for the scales and the installed spacing.
18g. **Types and scales.** `Space` and `Size` with their steps and ordering
   asserts in `theme/scale.rs`; `Measured` and the sealed `Points` in
   `layout/`; `Ratio`, `PerSec` (and any other unit the inventory finds) in
   `units.rs`. `theme::apply` installs egui's `Spacing` from the spacing
   scale (map example and test: the installed spacing equals the scale).
   Move `FLOATER_MIN_*` and `ICON_SIZE` onto the size scale; delete
   `HAIRLINE_STROKE` for `STROKE_HAIRLINE`. `trybuild` cases: `Size::new`
   and `Measured` construction outside their modules do not compile. Land
   the scan test with its baseline.
18h. **Wrappers.** The `layout/` and `widgets/` helpers that take an `f32`
   or `Vec2` size take `impl Points`; each egui sizing or painter call the
   inventory found used outside `layout/` and `widgets/` gets a wrapper
   that takes `impl Points`.
18i. **Move.** One module per commit: each spacing number becomes a role on
   a `Space` step, each fixed size a `Size` step, each measured size a
   `layout/` helper returning `Measured`, each tuning number its unit
   type; the scan baseline shrinks with each. Each commit runs the layout
   audit and screenshots its scenes; swipe and image-view tests pin the
   gesture behavior at the new steps.
18j. **Lock.** Clippy bans the raw egui sizing calls outside `layout/` and
   `widgets/`, and the style setters and `Margin::{same, symmetric}`
   outside `theme/`, each with the inner `#![expect]` in its wrapper
   module; the scan baseline is empty.

### Phase 5D: one look (decisions 15–17)

18k. **Inventory.** Every colour, stroke, radius, text style and
   self-painted widget. Classify colours into palette roles, text into
   roles and tints, and painted widgets by accessible role; the table goes
   in the commit that adds the types. `spacing-roles.md` gains the palette,
   stroke, radius and text-role rules (step 48 moves them to `theme.md`);
   `accessible-names.md` gains "every drawn widget has a role and a name".
18l. **Palette, `Line`, `Radius`.** The types, with ordering asserts;
   `theme::apply` installs the visuals; `trybuild` cases for construction
   outside the theme; the contrast test. The overlay reads the palette
   (through `sqyre-theme` if plan 06 step 6 has landed).
18m. **Text roles and tints.** Fonts and the role table installed by the
   theme; `text::*` helpers become roles. Test: each role renders at its
   installed size and family.
18n. **`widgets::drawn` and `Pen`.** Table test: every accessible role gets
   its accessibility info, cursor and state looks.
18o. **Move.** One module per commit: colours to roles, strokes and radii
   to steps, text to roles and tints, each self-painted widget to `drawn`.
   Each commit screenshots its scenes.
18p. **Lock.** The clippy bans above, with the inner `#![expect]` in
   `theme/`, `text/` and `widgets/drawn.rs`.

### Phase 6: lint raw layout

19. Move each surface's raw layout onto `layout/` helpers, adding a helper
   where none fits (one commit per module; new helpers get their
   `section-layout.md` or `spacing-roles.md` rule and test), then add the
   layout bans with the inner `#![expect]` in `layout/` and `widgets/`
   (decision 5).
20. `ui.label` → `text::*`, one module per commit, then ban `Ui::label`
   (decision 4).

### Phase 7: audit and checks

21. Empty `layout_baseline.txt` scene by scene (one commit per scene); add
   the accessible-name and row-baseline checks.
22. Checks: help and icons are already compile-time (step 4);
   `layout_baseline.txt` is empty (test). The accessible-name walk is
   shared with plan 10 step 22.
23. **Rules.** `crates/AGENTS.md`: forms are generated from the field spec;
   no hand-written form code; a new field needs its spec, help and icon.
   Update the `egui-layout-gotchas`, `ui-usability` and `crate-boundaries`
   skills to point at `widgets::form` and the layout bans.

### Phase 8: surfaces (decision 25)

24. **Inventory.** Every surface in `sqyre-ui` and `sqyre-app` (raw
    `Window` / `Area` / `Popup`, every hover tip, every Esc, outside-press,
    key-consume and size-holding site), classified by kind; the table goes
    in the commit message. The owner reviews the kind table before step 26.
25. **`surfaces.md`.** The kind table and the general rules (the top layer
    owns the keys, families, Esc steps back once, closing other than by
    confirm is Cancel, size and hold still, pages close their surfaces),
    with their examples, moved from `dismissal.md`, `keyboard-focus.md`,
    `surface-sizing.md`, `action-view-tip.md` and `prompts.md`. Behavior
    only; `dismissal.md` is deleted and the others link `surfaces.md`.
26. **`layout::surface`.** `SurfaceKind`, `Surface`, `Surfaces`, `Keys`,
    with the five matches; a headless table test drives one fixture
    surface of each kind through open, keys, outside press, Esc, pin and
    resize.
27. **Kind-table check.** `map_citations.rs` compares `surfaces.md`'s
    table with `SurfaceKind`.
28. **Keys through surfaces.** Shell shortcuts and focused keys read the
    shell's `Keys`; lists, autocomplete and field widgets take `&mut Keys`.
29. **Move every surface family**, one commit each, after Phase 6 for its
    modules: popups; menus; pickers and Add Action (the shell reads the
    open picker from `Surfaces`); tips; prompts; recorders; floaters. Each
    deletes its own Esc, outside-press and size-holding code and turns its
    ratchet test into a row of step 26's table test.
30. **Hover tips** through `Surface::hover_tip` (about 64 calls in 35
    files), a few modules per commit; `accessible-names.md` gains "every
    hover tip goes through it".
31. **Lock.** Clippy bans `egui::Window::new`, `egui::Area::new`,
    `egui::Popup::*`, `egui::Modal::new`, `InputState::{consume_key,
    consume_shortcut, key_pressed}` and egui's tooltip calls
    (`Response::on_hover_*`, `on_disabled_hover_*`, `show_tooltip*`)
    outside `layout::surface`. Delete `parent_popup`,
    `register_nested_popup`, `edit_tip_clicked_outside` and the public use
    of `is_top_layer` / `focused_in_layer`.

### Phase 9: repaint, renderer state, textures (decision 28)

32. **`live-updates.md`.** An animation keeps moving on an idle, unfocused
    window; work queued by a hotkey or an overlay click runs without input
    to the window; an animation stops repainting when it is no longer
    shown. The examples move in from the code comments that state these
    rules today.
33. **Repaint.** `Repaint` and `Waker` in `layout/repaint.rs` with a test
    per variant; move about 120 calls, one directory per commit; clippy
    bans `Context::request_repaint*` outside it.
34. **Renderer state.** `State` keyed by path in `layout/state.rs`
    (`trybuild`: a read with the wrong value type does not compile); move
    the 33 sites; the three persisted uses go to settings; clippy bans
    egui's memory data access and `Id::new` outside `layout/`.
35. **Texture store** in `widgets/texture.rs` from `icons/cache.rs`; move
    the nine other loaders.
36. **Clipboard and window commands**; move the callers.
37. **`widgets::tree`** over `egui_ltreeview`; the action tree uses only
    its types.

### Phase 10: everything is a node (decisions 18–22)

38. **The root.** `Sqyre`, `Page` and the shell's placement by depth and
    `place`; every page starts as a hand-drawn leaf. `views.md` (new
    general map: type shape → presentation, depth → panel, place slots,
    paths, intents) with its examples citing the walk's placement tests.
39. **Settings** is the `Settings` tree (with Phase 4).
40. **Data Editor** is programs → kinds → entities, with plan 10 steps
    15–17 and Phase 5.
41. **Macro page** is macros → macro (meta, tree, variables), with the
    action tip as the tree's surface, with plan 10 steps 8–14.
42. **Toolbars and status.** Run state, history and the problems icon are
    root fields with their `place`.
43. **The rest.** The palette (the reachable commands), logs, the run
    prompt, the recorder, permissions and startup become nodes, one commit
    each.
44. **Delete the leaf type.** Test: every widget id is a path.

### Phase 11: egui only in the renderer (decision 27)

45. **`sqyre_ui::run`.** The app implements `App`; its `eframe::App` impl
    and the egui uses left in `shell/`, `permissions/`, `startup/`,
    `android/`, `services/tray/` and `hotkeys/focused_keys/` go.
46. **Lock.** Remove the egui crates from `sqyre-app`, dev-dependencies
    included; `deny.toml` `[bans] deny` entries for them with
    `wrappers = ["sqyre-ui", "sqyre-overlay"]`; delete the clippy bans that
    only guarded the app (the bans between `sqyre-ui`'s own modules stay);
    add the boundary scan. `trybuild`: app code cannot name egui.
47. **Rules.** `crates/AGENTS.md`, `docs/DEVELOPING.md`, and the
    `crate-boundaries`, `egui-layout-gotchas`, `ui-usability` and
    `egui-interaction-testing` skills describe the tree, the renderer and
    the boundary.

### Phase 12: maps in two tiers (decision 26)

48. `blocks.md` from `section-layout.md` plus `surface-sizing.md`'s
    content rules; `theme.md` from `spacing-roles.md`; card grids into
    `lists.md`; `prompts.md`'s when-to-ask and verbs into `commands.md`.
    Delete the emptied maps.
49. Screen maps keep only what is specific to them; `app-shell.md` loses
    its mechanism lines and restated general rules.
50. README index: general maps with building block and owning type, then
    screen maps, then runtime maps. The kind-table check covers
    `field-widgets.md` and `entities.md`.

### Phase 13: the overlay renders the same types (decision 29)

51. With `overlay-host-consolidation.md`: the overlay's button faces and
    hub menu are walked from the same view types and painted by its
    rasterizer from `sqyre-theme`.

## Questions

None open. The six earlier questions were answered on 2026-12-10
(decisions 3–8); whether plain hover tips are a surface kind (decision 25)
and the crate layout (decision 27) were answered the same day. How the size check tells tuning from sizes was answered
the same day by typed scales (decision 14): every number is typed by its
unit, so nothing needs an opt-out.

## Tests

- Walk tests in `widgets/form.rs`: grouping, Advanced last and not nested,
  ignored fields hidden, rows recursing (steps 5, 11, 12).
- Table test: every blank `ActionType`, settings group and entity kind
  renders through the walk with each editable label once (steps 5, 14, 16).
- Help and icon for every editable key: compile-time, through the
  `FieldKey` exhaustive matches (step 4).
- Coverage floor for `widgets::form` (placement, grouping, order and
  hiding are logic, not painting).
- Kittest accessible-name walk per form (step 21).
- Geometry audit baseline empty (step 21).
- Scales ordered (const asserts); `Size` / `Space` / `Measured` built
  outside their modules do not compile (`trybuild`); installed spacing
  equals the spacing scale (step 18g); size scan baseline empty
  (step 18j).
- `Color`, `Line`, `Radius` built outside the theme do not compile
  (`trybuild`); every tint meets contrast on every surface fill; every
  text role renders at its installed size; every accessible role gets its
  info, cursor and looks through `drawn` (steps 18l–18n).

- The tree: placement by depth and `place`; paths stable across frames
  and moved by a rename; the dispatcher's intent table; every widget id
  is a path (steps 3h–3j, 38, 44).
- Surfaces: the kind table test; with each kind on top, shell shortcuts
  get no keys; a press inside a child keeps the parent open and a press
  outside the family closes all of it once; showing another page closes
  the last page's surfaces before anything paints; `surfaces.md`'s table
  matches `SurfaceKind` (steps 26–28).
- Repaint and state: each repaint variant asks for a paced repaint and
  stops when hidden; a queue filled off the UI thread drains without
  input; two widgets with the same state type keep separate values
  (steps 33, 34).
- Boundary: `cargo deny check bans` rejects egui in `sqyre-app`; the scan
  finds no egui type in `sqyre-ui`'s public items; app code naming egui
  does not compile (`trybuild`, step 46).

## Risks

- **Proc-macro errors.** Diagnostics from a derive are harder to read than
  from `macro_rules!`. Each attribute error names the field and the
  expected form (`syn::Error::new_spanned`); type errors come from
  `on_unimplemented` and named const asserts (see Design); the `trybuild`
  cases pin the messages.
- **`trybuild` output follows the compiler.** Its `.stderr` files record
  rustc's exact text, so each `rust-toolchain.toml` bump may need them
  re-blessed (`TRYBUILD=overwrite`). Keep the cases few and the asserted
  messages ours (the literal strings above), not rustc's.
- **serde parity.** The derive re-implements serde's key rules; the
  permanent drift test is what keeps them equal.

- **Visible changes.** A generated layout differs from some hand layouts
  (card grouping, order). Each move runs the layout audit and screenshots
  the scene; a change the map does not already allow gets its rule first.
- **Domain carries placement.** `Place` is a UI fact in `sqyre-domain`, like
  `Show`. It holds only group, advanced, editable and order, never sizes or icons.
- **Services.** Some widgets need app services (pickers, recording). One
  `ViewCx` per form keeps them in one place; hosts that lack a service get
  a read-only field, not a hidden one.
- **Arithmetic friction.** Newtypes make size math wordier. Only the
  operations that keep a value on the scale are defined; the rest is a
  `layout/` helper, which is where measured math belongs anyway.
- **Gesture feel.** Moving swipe and pan distances onto `Size` steps can
  change them by a few points; their tests pin the behavior, and a step
  that changes it is a map change first.
- **The whole app moves at once.** Installing spacing from the scale
  changes every surface's look in one commit (18g). Its screenshots cover
  every audit scene, and step values that change a scene the map does not
  already allow get a map rule first.
- **The palette merges near-duplicates.** Folding 37 call-site colours
  and the text overrides into roles changes some shades, and text roles
  can move some sizes by a point. Screenshots per module (18o); a change
  the maps do not already allow gets its rule first.
- **The attribute set grows.** Every special case will ask for an
  attribute. Decision 22 keeps the set closed: a special case is a new
  type mapped onto an existing widget. A review that adds an attribute
  changes decision 22 first.
- **Generated UI can feel generic.** Consistency is the aim; polish comes
  from the widgets and the theme, which every screen then shares.
- **Behavior changes at the edges.** Surfaces that handled Esc or outside
  presses their own way follow their kind; step 24's inventory lists each
  difference, and one the maps do not allow gets a rule (or a kind) first.
- **The transitional leaf.** Hand-drawn pages coexist with generated ones
  until Phase 10 ends. The leaf has no other user and step 44 deletes it.
- **egui upgrades** land in one crate; the app never sees them.
- **Churn.** Phases 2–5 replace most editor code. One action family, one
  settings section or one entity kind per commit keeps each reviewable.

## Done when

- Every form (action tip, Settings groups, Data Editor entity forms, macro
  meta, variable editor) is the walk over its value; each field kind has
  exactly one widget; nothing outside `widgets/` edits a value (I15).
- Raw egui layout and bare labels are used only in `layout/` and
  `widgets/`; the geometry audit baseline is empty (I16).
- Each field is declared once, on its type (`#[derive(Fields)]`);
  `field_list!`, `action_fields!` and the `f(...)` rows are gone.
- Every growable list is a `layout::List` with a search row holding its
  Add; the list helpers it replaced are gone.
- The two builders share one YAML editor, one suggestion source, one
  prompt schema, one save path and one status.
- `edit.rs`'s per-kind match, `FormState`, `EntityForm`, `FormDrafts`,
  `SettingsRows`'s field helpers and the ~25 field helpers are gone.
- Every pad, gap, margin and fixed size is a `Space` or `Size` step that
  only the theme constructs; measured sizes are `Measured`; every egui size
  goes through `Points`; every tuning number has a unit type; only the
  theme changes egui's spacing; the size scan's baseline is empty (I16).
- The whole UI is one recursion over the app's root value: every element
  is the view of a node, every widget id is a path, and every interaction
  is an intent applied by the app's dispatcher (I15).
- Every window, tip, popup, menu, picker, prompt, recorder and floating
  panel is a `Surface` of one kind; no module outside `layout::surface`
  builds an egui window, area, popup or tooltip or reads Esc, Enter or
  shortcut keys from input; `surfaces.md` is checked against
  `SurfaceKind` (I18).
- egui and its add-on crates are dependencies only of `sqyre-ui` and
  `sqyre-overlay`; `sqyre-app` has no UI code; every repaint names its
  reason; renderer state is typed and keyed by path; one texture store
  (I20).
- The maps README lists one general map per building block with its
  owning type; screen maps keep only what is specific to them.
- Every colour, stroke width and corner radius is a theme type that only
  the theme constructs, and the theme alone sets egui's visuals; every
  piece of text is drawn with a text role and a tint; every self-painted
  widget is `widgets::drawn` with an accessible role and name (I19).
