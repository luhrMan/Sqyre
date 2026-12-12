# App shell push panels host Macro, Data Editor, and Settings

## Story

One shared push-panel shell — top toolbar, collapsible left panel, middle, collapsible right panel — hosts the three pages (Macros, Data Editor, Settings) instead of separate floating windows. Navigation switches the page every frame with **no back stack**; pages are icon tabs.

## Rules

### Side panels

- Left and right are symmetric egui push panels; collapsing a side grows the middle, and a collapsed side renders nothing (no strip).
- Each side is resizable between 15% and 35% of the total available width. egui keeps the resized width; the app stores no width fraction and never realigns a panel to one. The shell persists only whether each side is open, on toggle.
- Every side panel has three slots: a top bar (search + add), the middle (the list), and a bottom bar (view switches, data / status). Every side-panel middle is a clipped fixed pane, so content cannot widen the panel; it re-lays at the panel's width instead ([surface-sizing.md](surface-sizing.md)).
- Collapse / reopen toggles (`◀` / `▶`) sit on the top bar's bottom row, frameless, at the left and right ends; the right toggle has trailing space (not flush with the edge).

### Pages and navigation

- Page tabs are frameless icon-only buttons ([accessible-names.md](accessible-names.md)) with a selected state, in toolbar row 2 right after the left-panel toggle, in the order Macros, Data Editor, Settings.
- The shell owns the brand, window controls, page tabs and picker takeover; it paints whatever page is current and never special-cases one. The current page is the only "is it showing" state — pages keep no `open` flag.
- A page's popups close with the page ([dismissal.md](dismissal.md)) whichever way another page shows (tab, palette, quick access, overlay Edit), before anything paints. Background capture polls and Settings persist keep running on every page.
- A page's status line (Settings, Data Editor, or the open AI / YAML builder) paints in toolbar row 1 after the page's toolbar middle — never in a page-body footer.
- The center has no shell scroll: a page body is a fixed clipped pane that scrolls on both axes, or owns its pane (macro tree).
- Floating windows remain only for the palette, tips, record, confirms, and similar overlays. Floating button strips sit bottom-right and paint once per frame.

### Macro page

- The right panel is the macro list; its collapse toggle shows / hides it. There is no "Macros" button in the central toolbar.
- The left panel's bottom bar switches between four views of the selected macro: macro tree, Variables, AI Macro Builder, YAML Macro Builder. A builder's view tab opens it through the palette's command ([commands.md](commands.md)).
- Variables fills the middle while the right panel keeps the macro list.
- A macro in `db.yaml` that does not load (an unknown action type or key name, a malformed field) stays in the library as written and can't run. The rest of the library loads. The macro list shows it Untagged with the Error badge and says why on hover; its row menu offers only Delete. Selecting it opens its YAML in the YAML Macro Builder ([Macro builders](#macro-builders)).
- When `db.yaml` itself does not load (not YAML, or its root or `programs:` the wrong shape), the macro list shows why, and nothing is saved until it loads: every change reports that it was not saved, and the file stays as written. Settings → Data reload reads it again.
- Add Action (toolbar `+`, Ctrl+A, palette) is a picker that takes over the right panel; Esc, ×, showing the macro list, or leaving the page closes it.

### Variables view

- Declared, Runtime and Built-ins are lists ([lists.md](lists.md)). Clicking a declared variable edits it; its row menu offers Edit / Remove.
- The Declared list absorbs leftover height when the Runtime list is empty or short, so the pane has no dead empty band.
- Built-ins rows show `name — description` on one line; long ones elide ([surface-sizing.md](surface-sizing.md)).

### Macro builders

