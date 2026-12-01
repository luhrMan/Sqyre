# Command palette ranks and opens shell destinations

## Story

Ctrl/Cmd+K opens a type-to-filter command list that jumps to macros, catalog entities, and shell panels without mutating while a run is active.

## Rules

- Empty query shows static shell commands (open panels / add browse) — not every macro or catalog entity.
- Ranking prefers prefix matches; create/new commands are demoted relative to open/browse.
- While a macro is running, mutating commands are omitted from the catalog.
- Opening focuses search once (see [search-on-open.md](search-on-open.md)).

## Examples

- the one where the query is empty → macros and catalog entities are excluded  
  `Test: crates/sqyre-app/src/command_palette.rs::empty_query_excludes_macros_and_entities`
- the one where the user types a short action prefix → Add Click ranks ahead of weaker hits  
  `Test: crates/sqyre-app/src/command_palette.rs::clk_ranks_add_click`
- the one where a model/entity name is typed → open-entity beats create  
  `Test: crates/sqyre-app/src/command_palette.rs::typing_model_name_opens_entity_before_create`
- the one where a macro is running → mutating commands disappear from the list  
  `Test: crates/sqyre-app/src/command_palette.rs::running_omits_mutating_commands`
- the one where the user types “add action” → browse picker ranks before individual types  
  `Test: crates/sqyre-app/src/command_palette.rs::typing_add_action_opens_browse_picker_first`

## Questions

_(none)_

## Out of scope

- Toolbar / shortcut parity for tree edit ops (see [shell-commands.md](shell-commands.md))
- Nested popup focus while the palette is open (see [focus-layers.md](focus-layers.md))
