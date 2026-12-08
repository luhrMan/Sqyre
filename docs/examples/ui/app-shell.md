# App shell push panels host Macro, Data Editor, and Settings

## Story

One shared push-panel shell (top toolbar, collapsible left nav, middle, collapsible right); every side panel is a modular `sqyre_ui::layout::PanelSlots` (`add_top` + `add_middle` + `add_bottom`) hosts `app_shell::Page` (`MacroPage`, `DataEditor`, `Settings`) — not separate floating windows for those surfaces. Navigation is `app_shell::Page` + `navigate_to`, one shell every frame, **no back stack**; pages are `Page::NAV_TARGETS` icon tabs.

## Rules

- Left and right sides are egui push panels; collapsing a side grows the middle; left/right share one `app_shell::show_side`.
- Left and right are symmetric `egui::Panel::left/right(...).default_size(SIDE_DEFAULT_W).resizable(true).min_size(MIN_SIDE_FRAC).max_size(MAX_SIDE_FRAC).show_collapsible(...)`. `MIN_SIDE_FRAC`=0.15 / `MAX_SIDE_FRAC`=0.35 clamp panel width to 15%..35% of total available width (sqyre-lite); egui persists resize inside the parent; no app-level persisted width fraction; no `left_frac`, `app_shell_left_frac`, `main_right_split`, `data_editor_right_split`, and no realigning `PanelState` to a saved fraction. The shell persists only `app_shell_left_open` / `app_shell_right_open`, on toggle.
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_width_clamps_to_max_frac_of_total`
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_frac_limits_are_15_percent_to_35_percent`
- A side panel's content shrinks with it: dragging a panel narrower re-lays its search row and list rows at the new width (labels elide, trailing counts stay inside the panel) instead of clipping the wider layout.
  `Test: crates/sqyre-ui/src/layout/list_view.rs::rows_shrink_with_their_pane`
- Collapse/reopen controls live on the shared top bar's **bottom row** (`sqyre_ui::layout::sqyre_top_toolbar` panel toggles (app `app_shell` syncs + `persist_left_open`/`persist_right_open`); frameless, justified left/right); a collapsed side renders nothing (no strip). The right toggle has trailing space (not flush with the right edge).
  `Test: crates/sqyre-ui/src/layout/shell.rs::right_panel_toggle_has_trailing_space`
- Navigation buttons are sqyre-lite **frameless** (no background) with hover + accessible name; panel nav lists are `ListView`s (icon + name rows, selected); page tabs are icon-only `widgets::Button::icon(..).selected(..)` (selected state on active tab) in toolbar row 2 right after the left-panel toggle (`sqyre_ui::layout::shell::icon_tabs` via `ToolbarSlots::add_page_tabs`), in the order Macros, Data Editor, Settings; shell toggles `◀`/`▶`.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_tabs_are_macros_then_data_editor_then_settings`
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_tabs_sit_beside_the_left_panel_toggle`
- **Right panel modular slots**: list in middle; search + add in panel-local top bar; data/status in bottom bar (macro list: `sqyre_ui::macro_page::list::MacroListPanel::paint_top` / `paint_list` / `paint_bottom`, intents applied by the app).
- **Left panel**: page-specific nav in the middle; the bottom bar holds the buttons that switch the page's views (`icon_tabs`). The macro page has four views of the selected macro — macro tree, Variables, AI Macro Builder, YAML Macro Builder (`MacroCenter::VIEW_TABS`); a builder's view tab opens it through the same command as the palette.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::macro_view_tabs_switch_the_middle`
- Variables is a view of the selected macro: it fills the middle, and the right panel keeps the macro list. The palette's Open Variables shows the same view.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::variables_view_fills_the_middle_beside_the_macro_list`
  `Test: crates/sqyre-app/src/app_commands.rs::shell_tree_kinds_dispatch_through_run_command`
- Macro page (`Page::MacroPage`, `app_shell::macro_page`, `MacroCenter`); `app_top_row1_macro`.
- No "Macros" button in the macro-page central toolbar; right-panel collapse toggle shows/hides the macro list.
- The macro page's right panel is the macro list. Add Action (toolbar `+`, Ctrl+A, palette) is a picker that takes it over; Esc on an empty filter, ×, showing the macro list, or leaving the page closes it.
  `Test: crates/sqyre-app/src/app_shell/picker_panel.rs::add_action_takes_over_the_right_panel_until_closed`
  `Test: crates/sqyre-ui/src/add_action.rs::escape_on_an_empty_filter_and_close_button_close_the_picker`
