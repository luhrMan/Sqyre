# Plan 11: editors generated from the field spec

Status: in progress. Step 2 is done (2026-12-10, `841af1e2`). Findings: S31, S32,
S33. Invariants: I15, I16. Scope: `sqyre-domain` (`action/fields.rs`),
`sqyre-persist` (settings and entity field structs), `sqyre-ui` (`widgets/`,
`layout/`, `action_tooltip/`, `data_editor/`, `settings/`,
`macro_page/meta.rs`, `variables_panel.rs`), `clippy.toml`, `sqyre-app/tests/`
(layout audit, architecture fitness). Behavior maps:
[`section-layout.md`](../docs/examples/ui/section-layout.md),
[`spacing-roles.md`](../docs/examples/ui/spacing-roles.md),
[`action-tree.md`](../docs/examples/ui/action-tree.md),
[`settings-preferences.md`](../docs/examples/ui/settings-preferences.md),
[`data-editor-forms.md`](../docs/examples/ui/data-editor-forms.md), and a new
`field-widgets.md`.

Builds on [`one-field-table.md`](../docs/plans/one-field-table.md) (the
`FieldSpec` table, `visit_mut`, `ActionKind::ignores`) and **reverses its
decision that the editor keeps hand-written layout** (owner, 2026-12-10).
Phase 5 lands with plan 10's `Drafts` (step 6) and its Data Editor step (16).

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
`DragValue`, `Slider` or `ComboBox` (step 2 adds the first two;
`settings/sound.rs` still uses a raw `Slider`).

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

## Design

