# Search-first surfaces focus the filter on open

## Rules

- When a surface’s main job is type-to-filter (picker, palette, searchable combo), opening it focuses the search field once — not every frame.
- “Opening” is the field appearing: its first paint after a frame without it. Surfaces do not re-arm focus on open or close; one that stays open while its content is replaced (next run prompt, add-action after a pick) re-arms explicitly.
- Mouse/click paths still work if focus was moved away; keyboard type-to-filter is the default affordance on open.

## Examples

- the one where the add-action picker opens → search field has focus  
  `Test: crates/sqyre-app/tests/ui_interaction.rs::add_action_picker_focuses_search_on_open`
- the one where the command palette opens → search field has focus and type-to-filter works  
  `Test: crates/sqyre-app/tests/ui_interaction.rs::command_palette_focuses_search_on_open`
- the one where a search field stays shown after losing focus → it is not refocused; hidden for a frame and shown again → it focuses
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::search_field_focuses_when_it_appears`
- the one where an add-action tile is picked → the filter clears and focuses again
  `Test: crates/sqyre-ui/src/add_action.rs::search_focuses_when_picker_opens_and_reopens`
- the one where a searchable combo opens → search focuses once and keeps the query  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::searchable_combo_focuses_search_once_and_keeps_query`
- every `widgets::TextEdit` with a hint exposes the hint as its AccessKit name (tag draft / DE header / search)  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::text_edit_hint_is_accesskit_name`

## Questions

_(none — confirmed as its own map; applies to search-first surfaces, not every dialog)_

## Out of scope

- Layer-safe Esc/Enter after foreground dialogs (see [focus-layers.md](focus-layers.md))
- Filter behavior / empty states once search has focus (see [usability.md](usability.md))
