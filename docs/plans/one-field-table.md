# Plan: one field table per action, one edit session, fewer copies

Status: in progress. Phases 0 and 1 are done (2026-12-09); Phase 2 steps 7–11 are done (2026-12-10); step 12 is superseded by `structure/11-generated-editors.md`. Scope: `sqyre-domain`, `sqyre-validate`, `sqyre-serialize`
(the wire check), the action editor, tree pills, YAML Builder and recording
plumbing in `sqyre-ui`, and the shell routing in `sqyre-app`. Entity CRUD,
entity forms and list sorting are not in this plan; they are in
[`entity-crud.md`](entity-crud.md) and [`list-sort.md`](list-sort.md).

## Why

Copy-paste is rare: a scan for repeated 5-line windows across `sqyre-domain`,
`sqyre-ui` and `sqyre-app` finds four. The duplication is structural instead.
The same facts are written once per consumer, each with its own
`match ActionKind`.

**What an action's fields are** is known in six places, each a separate
per-kind match:

| Consumer | Where | What it knows per field |
|----------|-------|-------------------------|
| Wire schema | `sqyre-domain/src/action/wire_schema.rs` (707 lines) | key, type, required, nested rows |
| Serde | `#[serde(rename = …)]` on `ActionKind` | key |
| Variable bindings | `sqyre-domain/src/bindings.rs`: `variable_bindings` on `ActionKind`, `CoordinateOutputs`, `NavOutputs` | which fields are outputs, and their role |
| Reference walk | `sqyre-domain/src/entity_refs.rs` `Macro::apply_entity_change` (6 kind arms and a catch-all) | which fields are references, of what kind |
| Validate | `sqyre-validate/src/lib.rs` `validate_action_with` (≈56 arms) | ranges (`check_bounded` by hand), scalar expressions, required refs, labels as string literals |
| Pills and tip | `sqyre-ui/src/model/display.rs` `display_params` (≈260 lines) | label, formatting, tree vs tip only |
| Editor | `sqyre-ui/src/action_tooltip/edit.rs` + `edit/*.rs` | label (literals), range (`clamp_*` calls), ref kind |

A new field has to be added in every row, and no test fails when one is
missed: the wire drift tests check enum strings, not field keys. Labels
differ between rows (`Bounded::name`, validate literals, editor `FieldLabel`
literals).

**Ranges** are written twice. `Bounded` owns the ranges validate reports,
while six `clamp_*` functions and their `MIN_*`/`MAX_*` constants
(`action/model.rs:205-242`) own the ranges the editor clamps to. Some action
ranges (`MAX_WHILE_MAX_ITERATIONS`) are not a `Bounded` at all.

**String enums** are written by hand where `string_enum!` already generates
the same code: `PressState` and `ConditionOperator` (≈130 lines of `as_str`,
`try_parse`, `Display`, `FromStr`, serde). `MatchMethod`, `PlaneFlip`,
`OcrMatchMode`, `WaitMode` and `PromptQuestionKind` each write their own
`ALL` and `ui_label`.

**The action edit session** is wrapped three times. `TooltipState` (the tree
tip and the record review tip) and `AddActionPicker` (Add Action defaults)
each forward `picker_open`, `paint_picker`, `apply_recorded_chord`,
`apply_recorded_color` and `note_recorded_color_error` to an inner
`ActionEditSession`, which forwards again to `record/target.rs`. The app
then calls each host in turn (`shell/frame_state.rs`, `shell/picker_panel.rs`).
This has already caused bugs:

- A sampled color is applied to the tree tip **and** the Add Action defaults
  draft at once (`frame_state.rs:41-42`, `:59-60`).
- The record review tip never receives a recorded chord or color, though it
  hosts the same editor.

**Pending confirms** are written three times: `settings::PendingConfirm`,
`data_editor::dialogs::PendingConfirm` and `MacroList::pending_delete`, each
with its own open, show and clear code around `confirm_prompt`.

