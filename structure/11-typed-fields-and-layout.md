# Plan 11: typed fields and enforced layout

Status: planned (written 2026-12-10). Findings: S31, S32, S33. Invariants:
I15, I16. Scope: `sqyre-domain` (`action/fields.rs`), `sqyre-persist`
(settings and entity field structs), `sqyre-ui` (`widgets/`, `layout/`,
`action_tooltip/`, `data_editor/`, `settings/`, `macro_page/meta.rs`,
`variables_panel.rs`), `clippy.toml`, `sqyre-app/tests/` (layout audit,
architecture fitness). Behavior maps:
[`section-layout.md`](../docs/examples/ui/section-layout.md),
[`spacing-roles.md`](../docs/examples/ui/spacing-roles.md),
[`settings-preferences.md`](../docs/examples/ui/settings-preferences.md),
[`data-editor-forms.md`](../docs/examples/ui/data-editor-forms.md), and a new
`field-widgets.md`.

Builds on [`one-field-table.md`](../docs/plans/one-field-table.md) (the
`FieldSpec` table and `visit_mut`) and keeps its decision that editors keep
hand-written layout. Phase 4 lands with plan 10's `Drafts` (step 6) and its
Data Editor step (16).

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
`clippy.toml` bans raw egui `Button` / `TextEdit` / `Checkbox`, but not
`DragValue`, `Slider` or `ComboBox` (`settings/sound.rs` uses a raw `Slider`).

### S32: layout rules are conventions, not checks

`section-layout.md` and `spacing-roles.md` state the rules (two header
levels, one card, separators from the layout, egui spacing). Nothing stops a
call site from building its own: outside `layout/` and `widgets/` there are
65 `ui.horizontal` (34 files), 10 `allocate_ui*`, 8 `egui::Frame::*`, 9
`set_width`, and 101 bare `ui.label`. The geometry audit
(`sqyre-app/tests/common/layout_audit.rs`) catches overlap and clipping at
ten window sizes, but its baseline holds 128 accepted findings (113
`clipped_h`, 11 `overlap`, 3 `word_split`, 1 `clipped_screen_v`).

### S33: each Data Editor tab has its own form lifecycle

Nine `FormState` impls and seven `EntityForm` impls each write `load`,
`is_dirty`, `is_valid`, `to_value` and `reset`, over a `FormDrafts` bag of
`String`s (`drafts.rect.top`, `drafts.rows`) that `to_value` parses at Save.

## Design

Each rule is enforced in three layers: **lint** (clippy bans the raw egui
call), **type** (visibility and signatures make the wrong call impossible
to write), **test** (a headless walk checks what types cannot).

### Fields: one widget per field kind (I15)

- **The value's spec picks the widget.** `widgets::fields::edit(ui, spec,
  value)` takes a `&'static FieldSpec` and a value implementing domain's
  `FieldValue` (the trait `field_list!` already uses to build `FieldMut`).
  It matches on `(spec.kind, FieldMut)` once. The match is exhaustive, so a
  new `FieldKind` without a widget does not compile. `Text`, `Ref`, `Output`
  and `Coord` are all `String`-like, but their specs differ, so each gets
  its own widget without domain newtypes.
- **Only `widgets::fields` can build a control.** The leaf controls
  (`widgets::TextEdit`, `Checkbox`, `num_entry`, combos, pickers) become
  `pub(in crate::widgets)`. Clippy bans the raw egui ones everywhere else.
  Outside `widgets/`, `edit` is the only way to make an editable control.
- **Labels and help come from the spec.** The label is `spec.label`; help is
  looked up by the spec's key (one-field-table keeps help in `sqyre-ui`).
  The icon moves into the spec's UI lookup the same way.
- **What stays a test.** Pairing a spec with the wrong struct field at a
  hand-written call site (`field_spec!(Type, "text")` with `delay_ms`) is
  caught when the kinds disagree, by a table test that renders every field
  of every blank `ActionType` through `edit`. Pairing two fields of the same
  kind is caught by the accessible-name walk (each label appears once, on
  the control for its own value). Making it a compile error would need one
  generated type per field (Step 22: decide after Phase 3).
- **Composite values are kinds too.** Condition clauses, prompt questions,
  assignments, list columns and key chords are `Rows` / `Keys` / `Key`
  kinds whose widgets compose `edit` for their parts. No `#[expect]`
  exceptions: the YAML text, search box and tag chips get their own kinds if
  they edit a spec'd value, and stay `widgets/`-internal if they do not.
