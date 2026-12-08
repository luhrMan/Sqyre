# Shell commands share one dispatch path

## Story

Toolbar buttons, keyboard shortcuts, and the command palette invoke the same `CommandKind` / `run_command` path so tree edit and panel-open actions stay in parity.

## Rules

- Copy / cut / paste / undo / redo / add-action / variables open through `CommandKind` + `SqyreApp::run_command`.
- Mutating tree shortcuts do not fire while a macro is running, a recorder is open, or a text field owns focus.
- Palette catalog entries that open panels reuse the same `CommandKind` variants as the toolbar menus.

## Examples

- the one where a recorder is open → clipboard / undo shortcuts do not mutate the tree  
  `Test: crates/sqyre-app/src/ui_overlays/shortcuts.rs::shortcuts_do_not_fire_while_recorders_open`
- the one where the editor menu is built → entries are palette `CommandKind`s  
  `Test: crates/sqyre-ui/src/command_palette.rs::editor_menu_entries_are_palette_commands`
- the one where a macro-page view tab opens a builder → it runs the builder's palette `CommandKind`  
  `Test: crates/sqyre-app/src/app_shell/mod.rs::macro_view_tabs_switch_the_middle`
- the one where toolbar / shortcut tree ops are listed → they share `CommandKind`s, stay out of the palette catalog (except Add Action), and dispatch via `run_command`  
  `Test: crates/sqyre-ui/src/command_palette.rs::shell_tree_kinds_are_static_and_absent_from_palette_catalog`  
  `Test: crates/sqyre-app/src/app_commands.rs::shell_tree_kinds_dispatch_through_run_command`


## Out of scope

- Palette ranking / create-vs-open (see [command-palette.md](command-palette.md))
- Recording capture key ownership (see [recording-input.md](recording-input.md))
