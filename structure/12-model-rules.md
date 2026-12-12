# Plan 12: one rule per model fact

**End state** (I20–I23): every rule about a model value is stated once,
on the type that holds the value, and the codec, validate, the executor,
pills and the editor all read it there. No consumer re-derives a rule from
the value's fields.

- **One default per field (I20).** A field's `Default`, its serde default
  and its skip predicate are one constant from `wire_default!`; the
  predicate is equality with that constant and nothing else. A field is
  left out of the file only when it holds its default, so every value
  round-trips: an emptied output variable is written as `''`, reloads
  empty and still writes nothing at run time. `ActionKind::blank` stays the
  separate seed for new actions. For every `Fields` type a test checks that
  `T::default()` writes only its required keys (the derive generates it
  from plan 11.1 on).
- **One relevance rule (I21).** `ignores(key)` on the type that holds the
  field is the only answer to "does this value's mode use this field".
  `field_list!` (then the derive) ORs each flattened member's rule into its
  parent's, and `action_fields!` generates `ActionKind::ignores` from a rule
  per variant, so every consumer sees the same set. An ignored field is not
  read by the executor, not checked, hidden by the editor and kept as it
  is; `needed` applies only while a field is not ignored. The rules:
  Wait's mode, Focus Window's previous, Move's smooth, a unary clause's
  right side (today); a detection's timing for Once and its max iterations
  unless it repeats; Image Search's sort-then for Manual and its tag
  priority unless Tags; a mask's unused geometry (plan 07).
- **Closed sets are enums (I22).** A field holding one of a fixed list of
  words is a `string_enum!`: `HorizontalOrder` and `VerticalOrder` in
  `MatchOrder`, `HotkeyTrigger` (the macro's and the setting that seeds
  it), `HotkeyWhileRunning`, `CoordKind`, and `ActionCategory`, which
  replaces taxonomy's `color_category` and `color_key` strings. An unknown
  word is a decode error naming the allowed words, so its macro is a broken
  entry kept as written (plan 01); what a setting does with one waits on
  `settings-preferences.md`'s question. Editors offer `ALL` with
  `label` through `combo_enum` only; drafts hold the enum (mask shape, loop
  jump mode); `combo_str` and `pickers/options.rs` are gone.
- **Type facts from the field table (I23).** `ActionType::has_field`
  (`const`) gives `is_branch` (has `subactions`) and `has_else` (has
  `elseactions`); `children` and `else_actions` read the field visit;
  `ActionType::meta` is one exhaustive `const fn`, so the row table and its
  test go. Where an action may go is one rule on `ActionType`: a Navigate
  Key only directly under a Navigate Select, and nothing else there.
  `can_insert_at`, paste and validate read it; the executor's "only runs as
  a child" error goes.
- **One action type per behaviour.** Click and Key are one `Press { input:
  Key(Key) | Button(MouseButton), state: PressState }`, and Navigate
  Select's select is a `Press` too: `NavSelectAction`, `NavPressMode` (whose
  Hold ran exactly like Down) and `NavSelectDevice` go, and so does the
  select's unused-field rule. Scroll is its own `Scroll { direction: Up |
  Down }` instead of a Click button that read its press state as a
  direction, so `ClickButton` goes. Loop absorbs While: `Loop { name,
  count, condition, subactions }` runs up to `count` passes (empty: no count
  limit, the run's budget still caps it; 0: none), checking `condition`
  before each pass when it has clauses; the run budget setting becomes the
  loop budget. A delay class is the value's (`ActionKind::delay_class`: a
  button press, scroll or move is mouse, a key press or typed text is
  keyboard), not a taxonomy column. The detection payloads keep their own
  fields, with `search_area` moved into `DetectionBranch` beside the rest of
  what all three share; `name` is each action's own optional field, never
  inside a shared block (`ConditionBlock` loses it). The executor has one
  loop shell (stop check, pass log, Break and Continue) that every loop,
  repeat and navigation uses. The old wire forms (`click`, `key`, `while`
  and Navigate Select's `select*` keys) are not rewritten: a macro holding
  one is a broken entry (plan 01), repaired in the YAML editor.
- **No empty-string states.** `EntryValidation`'s two strings become
  `EntryCheck { Ok, Warn(String), Error(ValidateError) }`. Macro delays are
  `Bounded` like every ranged action field.

## Steps

1. `wire_default!`; `Default` impls read its constants; predicates are
   exact. Tests: the omitted-defaults test per type, and a round-trip
   property over every action type with text fields drawn from empty, a
   name and the default.
2. `ignores` composes through flattened structs and covers the new rules.
   Table test in validate.
3. The editor hides by `ignores`, deleting its own mode checks; the
   detection wait's fields are hidden instead of disabled. Table test: every
   blank action, in every mode, shows a field exactly when it is not
   ignored.
4. Fewer action types, one commit each, each re-pointing its map examples
   and the golden fixtures: the executor's one loop shell (no behaviour
   change); `Press` for Click, Key and Navigate Select's select, with
   `Scroll` and the delay class from the value; Loop absorbing While;
   `search_area` into `DetectionBranch` and names as optional own fields.
5. One commit per enum, each deleting its string compares and option list;
   then `combo_str`.
6. `has_field` and the branch facts; `ActionCategory` and `meta`; the
   placement rule with tree and validate tests.
7. `EntryCheck`; macro delays bounded.

Maps: `action-tree.md` (unused fields, saved values, where actions go,
action types), linked from `search-detection.md` and `waiting-actions.md`;
`playback-input.md` (presses, scroll, delays).