- **Settings and entity forms use the same specs.** The settings structs
  and entity field structs get `field_list!` blocks (the macro is exported
  from domain), so a settings row and an entity field are edited by the same
  `edit` as an action field. A `SettingRow` names its spec and an accessor
  (`fn(&mut UserSettings) -> &mut T`). A group whose rows are all plain
  fields paints itself; a composite row is a row kind with its own painter.
  One walk paints every group, so a declared row is always painted.

### Layout: one way to nest content (I16)

- **Lint.** Clippy bans raw layout outside `layout/` and `widgets/`:
  `Ui::{horizontal, horizontal_wrapped, vertical, with_layout, allocate_ui,
  allocate_ui_with_layout, scope, group, set_width, set_min_width,
  add_space, separator, collapsing, heading}`, `egui::Frame::{new, group,
  none, canvas}`, `egui::Grid::new`, `egui::ScrollArea::*`,
  `egui::CollapsingHeader::new`. The owning modules carry one inner
  `#![expect(clippy::disallowed_methods, reason = …)]` each, because they
  are the wrapper.
- **Types for forms.** Form bodies are the action tip editor, Data Editor
  entity forms, Settings groups, macro meta, the variable editor and
  dialogs. They take container types, not `egui::Ui`:

  ```rust
  // sqyre-ui/src/layout/form.rs
  pub(crate) struct FormUi<'u>    { ui: &'u mut egui::Ui }   // a form body
  pub(crate) struct SectionUi<'u> { ui: &'u mut egui::Ui }
  pub(crate) struct CardUi<'u>    { ui: &'u mut egui::Ui }   // card / wrapped_card
  pub(crate) struct AdvancedUi<'u>{ ui: &'u mut egui::Ui }   // collapsed, no nesting

  impl FormUi<'_>    { fn section(&mut self, s: Section, f: impl FnOnce(&mut SectionUi)); }
  impl SectionUi<'_> { fn card(..); fn wrapped_card(..); fn sub(..); fn advanced(.., f: impl FnOnce(&mut AdvancedUi)); }
  impl AdvancedUi<'_>{ fn card(..); fn wrapped_card(..); }        // no `advanced`: never nested
  impl CardUi<'_>    { fn edit<V: FieldValue>(&mut self, spec, v: &mut V) -> Response;
                       fn text(&mut self, t: Text); fn action(&mut self, b: Button) -> Response;
                       fn canvas(&mut self, size: Vec2) -> Canvas; }  // previews paint here
  ```

  None of them derefs to `egui::Ui`, and their constructors are private to
  `layout/`. So a field can only sit in a card, a card only in a section,
  and Advanced never inside Advanced. The `section-layout.md` rules become
  signatures. Mode-dependent layout (Wait's modes, Move's smooth block) is
  an ordinary `if` around `card` calls. Spacing stays egui's
  (`spacing-roles.md`): the types decide nesting, not pixels.
- **Surfaces keep `egui::Ui`.** The shell, tree, lists, pickers, logs,
  previews and overlays are layout code themselves: they follow the lint
  layer and the audit, not the form types. Splitting "form" from "surface"
  is a real difference (a form edits spec'd values; a surface arranges
  other things), not a per-call exception.
- **Test.** The geometry audit's baseline may only shrink: a new finding
  already fails, and Phase 7 empties it scene by scene, then adds two
  checks: every focusable control's accessible name is a spec label or a
  button label, and controls in one card row share a baseline.

## Steps

### Phase 0: behavior first

1. **Example Maps.** New `field-widgets.md`: the field kind → widget table,
   one label per field, help by key. `section-layout.md`: form nesting (field
   in card, card in section, Advanced not nested) as rules, each citing the
   test of the step that makes it true. `settings-preferences.md`: rows
   paint from their spec.

### Phase 1: lint the remaining raw controls

2. Ban `egui::DragValue::new` and `egui::ComboBox::{from_id_salt,
   from_label, new}` outside `widgets/`. The layout tests that measure with
   a raw `DragValue` / `ComboBox` use `widgets::num_entry` / `combo_str`.
3. Ban `egui::Slider::new`. The sound volume row moves to the bounded-number
   widget (Question 1).

### Phase 2: one field widget

4. `widgets::fields::edit` over `FieldMut`, with each kind wrapping today's
   helper. Table test: every field of every blank `ActionType` renders
   through `edit` with its spec's label.
