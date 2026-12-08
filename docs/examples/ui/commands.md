# Commands: one dispatch path, one palette

## Story

Toolbar buttons, keyboard shortcuts, view tabs, and the command palette (Ctrl/Cmd+K) invoke the same `CommandKind` / `run_command` path, so tree edits and panel opens stay in parity; the palette jumps to macros, catalog entities, and shell panels.

## Rules

### Dispatch

- Copy / cut / paste / undo / redo / add-action / variables open through `CommandKind` + `SqyreApp::run_command`.
- Palette catalog entries that open panels reuse the same `CommandKind` variants as the toolbar menus. Toolbar / shortcut tree edit ops stay out of the palette catalog, except Add Action.
- Mutating commands do not fire while a macro is running, a recorder is open (see [recording-input.md](recording-input.md)), or a text field owns focus; the palette omits them while a macro is running.

### Palette

- Empty query shows static shell commands (open panels / add browse) — not every macro or catalog entity.
- Ranking prefers prefix matches; create/new commands are demoted relative to open/browse.

## Examples

### Dispatch

- the one where a recorder is open → clipboard / undo shortcuts do not mutate the tree  
  `Test: crates/sqyre-app/src/ui_overlays/shortcuts.rs::shortcuts_do_not_fire_while_recorders_open`
- the one where the editor menu is built → entries are palette `CommandKind`s  
  `Test: crates/sqyre-ui/src/command_palette.rs::editor_menu_entries_are_palette_commands`
- the one where a macro-page view tab opens a builder → it runs the builder's palette `CommandKind`  
  `Test: crates/sqyre-app/src/app_shell/mod.rs::macro_view_tabs_switch_the_middle`
- the one where toolbar / shortcut tree ops are listed → they share `CommandKind`s, stay out of the palette catalog (except Add Action), and dispatch via `run_command`  
  `Test: crates/sqyre-ui/src/command_palette.rs::shell_tree_kinds_are_static_and_absent_from_palette_catalog`  
  `Test: crates/sqyre-app/src/app_commands.rs::shell_tree_kinds_dispatch_through_run_command`
- the one where a macro is running → mutating commands disappear from the palette  
  `Test: crates/sqyre-ui/src/command_palette.rs::running_omits_mutating_commands`

### Palette

- the one where the query is empty → macros and catalog entities are excluded  
  `Test: crates/sqyre-ui/src/command_palette.rs::empty_query_excludes_macros_and_entities`
- the one where the user types a short action prefix → Add Click ranks ahead of weaker hits  
  `Test: crates/sqyre-ui/src/command_palette.rs::clk_ranks_add_click`
- the one where a model/entity name is typed → open-entity beats create  
  `Test: crates/sqyre-ui/src/command_palette.rs::typing_model_name_opens_entity_before_create`
- the one where the user types “add action” → browse picker ranks before individual types  
  `Test: crates/sqyre-ui/src/command_palette.rs::typing_add_action_opens_browse_picker_first`

## Out of scope

- Search focus and Esc (see [keyboard-focus.md](keyboard-focus.md))
- Recording capture key ownership (see [recording-input.md](recording-input.md))
- Palette list rows and keys (see [lists.md](lists.md))
