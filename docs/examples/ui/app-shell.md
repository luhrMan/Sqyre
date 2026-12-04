# App shell push panels host Main, Data Editor, and Settings

## Story

One shared push-panel shell (top toolbar, collapsible left nav, middle, collapsible right) hosts Main, Data Editor, and Settings — not separate floating windows for those surfaces.

## Rules

- Left and right sides are egui push panels; collapsing a side grows the middle; left/right share one `app_shell::show_side`.
- Left and right are symmetric `egui::Panel::left/right(...).default_size(SIDE_DEFAULT_W).resizable(true).show_collapsible(...)`. egui decides sizing inside the parent; no app-level width fraction; no `left_frac`, `app_shell_left_frac`, `main_right_split`, `data_editor_right_split`, `MIN_SIDE_FRAC`/`MAX_SIDE_FRAC`.
- Collapse/reopen controls live in the shared top bar (`app_shell::shell_toggle_left`, `app_shell::shell_toggle_right`); a collapsed side renders nothing (no strip).
- Navigation buttons keep their icons (Main `📁`/`⚙`, shell `◀`/`▶`, back `←`).
- Main macro-tree toolbar selects Macro list, Add Action, or Variables; the right panel shows exactly one of those payloads (last control wins).
- Data Editor left lists model tabs; right lists entities for the active tab; middle is the form.
- Settings left lists sections; middle is the section body; right stays collapsed; `shell_toggle_right` is hidden.
- Floaters remain only for palette, tips, record, confirms, and similar overlays.

## Examples

- the one where opening Variables from a command forces Main mode and opens the right panel
  `Test: crates/sqyre-app/src/app_shell/mod.rs::open_main_right_forces_main_mode_and_opens_panel`
- the one where opening Data Editor mode opens both side panels
  `Test: crates/sqyre-app/src/app_shell/mod.rs::open_mode_opens_both_sides_for_editor_surfaces`
- the one where Main navigation and Macro list controls are used
  `Test: crates/sqyre-app/tests/ui_interaction.rs::shell_navigation_and_macro_list_controls`
- the one where toolbar controls switch the Main right payload → only the selected payload is visible
  `Test: crates/sqyre-app/tests/ui_interaction.rs::main_right_payload_switches_from_toolbar`
- the one where a side is collapsed → side renders nothing, middle grows, reopen from the shared top bar
  `Test: crates/sqyre-app/src/app_shell/mod.rs::collapsed_side_renders_nothing_and_middle_grows`
- the one where a side is dragged → width remembered in egui `PanelState`
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::panel_width_remembered_in_egui_panel_state`

## Out of scope

- Command palette ranking (see [command-palette.md](command-palette.md))
- Variables list layout inside the right panel (see [variables-panel.md](variables-panel.md))
- Header name/tag layout (see [main-header.md](main-header.md))
- Layout-chrome persistence mechanics (see [persisted-ui.md](persisted-ui.md))
