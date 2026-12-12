# Variable-reference fields, pills, and token autocomplete

## Story

Authors edit and read `{var}` the same way in every field: chip overlays when idle, autocomplete for an open `{…`, unknown names warn without blocking; display pills share the same nested-chip language.

## Rules

- Every value field that accepts variable references, single- or multi-line, edits, autocompletes and warns the same way; there is no second editor for them.
- Every variable-name field is the same name editor.
- A point, search-area or cells field holds a reference ([entities.md](entities.md#references)) or exactly one `{variable}`, whose value is read as a reference when the macro runs; a value that is not one is a run error. A variable inside other text (`Game~{name}`) is not accepted.
- Variable names compare as entity names do ([entities.md](entities.md#names)): `{count}`, `{COUNT}` and `{ Count }` refer to one variable, and a runtime builtin's name is reserved in any case.
- Unfocused non-empty **value** with a ref paints a chip overlay; click focuses the real editor.
- Unfocused non-empty **var-name** paints a name chip the same way.
- **Token autocomplete** (`{var}` in value fields, `@` in the AI / YAML builders) opens only while the caret is in an incomplete token, including in non-ASCII text, and applying replaces just that token. While it is open it consumes ↑↓ (wrapping, as in [lists.md](lists.md)), Enter|Tab and Esc. `{` after `$` and `{{` do not open it.
- Unknown refs are a **warning** (visual + tip), not a submit blocker.
- Neighbor chip click focuses that field only.
- Tree, tip and summary pills that show values with references paint the same nested chips as the editors, with the same unknown-warning color.

## Examples

### Edit / focus / autocomplete

- the one where a value is unfocused and contains a ref → chip overlay shows; focused or plain text → no overlay  
  `Test: crates/sqyre-ui/src/vars/pills.rs::var_ref_overlay_only_when_unfocused_with_ref`
- the one where a var-name is nonempty and unfocused → name chip overlay  
  `Test: crates/sqyre-ui/src/vars/pills.rs::var_name_overlay_when_nonempty_unfocused`
- the one where the left chip is clicked beside a neighbor → only the left editor focuses  
  `Test: crates/sqyre-ui/src/vars/pills.rs::click_on_left_chip_focuses_left_editor_not_neighbor`
- the one where the caret is in incomplete `{co` → suggestions filter; apply inserts `{name}`  
  `Test: crates/sqyre-ui/src/vars/pills.rs::incomplete_var_ref_at_caret`  
  `Test: crates/sqyre-ui/src/vars/pills.rs::completion_filters_and_applies`
- the one where `@` completion is requested in a builder mid-token → popup opens only while typing  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::popup_opens_only_while_typing`
- the one where a builder's prompt text has non-ASCII → completion still replaces the span  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::completion_handles_non_ascii_text`

### Names

- the one where a variable is set as "Straße", then as " STRASSE ", then read and deleted as "strasse" → it is one variable, keeping its first spelling; "Count" and "COUNT" are one known name  
  `Test: crates/next/sqyre-next-domain/src/variables.rs::a_variable_is_one_name_per_key`
- the one where a variable is declared "ROWCOUNT" or "Monitor2WIDTH" → it is a reserved builtin name; "monitorxwidth" is not  
  `Test: crates/next/sqyre-next-domain/src/variables.rs::builtin_names_are_reserved_in_any_case`

### References from variables

- the one where a point is "{Target}" or a For Each Cell's cells are "{Area}" → each is a variable, and validation accepts it before the variable has a value  
  `Test: crates/next/sqyre-next-domain/src/coord_ref.rs::references_parse_once_into_their_parts`  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::for_each_cell_takes_its_cells_from_a_variable`

### Display pills

- the one where summary pills with refs paint at HiDPI → height stays within the tree row  
  `Test: crates/sqyre-ui/src/vars/pills.rs::summary_pills_fit_tree_row_at_hidpi`
- the one where plain and `{var}` value pills share a wrap row → same band height  
  `Test: crates/sqyre-ui/src/vars/pills.rs::plain_value_and_name_pills_share_row_height`
- the one where a tip wrap row hosts an expression pill → stays single-line  
  `Test: crates/sqyre-ui/src/vars/pills.rs::tip_expression_pills_stay_single_line_on_wrap_row`

## Out of scope

- Confirm-to-autocreate unknown variables (warn-only for this map)
- `sqyre_domain::varref` escape / parse edge cases (module tests)
- YAML / code editors and other non-field TextEdit surfaces
