# Variable-reference fields, pills, and token autocomplete

## Story

Authors edit and read `{var}` through one helper path: chip overlays when idle, autocomplete for an open `{…`, unknown names warn without blocking; display pills share the same nested-chip language.

## Rules

- Value fields that accept variable refs use `validated_var_ref_edit` / `validated_var_ref_multiline_edit` / `paint_validated_var_ref` (or place a TextEdit and call `show_var_ref_autocomplete`) — do not invent a parallel editor.
- Var-name fields use `var_name_text_edit`.
- Unfocused non-empty **value** with a ref paints a chip overlay; click focuses the real editor.
- Unfocused non-empty **var-name** paints a name chip the same way.
- **Token autocomplete** (`{var}` in value fields, `@` in the AI / YAML builders) opens only while the caret is in an incomplete token, including in non-ASCII text, and applying replaces just that token. While it is open it consumes ↑↓ (wrapping, as in [lists.md](lists.md)), Enter|Tab and Esc. `{` after `$` and `{{` do not open it.
- Unknown refs are a **warning** (visual + tip), not a submit blocker.
- Neighbor chip click focuses that field only.
- Tree / tip / summary pills that show values with refs use the shared nested-chip paint (`paint_value_pill` / `paint_summary_pill_*` / `paint_var_ref_content`) — same unknown-warning color language as editors.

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

### Display pills

- the one where summary pills with refs paint at HiDPI → height stays within the tree row  
  `Test: crates/sqyre-ui/src/vars/pills.rs::summary_pills_fit_tree_row_at_hidpi`
- the one where plain and `{var}` value pills share a wrap row → same band height  
  `Test: crates/sqyre-ui/src/vars/pills.rs::plain_value_and_name_pills_share_row_height`
- the one where a tip wrap row hosts an expression pill → stays single-line  
  `Test: crates/sqyre-ui/src/vars/pills.rs::tip_expression_pills_stay_single_line_on_wrap_row`


## Out of scope

- Confirm-to-autocreate unknown variables (warn-only for this map)
- `sqyre-varref` escape / rename / parse edge cases (crate tests)
- YAML / code editors and other non-field TextEdit surfaces

## Implementation note (not acceptance criteria)

Primary module: `crates/sqyre-ui/src/vars/pills.rs`. Preview coord chips may place TextEdit manually but must call `var_ref_autocomplete_keys` + `show_var_ref_autocomplete`. Extend opts / public AC API instead of forking.