Each rule is enforced in three layers: **lint** (clippy bans the raw egui
call), **type** (visibility makes the wrong call impossible to write), and
**test** (a headless walk checks what types cannot).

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
    pub editor: bool,                  // false: not edited in a form (`root`)
}
```

- **Order is wire order.** Fields are listed in the order the editor shows
  them; serde writes keys by name, so reordering a list does not change the
  file. Where the pill order differs (Loop's count leads its pill), `Show`
  carries a pill rank instead (Question 5).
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
  `AreaImage` kind (Question 6).
- **Composites recurse.** Condition clauses, prompt questions, assignments
  and list columns are `Rows`; `RowList::row_mut` gives each row as a
  `Visit`, and the walk recurses with the same placement rules.

### One walk paints every form (UI) — I15

```rust
// sqyre-ui/src/widgets/form.rs
pub(crate) fn form(ui: &mut egui::Ui, value: &mut dyn Visit, cx: &mut FieldCx<'_>) -> FormResponse;
```

- **The walk is the only form.** It reads `ignores` first, then
  `visit_mut`; consecutive fields of one group go in one `wrapped_card`; a
  field with no group gets its own `card`; Advanced fields go in one
  `Disclosure` after the rest, so Advanced is never nested.
- **One widget per kind.** `edit(spec, FieldMut)` is one exhaustive match:
  a new `FieldKind` without a widget does not compile. Labels come from
  `spec.label`, help from the `help` table by key, icons from a UI table by
  key (a fitness test checks every editable key has both).
- **Only `widgets/` builds controls.** Leaf controls (`widgets::TextEdit`,
  `Checkbox`, `num_entry`, combos, pickers) become `pub(in crate::widgets)`;
  the layout helpers the walk uses (`card`, `wrapped_card`, `Disclosure`)
  become `pub(in crate::widgets::form)` once no surface needs them. Clippy
  bans the raw egui controls everywhere.
- **No pairing to get wrong.** `visit_mut` pairs each spec with its value
  in a macro whose visits destructure without `..`, so there is no call site
  where a spec meets the wrong value.
- **Services the widgets need** (catalog, icons, previews, pickers,
  recording targets) travel in one `FieldCx`, built once per form by the
  host. A widget that needs a service the host did not give shows the field
  read-only with a reason, and a test covers each host.
- **Settings and entity forms are values too.** The settings structs and the
  entity field structs get `field_list!` blocks (exported from domain).
  A Settings group is a struct (or a slice of one); its rows are its fields.
  The keywords and gates of `settings_section!` stay, keyed by field.

### Layout — I16

- **Forms.** Forms have no layout code; the walk's placement rules are the
  `section-layout.md` rules, tested once in `widgets/form.rs`.
- **Surfaces.** The shell, tree, lists, pickers, logs, previews and overlays
  are layout code themselves. Clippy bans raw layout outside `layout/`,
  `widgets/` and those surface modules' own layout files:
  `Ui::{horizontal, horizontal_wrapped, vertical, with_layout, allocate_ui,
  allocate_ui_with_layout, scope, group, set_width, set_min_width,
  add_space, separator, collapsing, heading}`, `egui::Frame::{new, group,
  none, canvas}`, `egui::Grid::new`, `egui::ScrollArea::*`,
  `egui::CollapsingHeader::new`. Each owning module carries one inner
  `#![expect(clippy::disallowed_methods, reason = …)]`.
- **Test.** The geometry audit's baseline may only shrink: a new finding
  already fails. Phase 7 empties it scene by scene, then adds two checks:
  every focusable control's accessible name is a spec label or a button
  label, and controls in one card row share a baseline.

## Steps

### Phase 0: behavior first

1. **Example Maps.** New `field-widgets.md`: the kind → widget table; one
   label per field; help and icon by key; hidden when ignored; group →
   card; Advanced last and never nested. `action-tree.md`: the edit tip is
   generated (cites the walk's tests). `settings-preferences.md`: rows are
   a group's fields. `data-editor-forms.md`: entity forms are generated.

### Phase 1: lint the remaining raw controls

2. Done (`841af1e2`): ban `egui::DragValue::new` and
   `egui::ComboBox::{from_id_salt, from_label, new}`.
3. Ban `egui::Slider::new`; the sound volume row becomes a `Bounded` field
   with a `%` unit (Question 1).

### Phase 2: the walk, on flat action types

4. `Place` in `FieldSpec` (all `None` / not advanced / editable except
   `root`, `subactions`, `elseactions`); `field-widgets.md` table test that
   every editable key has help and an icon.
5. `widgets::form` and `edit` over `FieldMut`, each kind wrapping today's
   helper; table test: every blank `ActionType` renders through the walk
   with each editable label once.
6. Move the action types whose editor is already a flat list of fields
   (Type, Loop, While, RunMacro, SaveVariable, ForEachRow, ForEachCell,
   LoopJump, Prompt message) to the walk; delete their arms in `edit.rs`.
   One commit per handful, each with a layout-audit run.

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
12. `Rows` widget recursing into conditions, assignments, prompt questions
   and list columns; delete `clauses_editor`, `assignments_editor`,
   `prompt_questions_editor`, `list_columns_editor`.
13. Delete `edit.rs`'s per-kind match and the helpers it was the last user
   of; leaf controls become `pub(in crate::widgets)`.

### Phase 4: Settings from specs

14. Export `field_list!`; `field_list!` blocks on the settings structs, with
   placement for Advanced rows.
15. `settings_section!` keys rows by field; each group paints with the
   walk; delete `SettingsRows`'s field helpers and the group painters
   (Question 4).

### Phase 5: entity forms (with plan 10 steps 6 and 16)

16. `field_list!` blocks on the entity field structs (`ProgramFields`,
   point, search area, mask, item, atlas, overlay button), with the
   `Mask`, `AreaImage` and atlas-member kinds (Question 6).
17. Drafts are typed (`Draft<EntityValue>`, plan 10 step 6); each tab's form
   is the walk over its draft. Delete `FormState`, `EntityForm`,
   `FormDrafts` and `data_editor/forms/*`.
18. Macro meta and the variable editor through the walk
   (`MACRO_FIELDS`, `VARIABLE_DECL_FIELDS`).

### Phase 6: lint raw layout

19. Add the layout bans with the inner `#![expect]` in `layout/`,
   `widgets/` and each surface's layout file; move any remaining call
   sites (one commit per module, the ban last).
20. `ui.label` → `text::*` (Question 2).

### Phase 7: audit and fitness

21. Empty `layout_baseline.txt` scene by scene (one commit per scene); add
   the accessible-name and row-baseline checks.
22. Fitness test (plan 09, `architecture.rs`): no module outside `widgets/`
   calls `edit` or a leaf control; every `Visit` type used as a form has
   help and icons for its editable keys.

## Questions

1. **Volume slider.** Banning `Slider` makes the sound volume the
   `Bounded` number entry with a `%` unit (the one widget for `Bounded`).
   Acceptable, or should percent be its own kind with a slider? Blocks
   step 3.
2. **Bare labels.** Ban `Ui::label` outside `layout/`, `widgets/` and
   `text/` in favor of the `text::*` helpers (101 sites), or leave static
   text unlinted? Blocks step 20.
3. **Surface layout files.** Which surface modules keep raw layout under
   the inner `#![expect]` (shell, tree, lists, pickers, logs, previews,
   overlays)? Blocks step 19.
4. **Settings labels.** A settings row's label is a sentence ("Highlight
   the currently executing action"). With one `FieldSpec.label`, validate
   messages would use the sentence too. Acceptable, or should specs carry a
   short name and a row label? Blocks step 14.
5. **Field order.** Editor order becomes wire order. Where today's editor
   or pill order differs, reorder the list (the file does not change) and
   give `Show` a pill rank where the pill needs another order? Blocks step 4.
6. **Data Editor tools as kinds.** The atlas member grid, mask shape and
   preview, and search-area capture become field kinds edited by the walk.
   Is that the intended scope, or do any of them stay as tools outside the
   form? Blocks step 16.

## Tests

- Walk tests in `widgets/form.rs`: grouping, Advanced last and not nested,
  ignored fields hidden, rows recursing (steps 5, 11, 12).
- Table test: every blank `ActionType`, settings group and entity kind
  renders through the walk with each editable label once (steps 5, 14, 16).
- Help and icon coverage for every editable key (step 4, fitness step 22).
- Kittest accessible-name walk per form (step 21).
- Geometry audit baseline empty (step 21).

## Risks

- **Visible changes.** A generated layout differs from some hand layouts
  (card grouping, order). Each move runs the layout audit and screenshots
  the scene; a change the map does not already allow gets its rule first.
- **Domain carries placement.** `Place` is a UI fact in `sqyre-domain`, like
  `Show`. It holds only group, advanced and editable, never sizes or icons.
- **Services.** Some widgets need app services (pickers, recording). One
  `FieldCx` per form keeps them in one place; hosts that lack a service get
  a read-only field, not a hidden one.
- **Churn.** Phases 2–5 replace most editor code. One action family, one
  settings section or one entity kind per commit keeps each reviewable.

## Done when

- Every form (action tip, Settings groups, Data Editor entity forms, macro
  meta, variable editor) is the walk over its value; each field kind has
  exactly one widget; nothing outside `widgets/` edits a value (I15).
- Raw egui layout is used only in `layout/`, `widgets/` and the surface
  layout files; the geometry audit baseline is empty (I16).
- `edit.rs`'s per-kind match, `FormState`, `EntityForm`, `FormDrafts`,
  `SettingsRows`'s field helpers and the ~25 field helpers are gone.
