# App shell push panels host Main, Data Editor, and Settings

## Story

One shared push-panel shell (top toolbar, collapsible left nav, middle, collapsible right) hosts `app_shell::Page` (`MainPage`, `DataEditor`, `Settings`) — not separate floating windows for those surfaces. Navigation is `app_shell::Page` + `navigate_to`, one shell every frame, **no back stack**; pages are `Page::NAV_TARGETS` icon tabs.

## Rules

- Left and right sides are egui push panels; collapsing a side grows the middle; left/right share one `app_shell::show_side`.
- Left and right are symmetric `egui::Panel::left/right(...).default_size(SIDE_DEFAULT_W).resizable(true).show_collapsible(...)`. egui decides sizing inside the parent; no app-level width fraction; no `left_frac`, `app_shell_left_frac`, `main_right_split`, `data_editor_right_split`, `MIN_SIDE_FRAC`/`MAX_SIDE_FRAC`.
- Collapse/reopen controls live on the shared top bar's **bottom row** (`sqyre_widgets::sqyre_top_toolbar` panel toggles (app `app_shell` syncs + `persist_left_open`/`persist_right_open`); frameless, justified left/right); a collapsed side renders nothing (no strip).
- Navigation buttons are sqyre-lite **frameless** (no background) with hover + accessible name; panel nav uses `sqyre_widgets::sqyre_nav_button_selected` (icon + name, selected); page tabs are icon-only `sqyre_widgets::sqyre_frameless_button` in a persistent bottom strip (`app_shell::shell_page_tabs`); shell toggles `◀`/`▶`.
- Main macro-tree toolbar selects Macro list, Add Action, or Variables; the right panel shows exactly one of those payloads (last control wins).
- Data Editor left lists model tabs; right lists entities for the active tab; middle is the form.
- Settings left lists sections; middle is the section body; right panel present; all three `Page`s share the same shell + left + right + top toolbar.
- Floaters remain only for palette, tips, record, confirms, and similar overlays.
- `sqyre_main_page` takes named `ShellSlots` / `ToolbarSlots`; floating strips use `sqyre_widgets::float_bottom_right`.
- `main::central` does not paint `footer_floats`; only `sqyre_main_page::add_floating_buttons` invokes `footer_floats`, once.
  `Test: crates/sqyre-app/src/app_shell/main.rs::macro_tree_central_does_not_paint_floating_footer`

## Examples

- the one where opening Variables from a command forces Main mode and opens the right panel
  `Test: crates/sqyre-app/src/app_shell/mod.rs::open_main_right_forces_main_mode_and_opens_panel`
- the one where opening Data Editor mode opens both side panels
  `Test: crates/sqyre-app/src/app_shell/mod.rs::navigate_to_opens_both_sides_for_editor_surfaces`
- the one where a persistent icon page tab navigates `Page` (no back stack)
  `Test: crates/sqyre-app/src/app_shell/mod.rs::navigate_to_opens_both_sides_for_editor_surfaces`
- the one where a side is collapsed → side renders nothing, middle grows, reopen from the shared top bar
  `Test: crates/sqyre-app/src/app_shell/mod.rs::collapsed_side_renders_nothing_and_middle_grows`

## Out of scope

- Command palette ranking (see [command-palette.md](command-palette.md))
- Variables list layout inside the right panel (see [variables-panel.md](variables-panel.md))
- Header name/tag layout (see [main-header.md](main-header.md))
- Layout-chrome persistence mechanics (see [persisted-ui.md](persisted-ui.md))
