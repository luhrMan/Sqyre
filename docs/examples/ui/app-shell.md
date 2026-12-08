# App shell push panels host Macro, Data Editor, and Settings

## Story

One shared push-panel shell — top toolbar, collapsible left panel, middle, collapsible right panel — hosts the three pages (Macros, Data Editor, Settings) instead of separate floating windows. Navigation switches the page every frame with **no back stack**; pages are icon tabs.

## Rules

### Side panels

- Left and right are symmetric egui push panels; collapsing a side grows the middle, and a collapsed side renders nothing (no strip).
- Each side is resizable between 15% and 35% of the total available width. egui keeps the resized width; the app stores no width fraction and never realigns a panel to one. The shell persists only whether each side is open, on toggle.
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_width_clamps_to_max_frac_of_total`
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_frac_limits_are_15_percent_to_35_percent`
- A side panel's content shrinks with it: dragging a panel narrower re-lays its search row and list rows at the new width (labels elide, trailing counts stay inside the panel) instead of clipping the wider layout.
  `Test: crates/sqyre-ui/src/layout/list_view.rs::rows_shrink_with_their_pane`
- Every side panel has three slots: a top bar (search + add), the middle (the list), and a bottom bar (view switches, data / status). Every side-panel middle is a clipped fixed pane, so content cannot widen the panel.
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_middle_is_a_clipped_fixed_pane`
- Collapse / reopen toggles (`◀` / `▶`) sit on the top bar's bottom row, frameless, at the left and right ends; the right toggle has trailing space (not flush with the edge).
  `Test: crates/sqyre-ui/src/layout/shell.rs::right_panel_toggle_has_trailing_space`

### Pages and navigation

- Page tabs are frameless icon-only buttons with a hover / accessible name and a selected state, in toolbar row 2 right after the left-panel toggle, in the order Macros, Data Editor, Settings.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_tabs_are_macros_then_data_editor_then_settings`
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_tabs_sit_beside_the_left_panel_toggle`
- The shell owns the brand, window controls, page tabs and picker takeover; it paints whatever page is current and never special-cases one. The current page is the only "is it showing" state — pages keep no `open` flag.
- Esc on Settings (after clearing its search) or the Data Editor returns to the macro page.
- A page's popups never outlive the page: when another page shows (tab, palette, quick access, overlay Edit), the old page's confirm, prompts and pickers close before anything paints; returning does not bring them back. Background capture polls and Settings persist keep running on every page.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::leaving_a_page_closes_its_popups`
  `Test: crates/sqyre-app/src/app_shell/mod.rs::escape_leaves_settings_and_data_editor_for_the_macro_page`
- A page's status line (Settings, Data Editor, or the open AI / YAML builder) paints in toolbar row 1 after the page's toolbar middle — never in a page-body footer.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_status_paints_in_the_toolbar`
- The center has no shell scroll: a page body is a fixed clipped pane that scrolls on both axes, or owns its pane (macro tree).
  `Test: crates/sqyre-ui/src/layout/shell.rs::page_body_scrolls_tall_content_inside_its_rect`
- Floating windows remain only for the palette, tips, record, confirms, and similar overlays. Floating button strips sit bottom-right and paint once per frame.
  `Test: crates/sqyre-app/src/app_shell/macro_page.rs::macro_tree_central_does_not_paint_floating_footer`

### Macro page

- The right panel is the macro list; its collapse toggle shows / hides it. There is no "Macros" button in the central toolbar.
- The left panel's bottom bar switches between four views of the selected macro: macro tree, Variables, AI Macro Builder, YAML Macro Builder. A builder's view tab opens it through the same command as the palette.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::macro_view_tabs_switch_the_middle`
- Variables fills the middle while the right panel keeps the macro list; the palette's Open Variables shows the same view.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::variables_view_fills_the_middle_beside_the_macro_list`
  `Test: crates/sqyre-app/src/app_commands.rs::shell_tree_kinds_dispatch_through_run_command`
- Add Action (toolbar `+`, Ctrl+A, palette) is a picker that takes over the right panel; Esc on an empty filter, ×, showing the macro list, or leaving the page closes it.
  `Test: crates/sqyre-app/src/app_shell/picker_panel.rs::add_action_takes_over_the_right_panel_until_closed`
  `Test: crates/sqyre-ui/src/add_action.rs::escape_on_an_empty_filter_and_close_button_close_the_picker`

### Data Editor

- Left: the program search row on top (New program inside the search pair, then add running programs and the list-scope funnel), the program list in the middle, and the editor tabs in the bottom bar — icon buttons (hover name) grouped Programs / Items / Coordinates / Tools with a separator between groups, wrapping when narrow.
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_tab_button_switches_the_editor_tab`
- Each program row trails how many of the active tab's models it has (items, points, overlay buttons…; no count on Programs). Picking a program selects it on every tab.
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::program_rows_trail_the_active_tab_count`
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_program_selects_it_and_clears_the_entity`
- Right: the selected program's entities for the active tab (every program under headers with the All programs scope). Its search row trails expand/collapse (grouped lists only), then the sort menu, which hosts tag priority. On the Programs tab the right panel is empty and the middle is the selected program's form.
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::programs_tab_paints_no_entity_list`
- New / delete program live in the left panel (program bar `+`, row menu Delete, Delete key), not the form footer.
- Overlay relocate mode and the live overlay preview follow the Data Editor page being shown.

