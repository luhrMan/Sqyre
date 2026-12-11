# Commands: one dispatch path, one palette

## Story

Toolbar buttons, keyboard shortcuts, view tabs, and the command palette (Ctrl/Cmd+K) invoke the same `CommandKind` / `run_command` path, so tree edits and panel opens stay in parity; the palette jumps to macros, catalog entities, and shell panels.

## Rules

### Dispatch

- Copy / cut / paste / undo / redo / add-action / variables open through `CommandKind` + `SqyreApp::run_command`.
- Palette catalog entries that open panels reuse the same `CommandKind` variants as the toolbar menus. Toolbar / shortcut tree edit ops stay out of the palette catalog, except Add Action.
- **Changing the macro waits for the run.** While a macro runs, every entry point to a command that changes it is unavailable: its button or menu item is disabled, its shortcut does nothing, and the palette omits it. When any shortcut may fire at all is in [keyboard-focus.md](keyboard-focus.md).

### Palette

- Empty query shows static shell commands (open panels / add browse) — not every macro or catalog entity.
- Ranking is by how well the query matches: an exact match, then a prefix, then a word prefix, then any other subsequence; a title match beats a hint match, which beats a keyword match. Equal matches list A–Z. No kind of command is favored over another.

## Examples

### Dispatch

- the one where the editor menu is built → entries are palette `CommandKind`s  
  `Test: crates/sqyre-ui/src/command_palette.rs::editor_menu_entries_are_palette_commands`
- the one where toolbar / shortcut tree ops are listed → they share `CommandKind`s, stay out of the palette catalog (except Add Action), and dispatch via `run_command`  
  `Test: crates/sqyre-ui/src/command_palette.rs::shell_tree_kinds_are_static_and_absent_from_palette_catalog`  
  `Test: crates/sqyre-app/src/app/commands.rs::shell_tree_kinds_dispatch_through_run_command`
- the one where a macro is running → mutating commands disappear from the palette  
  `Test: crates/sqyre-ui/src/command_palette.rs::running_omits_mutating_commands`

### Palette

- the one where the query is empty → macros and catalog entities are excluded  
  `Test: crates/sqyre-ui/src/command_palette.rs::empty_query_excludes_macros_and_entities`
- the one where the user types a short action prefix → Add Click ranks ahead of weaker hits  
  `Test: crates/sqyre-ui/src/command_palette.rs::typed_query_ranks_its_command_first`
- the one where the start of an entity's name is typed → that entity ranks first  
  `Test: crates/sqyre-ui/src/command_palette.rs::typed_query_ranks_its_command_first`
- the one where several commands match equally well → they list A–Z, open and create alike  
  `Test: crates/sqyre-ui/src/command_palette.rs::equal_matches_list_a_to_z`
- the one where the user types “add action” → the browse picker, an exact title match, ranks before individual types  
  `Test: crates/sqyre-ui/src/command_palette.rs::typed_query_ranks_its_command_first`

## Out of scope

- Recording capture key ownership (see [recording-input.md](recording-input.md))
- Palette list rows and keys (see [lists.md](lists.md))