5–11. Move the action editor one kind family per commit, deleting each
   helper with its last caller: `Bool`; `Bounded` / `Number`; `NumberExpr` /
   `Value`; `Text` / `Output`; `Enum`; `Ref` / `Coord` / `Refs`; `Key` /
   `Keys` / `Rows`.
12. Leaf controls become `pub(in crate::widgets)`. Anything that still
   calls them does not compile.

### Phase 3: Settings from specs

13. Export `field_list!`; `field_list!` blocks on the settings structs.
14. `SettingRow` gets spec and accessor; plain groups paint themselves;
   delete `SettingsRows::{checkbox, check, num, num_reset, labeled_num,
   labeled, num_row}` and the group painters that only called them.

### Phase 4: entity forms (with plan 10 steps 6 and 16)

15. `field_list!` blocks on the entity field structs (`ProgramFields`,
   point, search area, mask, item, atlas, overlay button).
16. Drafts are typed (`Draft<EntityValue>`, plan 10 step 6). `load` is a
   clone, `is_dirty` is `!=`, `is_valid` is `sqyre-validate`, `reset` drops
   the draft. Delete `FormState`, `EntityForm` and `FormDrafts`.

### Phase 5: lint raw layout

17. Add the layout bans with the inner `#![expect]` in `layout/` and
   `widgets/`, then move call sites module by module (one commit per module,
   the ban last): `ui.horizontal` → `wrapped_row` / `pair_*`, `allocate_ui`
   / `set_width` → `layout` helpers, `Frame` → `card_frame`.
18. `ui.label` → `text::*` (Question 2).

### Phase 6: form container types

19. `layout/form.rs` with `FormUi`, `SectionUi`, `CardUi`, `AdvancedUi`;
   `section.rs` tests move onto them.
20. Move form bodies one surface per commit: Settings groups, macro meta,
   variable editor, action tip (one commit per kind family), Data Editor
   forms, dialogs. Each commit changes the body's signature from
   `&mut egui::Ui` to the container type.

### Phase 7: audit and fitness

21. Empty `layout_baseline.txt` scene by scene (one commit per scene); add
   the accessible-name and row-baseline checks.
22. Fitness test (plan 09, `architecture.rs`): no form module names
   `egui::Ui` in a signature; `edit` is the only caller of the leaf
   controls. Decide whether per-field generated types (spec ↔ value at
   compile time) are worth it, given what the table test and walk still
   catch.

## Questions

1. **Volume slider.** Banning `Slider` moves the sound volume to the
   bounded-number entry with a `%` suffix (the one widget for `Bounded`).
   Is that acceptable, or should "percent" be its own kind with a slider?
   Blocks step 3.
2. **Bare labels.** Ban `Ui::label` outside `layout/`, `widgets/` and
   `text/` in favor of the `text::*` helpers (101 sites), or leave static
   text unlinted? Blocks step 18.
3. **Form scope.** Is the form/surface split above right: container types
   for the tip editor, Data Editor forms, Settings, macro meta, variables and
   dialogs only? Blocks step 19.
4. **Settings labels.** A settings row's label is a sentence ("Highlight
   the currently executing action"). With one `FieldSpec.label`, validate
   messages would use the sentence too. Is that acceptable, or should specs
   carry a short name and a row label? Blocks step 13.

## Tests

- Table test of `edit` over every field of every `ActionType`, and later of
  every settings and entity field (steps 4, 13, 15).
- Kittest accessible-name walk per form: every label once, every control
  named (step 21).
- `section-layout.md` examples rewritten against the container types
  (step 19).
- Geometry audit baseline empty (step 21).

## Risks

- **Borrowing.** A `CardUi` borrows the `Ui`; editors that hold `&mut` to
  several fields of a destructured `ActionKind` already work that way. The
  type change is to the `Ui`, not the values.
- **Churn.** Phases 5 and 6 touch most form modules. One module per commit,
  with moves separate from behavior changes, keeps each one reviewable.
- **Audit sizes.** Emptying the baseline can force layout changes on the
  412-wide phone size. Each is a behavior change with its map rule.

## Done when

- Outside `widgets/`, the only way to edit a value is `edit(spec, value)`,
  and each field kind has exactly one widget (I15).
- Form bodies cannot name `egui::Ui`; raw egui layout is banned outside
  `layout/` and `widgets/`; the geometry audit baseline is empty (I16).
- `FormState`, `EntityForm`, `FormDrafts` and the ~25 field helpers are gone.