### Settings

- Left: search in the panel top bar, sections list in the middle; the middle is the section body; the right panel is present.

### Pickers

- Pickers take over the visible page's right panel (no picker popups). A picker opened from a surface on the current page (e.g. a point / item / macro picker from the action edit tip) replaces that page's right panel; when the picker's parent is dismissed, the right panel returns to what it showed before. Nothing is stored: each frame the shell asks which host (edit tip, add-action defaults tip, Add Action, record review tip, Data Editor form) has a picker open.
- A collapsed right panel is shown for the picker and stays collapsed afterwards. Clicks in the picker panel do not dismiss its parent tip.
  `Test: crates/sqyre-app/src/app_shell/picker_panel.rs::edit_tip_picker_takes_over_the_collapsed_right_panel_until_closed`
  `Test: crates/sqyre-ui/src/action_tooltip/mod.rs::edit_tip_click_outside_ignored_while_a_picker_is_open`

## Examples

- the one where showing the macro list from a command forces macro page and opens the right panel
  `Test: crates/sqyre-app/src/app_shell/mod.rs::show_macro_list_forces_macro_page_and_opens_panel`
- the one where a page tab opens the Data Editor → the page switches (no back stack) and both side panels open
  `Test: crates/sqyre-app/src/app_shell/mod.rs::navigate_to_opens_both_sides_for_editor_surfaces`
- the one where a side is collapsed → side renders nothing, middle grows, reopen from the shared top bar
  `Test: crates/sqyre-app/src/app_shell/mod.rs::collapsed_side_renders_nothing_and_middle_grows`
- the one where the active page tab shows it is selected
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_tab_active_tab_is_selected`
  `Test: crates/sqyre-ui/src/widgets/button.rs::selected_icon_paints_active_state`
- the one where the main page is the macro page
  `Test: crates/sqyre-app/src/app_shell/mod.rs::macro_page_is_the_default_and_only_macro_view_name`
- the one where no "Macros" button is painted; the collapse toggle shows/hides the macro list
  `Test: crates/sqyre-app/src/app_shell/macro_page.rs::macro_page_central_has_no_macros_button`

## Questions

- **Settings right panel content.** Every page keeps a right panel (decided). What
  does Settings show there: help for the hovered / focused setting, an outline of
  the active section's rows, recently changed settings, or something else?
  A: we'll decide later, it should probably have advanced settings for basic settings or something

## Out of scope

- Command palette ranking (see [commands.md](commands.md))
- Variables layout inside its view (see [variables-panel.md](variables-panel.md))
- Header name/tag layout (see [main-header.md](main-header.md))
- When persisted state is written (see [settings-preferences.md](settings-preferences.md))

## Implementation note (not acceptance criteria)

- Pages: `app_shell::Page` (`MacroPage`, `DataEditor`, `Settings`; `Page::NAV_TARGETS`), `navigate_to`. Each page implements `sqyre_ui::layout::ShellPage` (toolbar middle, status, left, right, center, floating, leave); the shell paints `Page::shell()`. Esc-back is `ShellPage::center` returning `PageExit::Back`; popups close in `ShellPage::leave`.
- Sides: one `app_shell::show_side` over `egui::Panel::left/right(...).default_size(SIDE_DEFAULT_W).resizable(true).min_size(MIN_SIDE_FRAC).max_size(MAX_SIDE_FRAC).show_collapsible(...)`; open state persists via `persist_left_open` / `persist_right_open` (`app_shell_left_open` / `app_shell_right_open`). Never `left_frac`, `app_shell_left_frac`, `main_right_split`, `data_editor_right_split`, or `sync_panel_width`.
- Slots: `sqyre_main_page` takes `ShellSlots` / `ToolbarSlots` / `PanelSlots` (`add_top` / `add_middle` / `add_bottom`); toggles are `sqyre_ui::layout::sqyre_top_toolbar`; tabs are `layout::shell::icon_tabs` (`ToolbarSlots::add_page_tabs`, `widgets::Button::icon(..).selected(..)`); nav lists are `ListView`s.
- Macro page: `app_shell::macro_page`, `MacroCenter` (`MacroCenter::VIEW_TABS`), `app_top_row1_macro`; the macro list is `sqyre_ui::macro_page::list::MacroListPanel::paint_top` / `paint_list` / `paint_bottom`, intents applied by the app.
- Bodies: `sqyre_ui::layout::page_body`; floating strips: `sqyre_ui::layout::float_bottom_right`, and only `sqyre_main_page::add_floating_buttons` calls `footer_floats` (never `macro_page::central`).
