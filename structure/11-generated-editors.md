# Plan 11: editors generated from the field spec

Status: in progress. Step 2 is done (2026-12-10, `841af1e2`). Findings: S31, S32,
S33, S35, S38. Invariants: I15, I16, I19. Scope: new `sqyre-fields-derive`, `sqyre-domain` (`action/fields.rs`, `action/model.rs`),
`sqyre-persist` (settings and entity field structs), `sqyre-ui` (`widgets/`, `layout/list*`, `layout/search_list.rs`, `macro_page/prompt_builder.rs`, `macro_page/yaml_builder/`,
`layout/`, `theme/`, `text/`, `icons/`, `action_tooltip/`, `data_editor/`, `settings/`,
`macro_page/meta.rs`, `variables_panel.rs`), `clippy.toml`, `sqyre-app/tests/`
(layout audit). Behavior maps:
[`section-layout.md`](../docs/examples/ui/section-layout.md),
[`spacing-roles.md`](../docs/examples/ui/spacing-roles.md),
[`surface-sizing.md`](../docs/examples/ui/surface-sizing.md),
[`action-tree.md`](../docs/examples/ui/action-tree.md),
[`settings-preferences.md`](../docs/examples/ui/settings-preferences.md),
[`data-editor-forms.md`](../docs/examples/ui/data-editor-forms.md), and a new
`field-widgets.md`.

Builds on [`one-field-table.md`](../docs/plans/one-field-table.md) steps
7–11 (done: the `FieldSpec` table, `visit_mut`, `ActionKind::ignores`),
**reverses its decision that the editor keeps hand-written layout** (owner,
2026-12-10), and supersedes its step 12.

## Order with the other plans

- **Starts now.** Phases 1–3 need only one-field-table steps 7–11. The
  derive (steps 3a–3g) lands before Phase 2, so the walk is built on the
  final form of the spec. It also lands before plan 03 step 5a
  (`EntityName<K>`, `VarName`), plan 07 step 3 and plan 10 step 3, which
  use it, so Phase 1D runs right after plan 01.
- **Phase 5D after Phase 5C.** The palette, strokes, radii, text roles and
  drawn widgets take `Points`, so they follow the scales. Plan 13 then
  takes egui out of the screens, which turns this phase's clippy bans
  into compile errors.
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
- **Services from plan 05.** `FieldCx` is built from `Services` (plan 05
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
   by types first, then clippy on raw egui calls until plan 13 removes
   egui from the screens, after which those calls do not compile there.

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

## Design

Each rule is enforced in three layers: **lint** (clippy bans the raw egui
call), **type** (visibility makes the wrong call impossible to write), and
**test** (a headless walk checks what types cannot).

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
pub(crate) fn form(ui: &mut egui::Ui, value: &mut dyn Visit, cx: &mut FieldCx<'_>) -> FormResponse;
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
  recording targets, `Jobs`) travel in one `FieldCx`, built once per form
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
  its Add (plan 10's `create_button`). A list with one Add kind shows one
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
- **Lint until plan 13.** Clippy bans `Color32`'s constructors and
  constants, `Stroke::new`, `CornerRadius`'s constructors, the
  `RichText`, `FontId`, `TextStyle` and `LayoutJob` types, `Ui::painter`,
  `Ui::allocate_*`, `Ui::interact`, `Response::widget_info` and
  `Context::set_cursor_icon` outside `theme/`, `text/` and
  `widgets/drawn.rs`. Plan 13 turns each ban into a compile error in the
  screens.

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
   stroke, radius and text-role rules (plan 12 moves them to `theme.md`);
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

## Questions

None open. The six earlier questions were answered on 2026-12-10
(decisions 3–8). How the size check tells tuning from sizes was answered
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
  `FieldCx` per form keeps them in one place; hosts that lack a service get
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
- Every colour, stroke width and corner radius is a theme type that only
  the theme constructs, and the theme alone sets egui's visuals; every
  piece of text is drawn with a text role and a tint; every self-painted
  widget is `widgets::drawn` with an accessible role and name (I19).