- Data Editor left: the program search row (New program inside the pair, then add running programs and list scope) on top, the program list in the middle, and the editor tabs in the bottom bar — icon buttons (hover name) grouped Programs / Items / Coordinates / Tools with a separator between groups, wrapping when narrow. Each program row trails how many of the active tab's models it has (items, points, overlay buttons…; no count on Programs). Picking a program selects it on every tab. Right lists the selected program's entities for the active tab (every program under headers with the All programs scope); its search row trails expand/collapse (grouped lists only), then the sort menu, which hosts tag priority; on the Programs tab the right panel is empty and the middle is the selected program's form. New / delete program live in the left panel (program bar `+`, row menu Delete, Delete key), not the form footer.
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_tab_button_switches_the_editor_tab`
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_program_selects_it_and_clears_the_entity`
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::programs_tab_paints_no_entity_list`
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::program_rows_trail_the_active_tab_count`
- Settings left: search in the panel top bar, sections (`ListView`) in the middle; middle is the section body; right panel present; all three `Page`s share the same shell + left + right + top toolbar.
- Floaters remain only for palette, tips, record, confirms, and similar overlays.
- **Pickers take over the visible page's right panel** (no picker popups). A
  picker opened from a surface on the current page (e.g. a point / item / macro
  picker from the action edit tip on the macro page) replaces that page's right
  panel payload. When the picker's parent is dismissed (the edit tip closes), the
  right panel returns programmatically to the payload it showed before (e.g. the
  macro list). Nothing is stored: each frame the shell asks which host (edit
  tip, add-action defaults tip, Add Action itself, record review tip, Data Editor form) has a
  picker open. A collapsed right panel is shown for the picker and stays
  collapsed afterwards. Clicks in the picker panel do not dismiss its parent tip.
  `Test: crates/sqyre-app/src/app_shell/picker_panel.rs::edit_tip_picker_takes_over_the_collapsed_right_panel_until_closed`
  `Test: crates/sqyre-ui/src/action_tooltip/mod.rs::edit_tip_click_outside_ignored_while_a_picker_is_open`
- Each page implements `sqyre_ui::layout::ShellPage` (toolbar middle, status,
  left, right, center, floating, leave); the shell paints
  `Page::shell()` and never matches on the page. The shell owns the brand,
  window controls, page tabs and picker takeover.
- Pages keep no `open` flag: the shell's `Page` is the only "is it showing"
  state. Esc on Settings (after clearing its search) or the Data Editor makes
  `ShellPage::center` return `PageExit::Back` and the shell returns to the
  macro page. Overlay relocate mode and the live overlay preview follow the
  Data Editor page being shown.
- A page's popups never outlive the page: when another page shows (tab,
  palette, quick access, overlay Edit), `ShellPage::leave` closes the old
  page's confirm, prompts and pickers before anything paints; returning does
  not bring them back. Background capture polls and Settings persist keep
  running on every page.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::leaving_a_page_closes_its_popups`
  `Test: crates/sqyre-app/src/app_shell/mod.rs::escape_leaves_settings_and_data_editor_for_the_macro_page`
- A page's status line (`ShellPage::status`: Settings, Data Editor, or the open
  AI / YAML builder) paints in toolbar row 1 after the page's toolbar middle —
  never in a page-body footer.
  `Test: crates/sqyre-app/src/app_shell/mod.rs::page_status_paints_in_the_toolbar`
- The center has no shell scroll: a page body is `sqyre_ui::layout::page_body`
  (fixed clipped pane, both-axis scroll) or owns its pane (macro tree). Every
  side-panel middle is a clipped fixed pane, so content cannot widen the panel.
  `Test: crates/sqyre-ui/src/layout/shell.rs::page_body_scrolls_tall_content_inside_its_rect`
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_middle_is_a_clipped_fixed_pane`
- `sqyre_main_page` takes named `ShellSlots` / `ToolbarSlots` / `PanelSlots`; floating strips use `sqyre_ui::layout::float_bottom_right`.
- `macro_page::central` does not paint `footer_floats`; only `sqyre_main_page::add_floating_buttons` invokes `footer_floats`, once.
  `Test: crates/sqyre-app/src/app_shell/macro_page.rs::macro_tree_central_does_not_paint_floating_footer`

## Examples

- the one where showing the macro list from a command forces macro page and opens the right panel
  `Test: crates/sqyre-app/src/app_shell/mod.rs::show_macro_list_forces_macro_page_and_opens_panel`
- the one where opening Data Editor mode opens both side panels
  `Test: crates/sqyre-app/src/app_shell/mod.rs::navigate_to_opens_both_sides_for_editor_surfaces`
- the one where a persistent icon page tab navigates `Page` (no back stack)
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
- **Page contract.** Should each page implement one `Page` trait (toolbar middle,
  left / center / right slots, floating buttons) so `show_panels` iterates pages
  instead of matching on `Page` in five places? (Sequenced after
  [lists.md](lists.md).)
  A: yes please, anywhere that can consolidate code/calls
  *(done: `ShellPage`)*

## Out of scope

- Command palette ranking (see [command-palette.md](command-palette.md))
- Variables layout inside its view (see [variables-panel.md](variables-panel.md))
- Header name/tag layout (see [main-header.md](main-header.md))
- When persisted state is written (see [settings-preferences.md](settings-preferences.md))