What is *not* duplicated (checked, no change planned): per-type metadata is
one table (`taxonomy.rs`, `wire_keys.rs`); widgets go through the shared
`TextEdit`, combo, popup and floater helpers (one raw `egui::TextEdit` remains,
in the YAML Builder); the executor's per-kind match is behavior, not
description.

## Order

After Phase 1 of [`entity-crud.md`](entity-crud.md), which adds
`EntityKind::Macro` and `EntityKind::Variant` that `FieldKind::Ref` needs.
Phases 0–2 here then land before entity-crud Phase 2, which builds its
reference following on the field walk. Phases 3–5 here do not depend on
entity-crud and can land at any point after Phase 2.

## Decisions

- **One static field table per `ActionType`** in `sqyre-domain` is the only
  place that says what fields an action has: key, label, kind (with the range
  for bounded numbers, the entity kind for references, the role for outputs),
  required, nested rows, and where it shows (tree pill, tip only, never).
  Every row of the table above reads it.
- **One field list per kind** (amended 2026-12-09, see
  [`structural-duplication.md`](structural-duplication.md)). One
  `action_fields!` list per kind generates **both** the `FieldSpec` table
  (`ActionType::fields()`) and `ActionKind::visit` / `visit_mut`, which pair
  each spec with its value. The visits destructure each variant exhaustively
  (no `..`), so a field added to `ActionKind` but missing from its list is a
  compile error. Fields are then listed twice (the enum with its serde
  attributes, and the list), and the compiler keeps them in step. This is the last per-kind match over
  fields. Per-kind code stays only where the behavior really is per kind:
  `blank`, the editor's layout, the executor, and cross-field validate rules
  (an Image Search needs a target or an include tag).
