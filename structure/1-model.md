# Plan 1: the model states its own rules

**End state** (I2, I6, I11, I20–I23): every rule about a model value is
stated once, on the type that holds the value, and the codec, validate, the
executor, pills and the editor all read it there. No consumer re-derives a
rule from the value's fields. Each field is declared once, on its type, and
its spec (key, default, kind, label, help, group) is derived from it.

## Fixes

- **S4** (High) Macro names are unique exactly but looked up case-insensitively in some places.
- **S16** (Med) Program entities are hand-parsed YAML with no schema check.
- **S34** (Med) Variables, programs and entities each compare names differently.
- **S41** (Med) An emptied output variable reloads as its default name and starts writing it.
- **S42** (Low) `Default` disagrees with the wire default (Image Search blur, coordinate outputs).
- **S43** (Med) "Unused in this mode" is decided in three places; detection timing, sorting and Navigate Select's device only in the editor; a keyboard select without a key fails only at run time.
- **S44** (Med) Closed sets stored as strings (match order, hotkey trigger); unknown words act as the default; option lists repeated in the UI.
- **S45** (Low) Branch, else folder, children and type metadata are hand matches with wildcard arms and a row table.
- **S46** (Low) A Navigate Key can be placed anywhere and fails only at run time.
- **S47** (Med) Monitor slots and grid sizes kept valid by about 40 `.max(1)` calls; item grid checked as strings.
- **S48** (Low) Atlas `disabled` must be a subset of `members`; resolution buckets are three maps sharing one key set.
- **S49** (Low) Coordinate refs are reparsed strings whose kind is an attribute, not a type.
- **S50** (Low) Empty strings stand for "none" in validation outcomes; macro delays have no range.
- **S51** (Med) A press is written three times (Click, Key, Navigate Select's select) with two state enums; Navigate Select's Hold runs exactly like Down; Scroll is a Click button that reads its press state as a direction.
- **S52** (Low) Loop and While differ only in their stop test, and a count of 0 means "none" for one and "the settings budget" for the other.
- **S54** (Low) Only Loop and Image Search require a name.

## 1. One rule per model fact

- **One default per field (I20).** A field's `Default`, its serde default
  and its skip predicate are one constant from `wire_default!`; the
  predicate is equality with that constant and nothing else. A field is
  left out of the file only when it holds its default, so every value
  round-trips: an emptied output variable is written as `''`, reloads
  empty and still writes nothing at run time. `ActionKind::blank` stays the
  separate seed for new actions. For every `Fields` type a test checks that
  `T::default()` writes only its required keys (the derive generates it
  from step 5 on).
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
  priority unless Tags; a mask's unused geometry (section 5).
- **Closed sets are enums (I22).** A field holding one of a fixed list of
  words is a `string_enum!`: `HorizontalOrder` and `VerticalOrder` in
  `MatchOrder`, `HotkeyTrigger` (the macro's and the setting that seeds
  it), `HotkeyWhileRunning`, `CoordKind`, and `ActionCategory`, which
  replaces taxonomy's `color_category` and `color_key` strings. An unknown
  word is a decode error naming the allowed words, so its macro is a broken
  entry kept as written (plan 2); what a setting does with one waits on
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
- **No empty-string states.** `EntryValidation`'s two strings become
  `EntryCheck { Ok, Warn(String), Error(ValidateError) }`. Macro delays are
  `Bounded` like every ranged action field.

## 2. One action type per behaviour

Click and Key are one `Press { input: Key(Key) | Button(MouseButton),
state: PressState }`, and Navigate Select's select is a `Press` too:
`NavSelectAction`, `NavPressMode` (whose Hold ran exactly like Down) and
`NavSelectDevice` go, and so does the select's unused-field rule. Scroll is
its own `Scroll { direction: Up | Down }` instead of a Click button that
read its press state as a direction, so `ClickButton` goes. Loop absorbs
While: `Loop { name, count: Option<NonZeroU32>, condition, subactions }`
runs up to `count` passes (`None`: no count limit, the run's budget still
caps it; a zero count is a wire-check error, so a loop that should not run
is disabled or deleted), checking `condition` before each pass when it has
clauses; the run budget
setting becomes the loop budget. Every loop runs in the executor's one loop
shell (plan 3). A delay class is the value's (`ActionKind::delay_class`: a
button press, scroll or move is mouse, a key press or typed text is
keyboard), not a taxonomy column. The detection payloads keep their own
fields, with `search_area` moved into `DetectionBranch` beside the rest of
what all three share; `name` is each action's own optional field, never
inside a shared block (`ConditionBlock` loses it). The old wire forms
(`click`, `key`, `while` and Navigate Select's `select*` keys) are not
rewritten: a macro holding one is a broken entry (plan 2), repaired in the
YAML editor.

## 3. The spec is the type

`#[derive(Fields)]` (new proc-macro crate `sqyre-fields-derive`; `syn`,
`quote`, `proc-macro2`) replaces `field_list!`, `action_fields!` and the
`f(...)` rows. It generates `FIELDS`, `Visit` (destructuring without `..`,
so every field is accounted for) and `ignores` (section 1's rule per type
stays an impl; the derive ORs in each flattened member's), as the macros
do today. Everything else is read from the type:

| Spec fact | From |
|-----------|------|
| Wire key | serde (`rename`, `rename_all`, `skip`, `flatten`); unsupported serde attributes are derive errors; a drift test against serde stays permanently |
| Default | serde `default`, which `wire_default!` makes equal to `Default`; the derive generates the test that `T::default()` writes only required keys |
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
field), `label = ".."` to override, `advanced` on a group, `summary` (the
fields a row, tip and pill show), `skip`, and `place` on the root's fields
(plan 5). A special case becomes a new type mapped onto an existing widget,
never a new attribute. `String`s whose kind matters become
`#[serde(transparent)]` newtypes: `EntityName<K>`; `VarName`, for every
variable a field names (Save Variable's variable and Navigate Select's
inputs included); `CoordRef<K>` (`Point`, `Area`, `Cells`: program, name
and cells parsed once); and `Rgb`, with `ColorSource` where a variable may
stand in for the colour.

## 4. Names

`sqyre_domain::NameKey::of(&str)` (the `caseless` crate's canonical
caseless match: NFD, full case folding, NFD, trimmed; no locale) is the
only comparison for macros, variables, programs and every entity kind.
Scopes are unchanged. Each `Library` collection indexes by key; every
lookup (run by name, cycle check, capture walk, overlay, hotkeys,
variables, references, entity file paths, selection) takes `&NameKey`.
Names are private: `Macro::name()` / `key()`, `EntityName<K>` and
`VarName`. A create or rename onto a taken key is refused with the holder
named. On load, a duplicate key makes its smallest keepable unit (the
macro, or the program) a broken entry. Entity file paths come from the one
stored name, so two names with one key never reach the file system. Full
folding also merges `ß`/`ss` and ligatures; `entities.md` says so. Keys are
built once and cached, never per frame.

## 5. Program entities on the wire

Every program entity kind (program, item, point, search area, mask, atlas)
is a domain type with typed serde and `#[derive(Fields)]`, so `wire_check`
covers it, reporting at `/programs/<name>/items/<item>/…`, and plan 5's
walk edits it. Persist keeps `ProgramCatalog` (indexing and file layout)
over those types and has no hand-written YAML walk and no merge with
previous YAML. An unknown key is a wire-check error at load and makes the
entry broken (plan 2), with the key named. The YAML Builder checks
programs like macros.

Counts and sets are types, so no reader clamps or filters:

- `MonitorSlot` (1-based, `NonZeroU32`) on points and search areas;
  `GridSize` (rows and cols, `NonZeroU32`) on search areas and items;
  `stack_max: u32`. A zero is a wire-check error that makes the entry
  broken, like an unknown key.
- An atlas is one member list, each member with its `enabled` flag (the
  shape the Data Editor already edits).
- A program's coordinates are one map `Resolution → { scale, points,
  search_areas }`; `Resolution` is a width and height, not a `"WxH"`
  string.
- A mask's shape decides its unused geometry through `ignores`: radius for
  a rectangle, base and height for a circle.

## Steps

### Rules on types (before the derive, so it carries one rule of each over and is never written for a type about to go)

1. `wire_default!`; `Default` impls read its constants; predicates are
   exact. Tests: the omitted-defaults test per type, and a round-trip
   property over every action type with text fields drawn from empty, a
   name and the default.
2. `ignores` composes through flattened structs and covers the new rules.
   Table test in validate.
3. The editor hides by `ignores`, deleting its own mode checks; the
   detection wait's fields are hidden instead of disabled. Table test:
   every blank action, in every mode, shows a field exactly when it is not
   ignored (plan 5's walk keeps this test).
4. Fewer action types (after plan 3 step 1, the loop shell), one commit
   each, each re-pointing its map examples and the golden fixtures: `Press`
   for Click, Key and Navigate Select's select, with `Scroll` and the delay
   class from the value; Loop absorbing While; `search_area` into
   `DetectionBranch` and names as optional own fields.

### The derive (right after plan 2's one door, steps 1–5)

5. `sqyre-fields-derive` with `FieldType`, kind inference and `fits`, and
   key, label, help, order and groups from the type; `trybuild` cases for
   each derive error, asserting our messages, not rustc's.
6. `EntityName<K>`, `VarName`, `CoordRef<K>` and `Rgb` (golden round-trip
   unchanged).
7. Row and nested structs, then `ActionKind`; delete `field_list!`,
   `action_fields!` and the `f(...)` rows. Golden YAML re-blessed once for
   declaration order.

### Names

8. `NameKey` on `caseless` (cases: ASCII, `ß`/`ss`, composed vs decomposed
   `é`, Turkish `İ`, whitespace).
9. Uniqueness by key in `commit` (after plan 2 step 3) and at load (broken
   entries for duplicates); rule in `entities.md`.
10. Every lookup by key, with private names and `EntityName<K>` /
    `VarName`. One commit per family: macros (with selection), then
    variables, then programs and entities. Test: one table over every
    lookup with `Foo` / `foo` agrees; creating `sword` beside `Sword` is
    refused.

### Closed sets and type facts (any time)

11. One commit per enum, each deleting its string compares and option list;
    then `combo_str`.
12. `has_field` and the branch facts; `ActionCategory` and `meta`; the
    placement rule with tree and validate tests.
13. `EntryCheck`; macro delays bounded.

### Program entities (after plan 4)

14. Golden `db.yaml` fixtures (every entity kind) with a byte-stable
    load → save test; a deliberate output change updates the fixture in
    its commit.
15. Domain types with `#[derive(Fields)]`, `ignores` where a field depends
    on another, and wire-check coverage; `seed_general` and `monitor_seed`
    build them, with the counts, atlas members and resolution buckets
    above. The UI's `.max(1)` clamps, `saved_point`, `saved_search_area`
    and `validate_item_grid_fields` are deleted.
16. Persist decodes and encodes with serde; delete `parse.rs`'s walks and
    `encode.rs`'s merge.
17. The YAML Builder and import use the same check for programs.

Maps: `action-tree.md` (unused fields, saved values, where actions go,
action types), linked from `search-detection.md` and `waiting-actions.md`;
`playback-input.md` (presses, scroll, delays); `entities.md` (names).

## Risks

- **The derive re-implements serde's key rules;** the drift test keeps them
  equal.
- **Pressure on the attribute set.** Adding an attribute changes this plan
  first.
- **Domain carries UI facts** (labels, help, groups, summary), never sizes
  or looks.