- The AI Macro Builder's import validates its roots and rejects db.yaml dumps.
- The YAML Macro Builder's stub expand keeps list structure (`-` dashes) and emits type lines.
- An AI or YAML import is a new macro, and a YAML Apply under a new name renames the macro ([entities.md](entities.md#names)); the apply is one save and one undo step.
- A macro that does not load opens in the YAML Macro Builder as written, marked "does not load", with its load error on the status line. Apply replaces it with the macro once the YAML loads and validates, under a free name, and selects it; Run Macro actions that called it follow that name; until then nothing changes. Selecting a macro in the list meanwhile shows that macro's tree (the draft is kept).

### Data Editor

- Left: the program search row on top (New program inside the search pair, then add running programs and the list-scope funnel), the program list in the middle, and the editor tabs in the bottom bar — icon buttons grouped Programs / Items / Coordinates / Tools with a separator between groups, wrapping when narrow.
- Each program row trails how many of the active tab's models it has (items, points, overlay buttons…; no count on Programs). Picking a program selects it on every tab.
- Right: the selected program's entities for the active tab (every program under headers with the All programs scope). Its search row trails expand/collapse (grouped lists only), then the sort menu, which hosts tag priority. On the Programs tab the right panel is empty and the middle is the selected program's form.
- New / delete program live in the left panel (program bar `+`, row menu Delete, Delete key), not the form footer.
- Overlay relocate mode and the live overlay preview follow the Data Editor page being shown.
- A program in `db.yaml` that does not load (its name is not text, or it is not a mapping of fields) stays in `db.yaml` as written, and its name stays taken. The rest of the library loads. An import whose archive holds that name, loaded or not, takes the archive's entry.

### Settings

- Left: search in the panel top bar, sections list in the middle; the middle is the section body; the right panel is present.

### Pickers

- Pickers take over the visible page's right panel (no picker popups). A picker opened from a surface on the current page (e.g. a point / item / macro picker from the action edit tip) replaces that page's right panel; when the picker's parent is dismissed, the right panel returns to what it showed before. Nothing is stored: each frame the shell asks which host (edit tip, add-action defaults tip, Add Action, record review tip, Data Editor form) has a picker open.
- A collapsed right panel is shown for the picker and stays collapsed afterwards. The picker is a child of the surface that opened it ([dismissal.md](dismissal.md)).

## Examples

### Side panels

- the one where a side is collapsed → side renders nothing, middle grows, reopen from the shared top bar  
  `Test: crates/sqyre-app/src/shell/mod.rs::collapsed_side_renders_nothing_and_middle_grows`
- the one where a side's width would exceed 35% of the total → it is clamped; the limits are 15% and 35%  
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_width_clamps_to_max_frac_of_total`
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_frac_limits_are_15_percent_to_35_percent`
- the one where a side panel's middle content is wider than the panel → it is clipped and the panel keeps its width  
  `Test: crates/sqyre-ui/src/layout/shell.rs::side_panel_middle_is_a_clipped_fixed_pane`
- the one where the right toggle paints → it has trailing space before the edge  
  `Test: crates/sqyre-ui/src/layout/shell.rs::right_panel_toggle_has_trailing_space`

### Pages and navigation

- the one where the page tabs paint → Macros, Data Editor, Settings, right after the left-panel toggle  
  `Test: crates/sqyre-app/src/shell/mod.rs::page_tabs_are_macros_then_data_editor_then_settings`
  `Test: crates/sqyre-app/src/shell/mod.rs::page_tabs_sit_beside_the_left_panel_toggle`
- the one where the active page tab shows it is selected  
  `Test: crates/sqyre-app/src/shell/mod.rs::page_tab_active_tab_is_selected`
  `Test: crates/sqyre-ui/src/widgets/button.rs::selected_icon_paints_active_state`
- the one where navigation opens the Data Editor or Settings → the page switches (no back stack) and both side panels open  
  `Test: crates/sqyre-app/src/shell/mod.rs::navigate_to_opens_both_sides_for_editor_surfaces`
- the one where a page has a status line → it paints in toolbar row 1, not a body footer  
  `Test: crates/sqyre-app/src/shell/mod.rs::page_status_paints_in_the_toolbar`
- the one where a page body is taller than the center → it scrolls inside its own rect  
  `Test: crates/sqyre-ui/src/layout/shell.rs::page_body_scrolls_tall_content_inside_its_rect`
- the one where the macro tree paints the center → it paints no floating footer of its own  
  `Test: crates/sqyre-app/src/shell/macro_page.rs::macro_tree_central_does_not_paint_floating_footer`

### Macro page

- the one where the main page is the macro page  
  `Test: crates/sqyre-app/src/shell/mod.rs::macro_page_is_the_default_and_only_macro_view_name`
- the one where no "Macros" button is painted; the collapse toggle shows/hides the macro list  
  `Test: crates/sqyre-app/src/shell/macro_page.rs::macro_page_central_has_no_macros_button`
- the one where showing the macro list from a command forces macro page and opens the right panel  
  `Test: crates/sqyre-app/src/shell/mod.rs::show_macro_list_forces_macro_page_and_opens_panel`
- the one where each view tab is clicked → the middle switches to that view  
  `Test: crates/sqyre-app/src/shell/mod.rs::macro_view_tabs_switch_the_middle`
- the one where the Macros tab is clicked from another page → the macro tree shows, whichever view was left showing  
  `Test: crates/sqyre-app/src/shell/mod.rs::macros_tab_shows_the_macro_tree`
- the one where Variables is shown → it fills the middle beside the macro list  
  `Test: crates/sqyre-app/src/shell/mod.rs::variables_view_fills_the_middle_beside_the_macro_list`
- the one where Add Action opens → it takes over the right panel until closed  
  `Test: crates/sqyre-app/src/shell/picker_panel.rs::add_action_takes_over_the_right_panel_until_closed`
- the one where db.yaml holds a macro that does not load → its row is Untagged with the Error badge and its load error on hover  
  `Test: crates/sqyre-ui/src/macro_page/list.rs::broken_entries_list_untagged_with_their_error`  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_macro_that_does_not_load_survives_a_save_as_written`
- the one where db.yaml's `programs:` is a list → the load fails  
  `Test: crates/sqyre-persist/src/database.rs::programs_that_are_not_a_mapping_fail_the_load`  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_db_that_is_not_a_db_does_not_load`
- the one where db.yaml did not load and a change is saved → the save is refused and the file stays as written  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_library_that_did_not_load_never_saves`

### Variables view

- the one where Runtime has no snapshot → the Declared list reaches the window bottom  
  `Test: crates/sqyre-ui/src/variables_panel.rs::short_runtime_list_reaches_window_bottom`
- the one where the runtime filter is a fuzzy subsequence → matching names stay, others drop  
  `Test: crates/sqyre-ui/src/variables_panel.rs::runtime_filter_uses_fuzzy_subsequence`
- the one where a declared variable is clicked → its edit form opens  
  `Test: crates/sqyre-ui/src/variables_panel.rs::clicking_a_declared_variable_opens_its_edit_form`

### Macro builders

- the one where AI import is prepared → wire keys and catalog are present; bad roots rejected  
  `Test: crates/sqyre-ui/src/macro_page/prompt_builder.rs::prepare_import_validates_and_renames`  
  `Test: crates/sqyre-ui/src/macro_page/prompt_builder.rs::prepare_import_rejects_bad_root`
- the one where a YAML stub expands → type line produced and list dashes kept  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::stub_expand_produces_type_line`  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::stub_expand_keeps_list_dash`
- the one where a macro that does not load is opened → the builder edits its YAML as written; Apply replaces it with the macro and selects it, and Delete removes it  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::broken_session_edits_the_raw_yaml_until_applied`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::repair_replaces_a_broken_entry_and_delete_removes_one`

### Data Editor

- the one where an editor tab button is clicked → the editor tab switches  
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_tab_button_switches_the_editor_tab`
- the one where a tab is active → each program row trails that tab's count  
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::program_rows_trail_the_active_tab_count`
- the one where a program row is clicked → that program is selected and the entity selection clears  
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_program_selects_it_and_clears_the_entity`
- the one where the Programs tab is active → the right panel paints no entity list  
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::programs_tab_paints_no_entity_list`
- the one where db.yaml holds a program that does not load beside one that does, and a macro is added → both programs are in db.yaml after the save, the broken one as written  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_broken_program_survives_a_macro_commit_and_reload`  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_program_that_does_not_load_survives_and_holds_its_name`
- the one where a program is created under a broken program's name → it takes the next free name; deleting the broken program removes it  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_broken_program_name_is_taken_until_deleted`
- the one where an import's archive holds a program name the live library holds → the archive's entry wins, loaded or not  
  `Test: crates/sqyre-persist/src/import.rs::broken_programs_merge_by_name_like_programs`

### Pickers

- the one where the edit tip opens a picker while the right panel is collapsed → the picker shows there until closed, and the panel stays collapsed  
  `Test: crates/sqyre-app/src/shell/picker_panel.rs::edit_tip_picker_takes_over_the_collapsed_right_panel_until_closed`

## Questions

- **Settings right panel content.** Every page keeps a right panel (decided). What
  does Settings show there: help for the hovered / focused setting, an outline of
  the active section's rows, recently changed settings, or something else?
  A: we'll decide later, it should probably have advanced settings for basic settings or something
- **Number variables with text.** A declared Number variable whose initial value is not a number starts as text. Should the Variables view refuse that value instead?

## Out of scope

- Variable-ref autocomplete inside action editors and the builders' `@` completion (see [var-ref-fields.md](var-ref-fields.md))
- Runtime Prompt questions (see [waiting-actions.md](../runtime/waiting-actions.md))
- When persisted state is written (see [settings-preferences.md](settings-preferences.md))