- **Superseded (owner, 2026-12-10):** editors are generated from the spec;
  see [`structure/11-generated-editors.md`](../../structure/11-generated-editors.md).
  Until that plan's Phase 3 lands, the rule below still describes the code.
  **The editor keeps its hand-written layout.** Mode-dependent sections
  (Wait's Timed vs Continue Key) are real UI. Each field widget takes its
  `&FieldSpec` for its label and range instead of literals.
- **Labels live in the spec, help stays in `sqyre-ui`** (confirmed
  2026-12-09). Help text is UI copy and stays in `help`; the editor looks it
  up by the field's key.
- **`Bounded` is the only range, and a `const` struct** (amended
  2026-12-09). `Bounded { label, min, max }` values replace the enum, its
  `range()` match, the `MIN_*`/`MAX_*` action constants and the six `clamp_*`
  functions. Settings ranges use the same type (finding D of
  `structural-duplication.md`), so actions and settings share one range
  concept.
- **One active edit session.** The app asks one function for the open
  `ActionEditSession` and its host. A recording returns to the session that
  started it.
- **No behavior change** except the recording fix (step 15) and validate
  messages that now use the spec's label. Each is a rule in an Example Map,
  with its test, in the same commit.

## End state

```rust
// sqyre-domain
pub struct FieldSpec {
    pub key: &'static str,        // wire key; serde must agree (test)
    pub label: &'static str,      // one label for editor, pills, validate
    pub kind: FieldKind,
    pub required: bool,
    pub show: Show,               // Tree | Tip | Never
    pub nested: &'static [FieldSpec],
}
pub enum FieldKind {
    Text, Bool, Enum(&'static [&'static str]), Scalar,
    Number, Bounded(Bounded),
    Ref(EntityKind),              // coordinate, item target, macro name
    Output(BindingRole),
    Strings, Rows, Actions,
}
impl ActionType { pub fn fields(self) -> &'static [FieldSpec]; }

pub enum FieldRef<'a> { Text(&'a str), Bool(bool), Scalar(&'a ScalarValue), /* … */ }
pub enum FieldMut<'a> { Text(&'a mut String), Ref(&'a mut CoordinateRef), /* … */ }
impl ActionKind {
    pub fn visit(&self, f: impl FnMut(&'static FieldSpec, FieldRef<'_>));
    pub fn visit_mut(&mut self, f: impl FnMut(&'static FieldSpec, FieldMut<'_>));
}
pub struct Bounded { pub label: &'static str, pub min: f64, pub max: f64 }
pub const BLUR: Bounded = Bounded { label: "blur", min: 0.0, max: /* … */ };
impl Bounded { pub fn clamp<T: BoundedNum>(self, v: T) -> T; }

// sqyre-ui
pub(crate) struct ConfirmState<T> { /* pending subject */ }
// sqyre-app
fn active_action_session(app: &mut SqyreApp) -> Option<(EditHost, &mut ActionEditSession)>;
```

Built on these:

- `wire_schema` builds `ActionWireDesc` from `ActionType::fields()`; the
  YAML check and completions read it.
- `variable_bindings` and `known_vars` collect `Output` fields.
- The reference walk follows `Ref` fields.
- Validate checks every field by kind (range, expression, name, required
  ref); its per-kind arms keep only cross-field rules.
- Pills and the tip format each field by kind and `show`; per-kind code keeps
  only composite summaries (condition clauses, wait mode).

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behavior changes.
- An old API is deleted in the commit that removes its last caller. No shims.
- A behavior change follows a rule in an Example Map and adds the test it
  cites in the same commit.
- Each commit gets an explicit pass/issues review verdict.

## Phase 0 — Guards

Done 2026-12-09 (`05fe7c4f`, `c3f42cf4`). The display snapshot uses the wire
fixture `every_action.yaml` plus a blank of every type; the validate snapshot
covers blanks (run and save checks), every bounded field past its maximum, and
expression and variable-name checks.

1. Snapshot test: for every `ActionType`, a filled fixture's `display_params`,
   `display_params_for_tree` and `tree_summary_pills` (text, in order). Phase 2
   must not change it except where a step says so.
2. Snapshot test: `validate_action` messages for a fixture set covering every
   range, required ref and expression check. Step 11 updates it once,
   on purpose.

## Phase 1 — Domain tidy

Done 2026-12-09 (`23d828af`, `a7f8e19c`; step 5 had landed with finding D).
How it came out:

- The label is `label()` on every string enum (not `ui_label`), generated
  when each variant ends in `=> "Label"`. `OcrMatchMode`'s old wire-name
  `label` is `as_str`; `MatchMethod`'s OpenCV name is `opencv_name`.
- No `accepted()` or `FromStr` was needed: nothing outside serde parsed these
  enums, and the macro's serde error already lists the accepted values.
- New `Bounded` fields: Move smooth low/high, wait seconds, and max iterations
  (While and detection repeat). The While setting's maximum reads the
  action's. The rule is in `action-tree.md` (Number ranges).

3. `PressState` and `ConditionOperator` use `string_enum!`.
   `ConditionOperator::accepted_values` becomes a macro-generated
   `accepted()` that the serde error also uses. `FromStr` comes from the macro
   where callers need it.
4. `string_enum!` takes an optional per-variant label
   (`Timed = "timed" => "Timed"`) and generates `ui_label`. `WaitMode`,
   `PromptQuestionKind`, `OcrMatchMode` and `PlaneFlip` use it. `MatchMethod`
   keeps its hand-written `ui_hint` and `UI_ORDER`, and takes its `ALL` and
   wire strings from the macro.
5. Turn `Bounded` into a `const` struct with `Bounded::clamp`, then delete
   the six `clamp_*` functions and `Bounded::range`. Callers are
   `widgets/match_settings.rs`, `action_tooltip/edit/edit_detect.rs`,
   `edit.rs` and `edit_fields.rs`.
6. Every action number field with a range becomes a `Bounded` (While max
   iterations; check `ScalarValue` fields with literal limits too). The
   `MIN_*`/`MAX_*` action constants become private to `bounded.rs`, and
   `sqyre-executor/src/search/image.rs` reads `Bounded`.

## Phase 2 — One field table

Steps 7–11 done 2026-12-10 (`5f72f7a3`, `ac0445e4`, `fec0cbd9`, `50fc2dfa`,
`3e737904`). How they came out:

- `field_list! { impl Struct { … } }` generates `Fields` (the static list)
  and `Visit` for each struct; a flattened entry names its struct
  (`wait: [WaitTilFoundConfig]`), rows name the row struct's list. Values
  come out as `FieldRef` / `FieldMut` leaves; string enums are set through
  `WireEnum`. The drift test (`sqyre-serialize/tests/field_visit_drift.rs`)
  checks every written key against its visited value on the fixture.
- References split by what is stored: `Coord(ProgramEntityKind)` for a
  `CoordinateRef` (null when unset), `Ref(EntityKind)` for a plain name.
  `Scalar` split into `NumberExpr` (count, rows, time) and `Value` (clause
  sides, Set values). `FieldSpec` gained `needed` (validate reports it
  empty); `ActionKind::ignores` / `Visit::ignores` name fields a mode makes
  unused.
- The reference walk scopes a plain entity name by the action's `Program`
  field. Navigate Select's In atlas / In collection are variable names and
  are no longer rewritten (`ui/entities.md`).
- **Decided 2026-12-10 (validate):** an empty reference saves and only
  blocks running (Move point and Run Macro now save unset, like search
  areas); messages use labels as the UI shows them; a field its mode does
  not use is not checked. Rules in `ui/action-tree.md` (Field checks).

Steps 12–14 done 2026-12-10 (`95afadd9`, `3f18c204`, `e43e4697`,
`a05f78e2`):

- `field_spec!(Type, "key")` / `field_spec!(in Struct, "key")` look a spec up
  at compile time (an unknown key does not build); `field_spec!(bounded …)`
  also requires a range. Editor rows take the spec (`FieldLabel::of`,
  `bounded_field` clamps and ranges in one place). Clause operands read
  Left/Operator/Right and Match is an All clauses / Any clause choice.
- **Decided 2026-12-10 (pills):** the tip and pills use the table's labels
  and order, so step 13 changed the display snapshot instead of keeping it.
  Every action enum has a UI label (`WireEnum::label`), a true checkbox
  shows its label, numbers carry `FieldSpec::unit`, a needed empty field
  shows "Not set". Composite summaries left per kind: detection wait,
  condition clauses. A straight Mouse Move ignores its smooth curve.
  Rules in `ui/action-tree.md` (Pills and tip).
- Field rows label their icon only on hover, which accesskit does not
  export, so the every-type editor test checks that each type opens and
  that the pick buttons are named after their labels.

7. Add `FieldSpec`, `FieldKind` and one `action_fields!` list per kind that
   generates `ActionType::fields()`. `wire_schema`'s per-action constants are
   replaced by it (key, kind, required and nested are carried over unchanged;
   label and show are added). `ActionWireDesc` reads them. No behavior change.
8. The same `action_fields!` lists generate `visit` and `visit_mut`, with
   exhaustive destructuring (no `..`). Drift test: for every `ActionType`, the keys visited on a
   filled fixture equal the spec's keys and the keys serde writes. (The
   existing drift tests cover enum strings only; this one covers fields.)
