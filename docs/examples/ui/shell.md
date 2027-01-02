# Shell: pages, panels and commands

## Story

One window holds three pages (Macros, Data Editor, Settings), each laid out in the same three panels: a list on the left, the selected thing in the middle, and its selected part on the right. Every command is one command, whether it comes from a button, a row menu, a shortcut or the command palette.

## Rules

### Panels

- A page is three egui panels: the left panel holds the page's lists, the middle the selected thing, the right panel the selected thing's selected part (an action's form, an entity's form). Anything deeper opens in a window ([surfaces.md](surfaces.md)).
- The left panel stands beside the middle and shrinks to its icons; the right panel slides over the middle, opens from its strip at the window's edge, and closes by a double click on its edge or a click or tap on the dimmed middle beside it ([layout.md](layout.md)). At first the left one is open and the right one closed. The left one is resizable, and on a window wider than it is tall the right one too. Selecting a row that has something to show in a closed right panel opens it, the row already selected included: an action, a variable, a program's entity or icon variant, an action type's default, or a settings section with advanced settings. Whether each is open is saved, and so are their widths and the window's geometry.
- The toolbar is two rows with no line between them. The first opens with the Sqyre shield at its left end and has the title in the window's middle. The second has the page tabs at its left end (icon buttons in the order Macros, Data Editor, Settings), a line on every page, and on Macros then Run; at its right end, a line, Undo and Redo, in that order.
- The title is the selected macro's name on Macros, and on the Data Editor the selected program's icon, then after a "›" the icon of an item or icon variant selected of it, or the name of any other thing selected on the active tab. Settings has none, and neither has a page with nothing selected. A program, item or icon variant in the title has its name in its tooltip. A program with no saved icon is the Programs glyph ([lists.md](lists.md)). Names too long for the room between the shield and the window's buttons are cut short, a short one leaving its room to a long one.
- A double click on a name or icon of the title makes that name a field, all of it selected, without opening a panel or changing the tab. It is the same rename as everywhere ([entities.md](entities.md#names)): Enter renames, Esc or the field's X keeps the old name, and a name half typed is asked about before it would go. A name that cannot be renamed, or not now, stays text or an icon.
- The status line stands in the space between the page tabs, or Run, and Undo, and never moves them. Its own buttons come before its text, which is cut short to fit ([surfaces.md](surfaces.md)). A click on its problem mark goes to the worst problem, then the newest of those; a click on the problem text goes to the newest problem the line names ([layout.md](layout.md)).
- The shield opens the command palette. While a macro runs its S animates as the loading spinner and the shield stops that macro instead, whichever macro is selected and on every page; its name and tooltip then say so ("Stop Farm"). The palette's shortcut opens the palette all the same.
- The shield's S and outline are in the accent colour, or their own ([settings-preferences.md](settings-preferences.md)), and follow it as soon as the setting changes. The shield itself stays dark.
- The window icon, the tray icon, and on Linux the icon the desktop shows for the app, take the accent, or a colour of their own, on the S and outline, and follow it as soon as the setting changes. The packaged install icons stay the brand gold.

### Pages

- The current page is the only "is it showing" state; there is no back stack. Leaving a page closes its surfaces first ([surfaces.md](surfaces.md)). Capture polling and settings saving keep running on every page.
- **Macros:** the left panel is the macro list; the middle shows the selected macro as one of four views, switched at the left panel's pinned foot ([layout.md](layout.md)): its action tree, its variables, the AI Macro Builder, the YAML Macro Builder.
- However a macro becomes selected (its list row, New, Duplicate, an AI import, a YAML save, the palette), all of it shows at once: its row in the list, action tree and variables. Nothing of the macro selected before it stays.
- The toolbar's Run runs the selected macro, and shows on the Macros page only. It is Stop while any macro runs; on the other pages the shield stops it. No other button runs a macro.
- The action tree's bottom toolbar reads, from its left end, Add action and Record, and at its right end Delays, Hotkey and Tags. In a middle too narrow for them all, the row scrolls sideways.
- **Macro settings:** a macro's delays, its hotkey and its tags are each a popup ([surfaces.md](surfaces.md)) from its own button on the action tree's bottom toolbar, beside Add action's popup and Record; one is open at a time. Each ends in the Save of the macro's settings, and closing one asks about what it did not save ([fields.md](fields.md#saving)).
- **Variables:** Declared, Runtime and Built-ins are lists ([lists.md](lists.md)); selecting a declared variable edits it on the right. A Built-in row reads `name — description`. A declared Number variable whose starting value is not a number is reported on its row and its macro does not run until the value is fixed; an empty starting value is allowed.
- **Data Editor:** the left panel is the program list with New program in its search row; the middle is the selected program's entities for the active tab, and the right panel the selected entity's form. The editor tabs (Programs; Items and Masks; Points, Search Areas, Mouse Paths, Atlases and Overlay Buttons, which have a place on screen; and the tools Screen Cap and Match Check) stand in the left panel's pinned foot, from its left end, with one separator between those four groups, on one row that scrolls sideways, by the mouse wheel too, when the panel is too narrow for it, and scrolls to a tab when it opens. A panel at its icons has them one under the other ([layout.md](layout.md)). On the Programs tab the middle is the program's own form, whose Save stands in the middle's foot. On every other tab a program's row shows how many entities that tab lists for it, whatever the tab's search. The Programs tab has how many programs it lists, nought included, in a small bubble over its button's top right corner, whatever its search. Each entity tab always has how much the selected program has on it, nought included, in that same bubble; with no program selected those are none. Screen Cap and Match Check have none. With the setting for empty programs off, as it is to begin with, a tab leaves out the programs that have nothing on it, except the selected one and any a search finds.
- **Settings:** the left panel lists the sections with the settings search; the middle is the selected section's basic settings; the right panel shows that section's advanced settings. In Action defaults the middle is the action types and the right panel the selected type's default ([settings-preferences.md](settings-preferences.md)).

### Templates

- A template is a ready-made macro to start from. The templates open as a popup from their button after New in the macro list's search row. A list with no macros offers them under its text too, and so does the command palette, which opens the list's panel if it is closed.
- The popup is a picker ([lists.md](lists.md#filter)) in sections, the easiest first: each template is its name over what it is for. The search finds it by its name, or by what stands in the words under it.
- A pick makes a macro of the template's name, or that name with a counter while it is taken ([entities.md](entities.md#names)), and shows it in the action tree. It is the user's own from then on. A template whose macro runs others makes those too, all in one undo step, and the macro runs the ones made with it.
- A template runs as it is made: what only the user knows, it asks for with a Prompt when it runs. Where the user has to get something ready after that, the Prompt says so, and the macro waits for F8. The one that finds an item needs an item made first, and says so where it is picked and when it runs.
- A template has no hotkey and no tags. None is added while a macro runs.

### Builders

- The AI Macro Builder imports the pasted reply, whether it is the YAML alone or that YAML in a Markdown code block. A whole `db.yaml` is refused as one, and a reply that is no good macro is refused with what is wrong; either way the reply stays to be fixed.
- Every change that saves is one undo step, and undo and redo save like it; a new change drops what was undone. The last 100 steps are kept; loading the library again clears them.
- After an undo or redo the status line says for four seconds what it did, by name and kind of change ("Undid: deleted macro Farm"); another one replaces it at once. It stands in front of a warning or an update notice, never of an error. The Undo and Redo buttons' tooltips name the step they would take the same way. A change to a macro's actions reads as an edit of the macro.
- An AI or YAML import is a new macro ([entities.md](entities.md#names)), and saving YAML under a new name renames the macro; each is one save and one undo step.
- The YAML builder shows the selected macro as it is saved, and its button is Save macro; with no macro there is a blank one, and the button is Import. Import, there and in the AI builder, is a green tray with an arrow into it.
- Text nobody edited follows every change to the macro. Edited text stays and says that the macro changed, and Save then asks whether to **Overwrite** the macro or **Reload** its YAML.
### Commands

- Every command runs the same way from every place it is offered: its toolbar button, row menu, shortcut and palette entry.
- While a macro runs, every command that changes it is unavailable: its button or menu entry is disabled, its shortcut does nothing, and the palette leaves it out. A prompt that was already waiting stays, and answering it with a change is refused until the run ends. When a shortcut may act at all is in [surfaces.md](surfaces.md).
- The command palette (Ctrl/Cmd+K) lists the shell's commands, and with a query also macros and program entities to jump to, filtered like every list ([lists.md](lists.md)) and listed A–Z. What follows a name, "— Macro", starts at one x in every row, set by the longest name listed; a name wider than half the palette pushes only its own. A jump to a program or an item is only that one's icon, with its name in the tooltip; a jump into a program leads with that program's saved icon when it has one.

### Starting

- Only one Sqyre runs at a time for a user: starting it again does nothing while it runs, and works once it has ended, however it ended.
- A crash is written to the log folder with what Sqyre was doing.
- The first start says what Sqyre needs from this desktop and why, and starts nothing that makes the desktop ask until the user continues. It is asked once; Esc does not skip it.
- The macro selected last is selected again, unless that is turned off.
- On Linux the window uses X11 wherever an X server answers, XWayland included, because a native Wayland window cannot be hidden.
- With the setting on, Sqyre starts when the user logs in. Where that cannot be set the error says why and the setting goes back.
- On Windows a release build opens only its own window, never a console. `--version` and `--help` open no window: they print to the terminal Sqyre was started from.

### Tray

- A minimized, covered or hidden window draws nothing, and everything else goes on: macro hotkeys, the tray, on-screen buttons and a run's end work as if it were shown.
- The desktop app installs a system-tray icon at startup. Its menu is Focus window, Hide application (checked while the window is hidden) and Quit, with a separator before Quit; left-clicking the icon while the window is hidden shows it.
- Hide application hides the main window in the tray; the tray goes on answering while hidden, so the toggle (or Focus, or a left click) brings it back, focused. So does a run that reaches a Prompt ([waiting-actions.md](../runtime/waiting-actions.md)). Nothing else does: a change to a macro or a program made meanwhile leaves it hidden. Quit closes the app without showing the window first, unless unsaved edits are to be asked about: then the window comes to the front, whether it was hidden, minimized or behind another.
- On Android the icon is in the status bar, by an ongoing notification that is up while Sqyre and its accessibility service both run. A tap on it opens Sqyre, and its one button is Quit, which opens Sqyre too and then quits. It has no Hide: Home hides an app. While the screen is recorded the same notification says so. Android 13 and later show it only when notifications are allowed: Sqyre asks for that once, the first time it is in front with its accessibility service on, and after a refusal leaves it to Settings → Permissions.
- With the settings on, closing the window hides it in the tray instead of quitting, and Sqyre starts hidden there. Without a tray the window can hide in, as on Android, neither happens.
- A tray that cannot install is logged and the app runs without one; nothing else changes.

## Examples

- the one where each template is picked in turn → its macro is selected in the action tree under the template's name, it and the macros it runs can run with nothing marked, and one undo takes them all back
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::each_template_makes_a_macro_that_can_run_in_one_step`
- the one where Run Two Macros in a Row is picked twice → the second is Run Two Macros in a Row 2 and runs Save a Note 2 and Paste the Clipboard 2
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::a_template_picked_again_gets_free_names_and_runs_its_own_macros`
- the one where no macros exist, the templates are opened from the empty list, searched for "spreadsheet" and Enter pressed → Fill In a List Row by Row is made and shown, and the popup closes
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::an_empty_list_offers_the_templates_and_a_pick_shows_its_macro`
- the one where the templates are sorted Z to A → each section keeps its place and Type a Saved Message comes before Auto Clicker, which stands on a dark row, and a click on it makes it
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::templates_sort_inside_their_sections_and_the_pick_follows`
- the one where the palette is searched for "from a template" on Settings with the left panel closed → the pick shows the Macros page, its left panel and the templates
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_palette_opens_the_templates_with_their_panel`
- the one where a template is picked while a macro runs → nothing is added
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::a_template_is_not_added_while_a_macro_runs`
- the one where Auto Clicker is run and answered with 3 clicks, then F8 pressed → it clicks three times where the pointer is
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_auto_clicker_clicks_as_often_as_answered`
- the one where Type a Saved Message is run for Sam → the message is typed with that name
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_saved_message_is_typed_with_the_name`
- the one where Click When a Color Appears is run and the color shows at two places on the second look → the first is clicked, once
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_color_is_clicked_once_where_it_shows`
- the one where Read Text to Clipboard is run over "Total 42" → that is on the clipboard
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_text_read_goes_to_the_clipboard`
- the one where Find an Item and Click It is run and the item shows twice → each is clicked in its middle
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::each_find_of_the_item_is_clicked`
- the one where Fill In a List Row by Row is run from row 2 → rows 2 and 3 are typed, Tab between the columns and Enter after each row
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_list_is_typed_from_the_row_answered`
- the one where Click Every Cell in a Grid is run over the top two cells of Monitor 1 → each is clicked in its middle
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::every_picked_cell_is_clicked_in_its_middle`
- the one where Watch for Text, Then Act is run and the words show, answered with Yes, then no → they are clicked, then what was read is saved to a file instead
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_watched_text_is_clicked_or_saved_as_answered`
- the one where Run Two Macros in a Row is run → the note is saved and copied, then pasted
  `Test: crates/sqyre-app/src/macros/templates/tests.rs::the_chain_saves_the_note_then_pastes_it`
- the one where Add action, Hotkey, Tags and Delays are pressed in turn with an action selected → each opens its popup over the tree with the action's form still showing, Save macro saves an edited delay and leaves Delays open, and pressing Hotkey then takes Delays' place  
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::the_tree_toolbar_opens_one_popup_at_a_time_and_saves`
- the one where a trigger is chosen in the Hotkey popup and a tag typed in the Tags popup, each then closed by Esc or a press outside → the choice does not close its popup, Esc closes an open choice list before the popup, and closing either popup asks about its edit: Esc goes back to it, Discard drops it  
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::a_tree_popup_outlives_its_own_choices_and_asks_when_closed`
- the one where a command is offered while a macro runs, the library is read-only, or the draft is clean → it is disabled from every place it is offered, and dispatching it does nothing  
  `Test: crates/sqyre-app/src/tests.rs::command_enablement_table`
- the one where a macro starts running while a delete, or a rename onto a taken name, waits for its answer → Delete and Overwrite are refused and the prompt stays; once the run ends, Overwrite lands
  `Test: crates/sqyre-app/src/confirms/tests.rs::a_run_refuses_the_answer_to_a_waiting_delete_or_rename`
- the one where the palette opens with no query, then queries → commands A–Z with mutating ones out while a macro runs, jumps joining with a query, and Enter picking by the same path as a tab  
  `Test: crates/sqyre-app/src/palette/tests.rs::palette_rows_are_commands_then_jumps_a_to_z`  
  `Test: crates/sqyre-app/src/palette/tests.rs::palette_opens_filters_and_picks`  
- the one where the palette lists a short name, a longer one and one too long for the column → "— Macro" starts at one x after the first two, and only the last pushes its own
  `Test: crates/sqyre-ui/src/widgets/names.rs::what_follows_a_name_starts_at_the_column`
- the one where Delete is pressed on the selected action, then Ctrl/Cmd+Z → the delete asks first, Cancel keeps it, and undo undoes the last change  
  `Test: crates/sqyre-app/src/tests.rs::shell_shortcuts_delete_and_undo`
- the one where a declared Number variable starts with a non-number → its row is marked, the macro does not run, and saving elsewhere does not rewrite it; an empty start is allowed  
  `Test: crates/sqyre-validate/src/lib.rs::a_number_variable_start_must_be_a_number`
- the one where db.yaml holds a macro that does not load → it stays in the library and is saved back as written  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_macro_that_does_not_load_survives_a_save_as_written`
- the one where db.yaml is not a db.yaml (not YAML, a list, `programs:` a list, an unknown section, aliases, too large) → the load fails  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_db_that_is_not_a_db_does_not_load`
- the one where db.yaml holds a program that does not load beside one that does → both are kept, the broken one as written, and its name stays taken  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_program_that_does_not_load_survives_and_holds_its_name`
- the one where db.yaml is not a db.yaml → the library is empty, nothing can change it, and the file stays as written  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_library_that_did_not_load_has_no_writer_and_is_not_saved_over`

- the one where program Game is renamed Quest and undone → Game is back with its references and the hotkey tag filter "Game/raid"; redo makes it Quest again  
  `Test: crates/sqyre-persist/src/history/tests.rs::undo_and_redo_a_rename_put_back_names_references_live_filters_and_targets`
- the one where Inner and then Farm (which runs Inner and has an overlay button) are deleted and both undone → both macros, the Run Macro reference and the button are back  
  `Test: crates/sqyre-persist/src/history/tests.rs::undoing_a_delete_brings_back_the_macro_its_references_and_its_buttons`
- the one where macros are made, copied, renamed and deleted, and actions copied, moved and deleted → each step says so by name, and undoing it hands redo the same words  
  `Test: crates/sqyre-persist/src/history/tests.rs::each_step_says_what_its_commit_did`
- the one where macro Farm is made, undone and redone with a warning showing → the status line reads "Undid: added macro Farm", then "Redid: added macro Farm", and the warning again after four seconds; an error shows instead of either  
  `Test: crates/sqyre-app/src/tests.rs::the_status_line_says_what_was_undone_and_redone`
- the one where macros Farm and Bake are made, Bake is undone and each button is pointed at → the tooltips read "Undo: added macro Farm" and "Redo: added macro Bake"  
  `Test: crates/sqyre-app/src/tests.rs::the_undo_and_redo_tooltips_name_their_steps`
- the one where 102 macros are made, all undone, and one more made → 100 undo, M0 and M1 stay, nothing is left to redo  
  `Test: crates/sqyre-persist/src/history/tests.rs::each_commit_is_one_step_and_a_new_one_drops_what_was_undone`
- the one where an undo can't be saved → nothing changes and it can be undone again  
  `Test: crates/sqyre-persist/src/history/tests.rs::an_undo_that_can_not_be_saved_changes_nothing_and_stays`
- the one where any run of creates, renames (a case-only one included), deletes and edits is undone → the library is as it was, every identity and live filter included  
  `Test: crates/sqyre-persist/src/history/tests.rs::undo_inverts_every_commit_and_redo_inverts_every_undo`
- the one where a page shows → the left panel holds its lists, the middle the selected thing and the right panel its selected part, each panel-safely in any declaration order
  `Test: crates/sqyre-ui/src/test.rs::derived_places_show_panel_safely_in_any_declaration_order`
- the one where Settings shows General, Action defaults, then Permissions → each time the right panel stands whole over the middle
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::the_right_panel_is_on_show_in_every_section`
- the one where the left panel goes to its icons, then opens, and the right panel is closed → the list's details and the form go, and the saved settings reopen with the same open states
  `Test: crates/sqyre-app/src/tests.rs::side_panels_close_and_their_open_state_is_saved`
- the one where the right panel is closed and a row is selected → an action, a variable, an item, General and an action default open it, while a macro, a program, a page, a tab, Sound and Permissions leave it closed
  `Test: crates/sqyre-app/src/tests.rs::selecting_a_row_opens_the_right_panel_when_it_fills_it`
- the one where each side panel's edge is double clicked → the left panel goes to its icons and the right one to its strip, each offers to open again, and the saved settings have both closed
  `Test: crates/sqyre-app/src/tests.rs::a_double_click_on_a_side_panels_edge_closes_it`
- the one where the newest problem's text is longer than the window → it is cut short between the page tabs and Undo, and Undo and Redo stay side by side at the row's right end
  `Test: crates/sqyre-app/src/tests.rs::the_page_tabs_and_history_stand_at_the_command_rows_ends`
- the one where a page shows → the page tabs stand at the command row's left end
  `Test: crates/sqyre-app/src/tests.rs::the_page_tabs_and_history_stand_at_the_command_rows_ends`
- the one where the Macros page's views are switched at the left panel's foot → the middle shows the action tree, the variables view or the YAML Macro Builder in turn
  `Test: crates/sqyre-app/src/tests.rs::slice_page_renders_and_save_round_trips`  
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::variables_view_marks_and_gates_a_number_start`  
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::yaml_builder_applies_the_edited_document`
- the one where the action tree's bottom toolbar stands in a middle wide enough for every button, on a display whose scale is not a whole number → Add action, Record, Delays, Hotkey and Tags all show, and the row has no horizontal scrollbar; in a middle too narrow for them, the row still scrolls sideways  
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::the_tree_toolbar_has_its_buttons_in_order`
- the one where the Data Editor opens → the program list with New program in its search row is left, the selected program's entities are in the middle, each over the nine editor tabs, and the selected entity's form is right
  `Test: crates/sqyre-app/src/data/lists/tests.rs::data_editor_new_program_and_tabs_render`
- the one where the Data Editor shows a program on the Programs tab and Items is clicked at the list's foot, then the list goes to its icons and Masks is clicked → the nine editor tabs stand in one row at the list's foot alone, with Save program in the middle's, then one under the other, and each click opens its tab and leaves the list as wide as it is
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_editor_tabs_stand_in_the_lists_foot`
- the one where Game, holding three items, is selected beside General, then the items are searched for one, then a fourth is added → Programs shows 2, Items shows 3, still 3, then 4, the other entity tabs 0, and Screen Cap and Match Check have none, on the Programs tab too
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_editor_tabs_count_what_the_selected_program_has`
- the one where the ten editor tabs stand in their row → one separator stands between Programs and Items, one between Masks and Points and one between Overlay Buttons and Screen Cap, none between any other two
  `Test: crates/sqyre-app/src/data/lists/tests.rs::separators_part_the_editor_tabs_by_group`
- the one where the middle is too narrow for the nine editor tabs and the mouse wheel is turned over them → they stay on one row, and Match Check scrolls into view and can be clicked
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_editor_tabs_scroll_sideways_on_one_row`
- the one where Match Check is opened from elsewhere while it is scrolled out of view, then the mouse wheel turns the tabs back → the tabs scroll to Match Check once, then stay where the wheel put them
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_open_editor_tab_scrolls_into_view_once`
- the one where Game has items Bag and Rope and no mask, and a third is added while the items are searched for "bag" → its row reads Game on Programs, Game (2) then Game (3) on Items, and Game (0) on Masks
  `Test: crates/sqyre-app/src/data/lists/tests.rs::a_program_row_shows_how_much_of_the_tab_it_holds`
- the one where only Game has an item → with new settings Items lists Game alone; with empty programs listed it lists Quest too; with them off again a search still finds Quest, Masks keeps the selected Game, and Programs lists both
  `Test: crates/sqyre-app/src/data/lists/tests.rs::programs_with_nothing_on_the_tab_are_listed_or_not_as_the_setting_says`
- the one where Settings opens → its sections and search are left, the selected section's basic settings are centre, and its advanced settings are right
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_page_edits_live_and_saves_when_settled`
- the one where the AI Macro Builder is given a whole db.yaml → the import is refused as a whole database
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::a_whole_database_as_the_reply_is_refused_as_one`
- the one where the reply is a macro inside a code block marked yaml, marked yml or not marked → it is imported like the same macro without one
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::a_reply_in_a_code_block_imports_like_a_bare_one`
- the one where the reply is prose, is cut short, has no name, or holds an unknown action or key → nothing is imported, the problem says what is wrong, and the reply is still there
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::a_bad_reply_says_what_is_wrong_and_stays`
- the one where Ash is selected with an action and a variable selected, and another macro is then picked in the list, made by New or Duplicate, imported from AI, or repaired by saving its YAML → each time the new macro's row, action tree and variables show at once, with no action, variable or popup of Ash left
  `Test: crates/sqyre-app/src/macros/list/tests.rs::every_way_to_select_a_macro_shows_it_at_once`
- the one where Farm's variable count is selected, Bad, which does not load, is picked, and the Variables view is opened → no variable is listed and no form shows
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::picking_a_macro_that_does_not_load_leaves_the_variable_of_the_last_one`
- the one where the YAML of Ash, which does not load, is repaired, Birch is picked, which does not load either, and the question is answered with Save → Ash is saved and only Birch is selected; Cedar, which loads, does the same
  `Test: crates/sqyre-app/src/unsaved/tests.rs::saving_a_repair_goes_on_to_the_picked_macro`
- the one where a YAML or AI import is applied → a new macro lands under a free name in one save
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::yaml_builder_refuses_invalid_and_imports_new`  
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::ai_builder_generates_a_prompt_and_imports`
- the one where the YAML builder's document is renamed Farm to Barn and saved → the macro is Barn and Farm is gone, in one undo step
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::yaml_save_under_a_new_name_renames`
- the one where a macro's delay changes under its untouched YAML, and the YAML is then edited and left → the text shows the new delay; leaving asks, and only Save saves the edit  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::leaving_the_yaml_builder_asks_and_its_text_follows_the_macro`
- the one where a macro changes under its edited YAML, and Save is pressed → it asks; Overwrite saves the YAML, Reload shows the macro as it is now  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::yaml_over_a_changed_macro_asks_which_to_keep`
- the one where an action and the YAML beside it are both edited, and the YAML is saved → it asks about the action first  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::saving_yaml_asks_about_the_action_edited_beside_it`
- the one where the YAML builder opens with no macros → it holds a blank one, and Import adds it  
  `Test: crates/sqyre-app/src/unsaved/tests.rs::the_yaml_builder_offers_a_blank_macro_to_import`
- the one where a change is made and the library is reloaded → history starts empty  
  `Test: crates/sqyre-app/src/tests.rs::reload_clears_undo`
- the one where each page shows in a wide window, then in a narrow one → on Macros, Run stands once, after Settings and a line, clear of Undo, and can run the selected macro; the other pages have no Run
  `Test: crates/sqyre-app/src/tests.rs::run_stands_after_the_page_tabs_on_macros_only`
- the one where a problem is reported → the toolbar's page tabs stand Macros, Data Editor, Settings on the command row, and the status line on that row shows the newest problem
  `Test: crates/sqyre-app/src/tests.rs::toolbar_tabs_are_in_page_order_and_the_status_line_shows`
- the one where Settings shows and the status line names a problem of Farm's Image Search, then the mark or the text is clicked → the Macros page shows Farm, that action is selected, and its form is on the right
  `Test: crates/sqyre-app/src/tests.rs::the_status_line_goes_to_the_problem_it_names`
- the one where a problem of Screen Cap, of a setting, of a macro's YAML or of the AI Macro Builder's reply is gone to from another page → the tab, the setting's section or the builder it is fixed in shows
  `Test: crates/sqyre-app/src/tests.rs::going_to_a_problem_opens_the_place_it_is_fixed_at`
- the one where the brand shield at the toolbar's left end is clicked → the palette opens
  `Test: crates/sqyre-app/src/palette/tests.rs::brand_button_opens_the_palette`
- the one where the accent is gold, then blue → the shield's S and outline are gold, then blue, and the shield stays dark
  `Test: crates/sqyre-theme/src/app_icon.rs::the_shield_takes_the_accent_and_keeps_its_dark_body`
  `Test: crates/sqyre-ui/src/widgets/button.rs::the_shield_follows_the_accent`
- the one where the accent is gold, then blue → the window icon, the tray icon and the desktop icon's S and outline are gold, then blue
  `Test: crates/sqyre-ui/src/shell.rs::the_window_icon_follows_the_accent`
  `Test: crates/sqyre-app/src/tests.rs::the_tray_icon_follows_the_accent`
  `Test: crates/sqyre-theme/src/app_icon.rs::the_desktop_icon_svg_takes_the_accent`
- the one where Farm runs while macro Mine is selected, on each page in turn → the shield is named Stop Farm, Ctrl/Cmd+K opens the palette, and a click on the shield stops Farm and opens nothing
  `Test: crates/sqyre-app/src/run/tests.rs::the_shield_stops_the_macro_that_runs_from_every_page`
- the one where the action tree shows in a wide window, then in a very narrow one → its toolbar has Add action and Record at the left and Delays, Hotkey and Tags at the right, with no Paste, and stays one row with no button on another
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::the_tree_toolbar_has_its_buttons_in_order`
- the one where the Logs window is open and another page tab is clicked → the Logs window closes first, and a setting changed while another page shows still saves
  `Test: crates/sqyre-app/src/tests.rs::leaving_a_page_closes_its_logs_and_polling_keeps_running`
- the one where a search-area pick is armed on Macros and the Settings tab is clicked → the pick stays armed, its two clicks finish it while Settings shows, and nothing changes, as the asking form is gone ([fields.md](fields.md#saving))
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::capture_polling_keeps_running_on_another_page`
- the one where the AI Macro Builder tab at the left panel's foot is clicked → the middle shows the AI Macro Builder view
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::ai_builder_tab_click_shows_the_ai_view`
- the one where the Variables view's Built-ins list is read → each row reads "name — description"
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::builtin_rows_read_name_dash_description`
- the one where the Variables view shows with nothing selected, then the declared row "count: Text" is clicked → the right panel asks for a selection first, then shows count's form (its Initial value) over a draft of the declaration
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::a_declared_variables_form_shows_on_the_right`
- the one where the palette query matches General's Monitor 1 Center Square → the search area is offered as a jump beside the macros
  `Test: crates/sqyre-app/src/palette/tests.rs::palette_query_jumps_to_a_program_entity`
- the one where the Items tab shows and New Overlay Button is picked in the palette while every macro has one → it is refused, and the Overlay Buttons tab lists the overlay buttons
  `Test: crates/sqyre-app/src/palette/tests.rs::a_refused_new_from_the_palette_lists_the_tab_it_lands_on`
- the one where Game has a saved icon and the palette is queried for it → Game's jump is that icon
  `Test: crates/sqyre-app/src/data/lists/tests.rs::palette_and_ref_options_carry_the_saved_program_icon`
- the one where the palette lists a program jump → the jump is its icon, the name is not drawn, and a click picks it
  `Test: crates/sqyre-ui/src/test.rs::an_icon_only_palette_jump_is_its_icon`
- the one where the window is minimized and something arrives from outside it → Sqyre takes it without drawing, and can ask for its window back  
  `Test: crates/sqyre-ui/src/shell.rs::a_minimized_window_still_polls_the_app_and_does_what_it_asks`
- the one where Sqyre is started while it runs → the second one does not start; after the first ends, it does  
  `Test: crates/sqyre-persist/src/dirs.rs::only_one_sqyre_runs_at_a_time`
- the one where Sqyre crashes → the crash log holds the error and the last thing it did  
  `Test: crates/sqyre-ports/src/diag/tests.rs::diag_writes_only_where_and_when_asked`
- the one where Sqyre starts for the first time and Esc is pressed, then Continue → the prompt stays, then goes and never comes back; only later starts are hidden  
  `Test: crates/sqyre-app/src/startup/tests.rs::sqyre_starts_hidden_when_wanted_but_not_before_its_first_prompt`
- the one where Barn is selected and Sqyre starts again, then again with the setting off → Barn is selected, then the first macro  
  `Test: crates/sqyre-app/src/startup/tests.rs::the_macro_selected_last_is_selected_again_unless_that_is_off`
- the one where starting at login is turned on, and turning it off fails → it is set once, and the setting shows on again with the reason  
  `Test: crates/sqyre-app/src/startup/tests.rs::starting_at_login_follows_the_setting_and_a_failure_turns_it_back`
- the one where DISPLAY names an X server that is not there → it is not used  
  `Test: crates/sqyre-ui/src/shell.rs::only_an_x_server_that_answers_is_used`
- the one where the window is closed with the setting on, without a tray and with one → Sqyre ends; the window hides and the tray's Hide item is checked  
  `Test: crates/sqyre-app/src/startup/tests.rs::closing_the_window_goes_to_the_tray_only_when_wanted_and_there_is_one`
- the one where both settings are on and the icon is one the window cannot hide behind → Sqyre starts shown, and closing the window ends it  
  `Test: crates/sqyre-app/src/startup/tests.rs::a_window_never_hides_behind_an_icon_that_cannot_bring_it_back`
- the one where the tray's Hide item is clicked from shown, clicked again, hidden again and then Focus window is clicked → hidden with the check mark synced, shown with a focus request, hidden, and shown
  `Test: crates/sqyre-app/src/tests.rs::tray_hide_toggle_and_focus_drive_the_window_hidden_state`
- the one where a macro is made while the window hides in the tray → the window stays hidden  
  `Test: crates/sqyre-app/src/tests.rs::a_library_change_leaves_a_hidden_window_in_the_tray`
- the one where Quit is clicked while the window hides in the tray → a close is requested once and the window stays hidden
  `Test: crates/sqyre-app/src/tests.rs::tray_quit_requests_close_without_showing_the_window`
- the one where the window has closed on Android → Sqyre saves, and only then ends its activity and process, without waiting for a touch
  `Test: crates/sqyre-ui/src/shell.rs::the_end_of_the_window_is_told_after_the_app_is_dropped`

- the one where Farm is selected → its name stands in the middle of the shield's row; a double click makes it a field in place, Enter renames the macro, which stays selected, and Esc keeps the old name without asking
  `Test: crates/sqyre-app/src/title/tests.rs::a_macros_name_stands_in_the_middle_and_a_double_click_renames_it`
- the one where Game's item Bag is selected → the title is Game's icon › Bag's icon, neither name is drawn, Game with no saved icon is the Programs glyph, and a double click on either renames that one
  `Test: crates/sqyre-app/src/title/tests.rs::the_data_editors_title_renames_the_program_and_what_is_selected_of_it`
- the one where Bag is selected and the Programs tab, Settings, then Macros with no macro show → the title is Game's icon, then empty, then empty
  `Test: crates/sqyre-app/src/title/tests.rs::the_title_names_what_the_page_shows`
- the one where a name of the title is double clicked in Match Check, on General, or while a macro runs → it stays text
  `Test: crates/sqyre-app/src/title/tests.rs::a_name_that_is_kept_is_no_field_in_the_title`
- the one where a name is half typed in the title and the other name, or another page, is asked for → the unsaved name is asked about first; Save renames and goes on, Discard keeps the old name
  `Test: crates/sqyre-app/src/title/tests.rs::a_name_half_typed_in_the_title_is_asked_about`
- the one where Farm is renamed Barn in the title while Barn exists → it asks as every rename onto a taken name does, and Overwrite closes the field
  `Test: crates/sqyre-app/src/title/tests.rs::a_taken_name_typed_in_the_title_asks_first`
- the one where a very long item of Game is selected in a narrow window with Sqyre's own window buttons → Game stays whole, the item is cut short, and neither the names nor the field reach the shield or the buttons
  `Test: crates/sqyre-app/src/title/tests.rs::long_names_stay_between_the_shield_and_the_windows_buttons`

## Out of scope

- Closing the window to the tray and starting minimized (the settings exist but are unwired)
- Runtime Prompt questions (see [waiting-actions.md](../runtime/waiting-actions.md))
- When preferences are saved (see [settings-preferences.md](settings-preferences.md))