9. `variable_bindings` (on `ActionKind`, `CoordinateOutputs` and
   `NavOutputs`) and `known_vars` collect `Output` fields. The per-struct
   functions go.
10. The reference walk in `entity_refs.rs` follows `Ref` fields; the per-kind
    arms and the catch-all go. A new reference field is followed without
    code. Entity-crud Phase 2 builds its `RefHolder::follow` on this walk.
11. Validate checks fields by kind: `Bounded` range, `Scalar` expression,
    `Output` name, required `Ref` (Complete mode only). Per-kind arms keep
    only cross-field rules. Messages read `"{action label}: {field label} …"`
    from the spec, and the step 2 snapshot is updated in this commit.
    Map rule: validate messages name the field as the editor labels it.
12. **Superseded (2026-12-10)** by
    [`structure/11-generated-editors.md`](../../structure/11-generated-editors.md)
    Phase 2: the editor is generated from the spec, so these call sites are
    deleted rather than reworked. Was: editor fields take `&FieldSpec`:
    `scalar_field`, `var_ref_field`, the bounded number entries and the
    coordinate pickers read label, range and ref kind from it. Literal labels
    and `clamp` calls in `edit*.rs` go. The layout match stays.
13. Pills and the tip: a generic formatter per `FieldKind` plus `show`.
    `display.rs` keeps overrides for composite summaries only. The step 1
    snapshot does not change.
14. The YAML Builder's completions read `FieldKind` instead of matching key
    strings. Entity-crud step 10's test covers every `Ref` field.

## Phase 3 — One action edit session

Steps 15–19 done 2026-12-10 (`4617b449`, `ecc07726`, `552324fb`,
`7b53b0fb`, and the AGENTS commit). How they came out:

- A session that opens the chord recorder or arms the dropper from its
  fields awaits the result, stamped with the pass; `shell/action_sessions`
  hands it to the latest starter. `active_action_session` returns the host
  (not the session) so the picker panel can borrow the catalog beside it.
  It also fixed the toolbar's macro hotkey record landing in an open Nav
  Key / Wait draft.
- `ConfirmState<T>` takes either one verb (✓/✕) or labeled choices.
- `widgets::TextEdit` gained `layouter`, `tab_indents` and `margin`.

15. `active_action_session` in the app returns the open session and its
    host (tree tip, record review tip, Add Action defaults). The chord and
    color recorders store the host that opened them and hand the result back
    to it. Delete the forwarders on `TooltipState`, `AddActionPicker` and
    `MacroRecordUi` (`picker_open`, `paint_picker`,
    `apply_recorded_chord`, `apply_recorded_color`,
    `note_recorded_color_error`). `picker_panel.rs` keeps one arm for every
    session host. Behavior: a sampled color reaches only the draft that asked
    for it, and the record review tip can record chords and colors. Rule and
    example in `docs/examples/ui/recording-input.md`.
16. `frame_state.rs`: the Linux and non-Linux branches that spawn the pixel
    sample become one function. No behavior change.

## Phase 4 — Shared UI state

17. `ConfirmState<T>` in `layout/dialogs.rs`: open with a subject, `show`
    returns the subject and the `ConfirmChoice`. Settings, the Data Editor and
    the macro list use it; their own pending fields go. Entity-crud step 18
    then renders its preview inside the same state.
18. The YAML Builder's raw `egui::TextEdit::multiline` uses
    `widgets::TextEdit`. If it can't take the code layouter, `TextEdit` gains
    a `layouter` option.

## Phase 5 — Lock down

19. Add to `crates/AGENTS.md`: an action field is added to its kind's
    `action_fields!` list and spec table. Code outside `sqyre-domain` does
    not match on `ActionKind` to find fields; it visits. Point to it from the
    `crate-boundaries` skill.

## Risks

- `visit_mut` hands out `&mut` to fields inside boxed data and nested rows.
  Keep `FieldMut` variants to leaf types so the borrow checker allows one walk.
- Generic pills could reorder or reformat a pill. Step 1's snapshot catches
  it; overrides stay per kind where the snapshot needs them.
- Validate messages change text in step 11. Check tests and maps that quote
  messages (`rg -F` the old strings) in the same commit.
- Hot path: the executor does not use the walk. Validate runs on edit Save and
  load, not per frame, so it needs no bench. Run the
  `search-timing-consistency` bench only if step 6 touches
  `search/image.rs` logic beyond the constant.

## Rough size

These are estimates from file sizes, not measured: about 1,000–1,300 lines
removed. The wire schema shrinks by about 400 lines, validate's per-kind
arms by 200, bindings and known vars by 150, display by 150, enum
boilerplate by 150, the session forwarders by 120, and the confirm states
by 80.

## Done when

- Every step is committed, each with a pass/issues review verdict, and tests
  and Example Map citations pass at every commit.
- The drift test in step 8 covers every `ActionType`.
- No `variable_bindings`, `clamp_*`, or per-kind arm in the reference walk
  remains. Validate's `match &action.kind` holds only cross-field rules.
- `rg 'apply_recorded_(chord|color)'` finds only `record/target.rs` and the
  app's single dispatch.
