# Lists: one list for every list

## Story

Every list in Sqyre, flat or grouped, is the one list, and every grouped list and the action tree are one tree view, so ordering, filtering, grouping, selection, keys, row menus and empty states behave the same everywhere.

## Rules

### Rows

- A row shows a label and, optionally, a leading icon or thumbnail, trailing text (a hotkey, a count), a problem mark after it ([layout.md](layout.md)) and a tooltip. Searching or sorting the list keeps its marks. A macro's row and its action tree know the same saved problems, errors and unknown variables alike, whichever macro is selected, and what the open form's unsaved edits bring. A label that does not fit is cut short ([surfaces.md](surfaces.md)), its count after it staying whole.
- Rows are light and dark in turn ([layout.md](layout.md#form-alignment)), in pickers, menus of suggestions and the action tree too. Sorting, filtering, and opening or closing a row or group keeps the turn over the rows left, whatever their level.
- **A problem is marked from the list to its field.** Every list, tree and form on show marks it: its field; its action's or entity's row, or the outermost closed row that hides that one; and the macro's or program's list row, selected or not, or the outermost closed group around that. An open row or group that only holds the marked one has no mark for it. A macro in several groups of a submenu is marked in the first that shows it, and the whole macro list marks each macro's row. An item's cell has no mark. A form marks what is wrong with its action as it is saved, or as the edits not saved yet have it. The status line sums up every problem all the same ([shell.md](shell.md)). A click on the mark goes to the actual problem ([layout.md](layout.md)).
- A program shown as its icon is that program's saved icon, or the Programs glyph when it has none: its icon on the left bar, a picker and its closed button, a search suggestion, the title and a palette jump. Its name is its accessible name and its tooltip. In the program list the name stands beside the icon. A row for a window or a reference into a program shows that window's or program's icon beside its name. A row for an overlay button shows the button itself, drawn as it looks on screen and shrunk to the icon size, beside its name. A row for a point or a search area shows a small picture of its monitor with the place on it, a dot for a point and a box for an area, and nothing when its place is not known, beside its name. An icon keeps its own proportions. The label stays the row's click.
- The Data Editor's items show as a grid of icon cells instead of rows. Its tooltip names the item and shows its icon variants, as any tooltip shows images. A cell selects, and opens its row menu, as a row does. The icon variants in an item's form are such a grid too, as tall as its cells, each cell showing its own image.
- A row or picker option for something with saved images (a program, an item, an icon variant) shows them in its tooltip, each with its size in pixels and as large as a preview of it may be ([layout.md](layout.md)). One without has no such tooltip. A program, item or icon variant that shows only as its icon has its name in that tooltip too.
- Whatever names a point or a search area pictures it in its tooltip ([data-editor-forms.md](data-editor-forms.md#previews-of-places)): a row, a picker and its options, a field's box, an action in the tree, an atlas member, a Prompt's answer and a palette jump.
- A cell of any icon grid shows only its item's icon, at its own proportions, or the Sqyre shield when the item has none, in the accent colour as the toolbar's shield is ([shell.md](shell.md)); it never draws the item's name, which is its accessible name.
- An item with several icon variants shows each in turn, one a second, wherever its icon shows in a grid; the cell never changes size.
- A row may have a row menu of its commands ([shell.md](shell.md)); a destructive one asks first ([surfaces.md](surfaces.md)).
- The macro list the magnifier opens is flat: every macro once, in the list's order, those that do not load among them, with no groups and no Favorites part. The groups, with their hotkey buttons, are in the submenus of the left bar's icons, and the favorites have icons of their own there ([layout.md](layout.md)).
- A macro's row menu has Rename, Favorite and its hotkey's switch side by side, then Duplicate and Delete. Favorite gives the macro an icon of its own on the left bar; the entry then reads Unfavorite. Disable hotkey keeps the macro's hotkey set but off ([global-keys.md](../runtime/global-keys.md)); the entry then reads Enable hotkey, and it is off for a macro with no hotkey. An entry whose switch is on has a frame and the accent's colour, as a group's hotkey button has. Both are saved in the macro, each as one undo step, and leave unsaved settings of the macro unsaved.
- **Disable.** Wherever a row can be disabled (list rows, atlas members, actions), Disable keeps it in place, shows it disabled, and skips it wherever it would be used; its menu entry becomes **Enable**, which puts it back.
- A cell may be outlined by what it is (Image Search items: included ones in the run-start colour, excluded ones in the run-stop colour).

### Order

- Reversing a list reverses its groups too; a trailing group (the macro list's Untagged) stays at the end, and the selected row stays selected and in view.
- **Every search sorts its list**, but for the action tree's, whose order is the one it runs in ([action-tree.md](action-tree.md#search)). The magnifier inside a search field opens a small menu of the orders its list has, the current one marked, and its tooltip names that order. A pick, by a click or with ↓ and Enter, closes the menu and sorts at once; Esc or a click elsewhere closes only the menu.
- A list in name order offers A to Z and Z to A. So does the command palette.
- The Data Editor's items sort by name either way, by size either way, or by tags. Items that tie are in name order, whatever their case.
- A list with an order of its own starts in it and offers A to Z and Z to A besides: an action log (in log order), the settings' sections, the window picker, Add Action and every other picker. One in sections sorts inside each and keeps the sections where they are.
- The macros' and the items' orders are saved, and are the same choices that Settings has; any other order lasts for the session.
- A list with no search keeps its own order: Image Search targets (in search order), runtime variables and the hotkey chooser.

### Filter

- A list that can grow past a screenful has one search row at its top: one bordered search field — the magnifier that sorts inside it at the left, clear inside it at the right in an always-reserved slot, so the field never resizes, and New, where the list has one, last at its right end — and the list's other actions (refresh) after it, or under it in a narrow panel ([layout.md](layout.md)). The row is always there.
- A filter matches its query, trimmed, as a case-folding subsequence of each row's label and keywords (names, tags). The command palette is filtered the same way, and ranks none of its matches above another. Only the search for an emoji differs: among so many names it finds those that have every word typed ([fields.md](fields.md)).
- A filter opens the groups and the collapsed Advanced group that hold a match, hides groups left with nothing, and shows every row of a group whose title matches. A search of the macro list finds a macro by its name and by its tags, the tags above them included.
- Typing in a list's search opens suggestions under it: the names in the whole list that match, each once. Picking one puts the whole name in the search. Nothing is suggested while the search is empty, holds a whole name, or does not have the keyboard, nor in the palette or a picker, which are searches themselves. The settings search suggests the names of sections, settings and action types, a log's search its lines. A suggestion for a program or an item is that one's icon, with its name in the tooltip.
- Every picker is one popup from its field's value, or from a number's switch to a variable or a colour's button ([fields.md](fields.md)): a search, which has the keyboard and is empty each time it opens, over the options it finds, the current value marked. ↑ / ↓ move the highlight in the order shown, from the current value or otherwise the first found; Enter or a click picks and closes it; Esc closes it. A picker of several is a grid that stays open; the variables a picker of items, points or search areas has below them ([fields.md](fields.md)) are found by the same search and sorted among themselves. A picker of programs, items or icon variants is a grid of icon cells, each named in its tooltip; a pick of one closes it. A menu of commands has no search.
- **A picker's + makes what is not there yet.** The picker of an item, mask, atlas, macro or program has a **+** at its top right, inside the search field. It makes a blank one, named after what is typed in the search, or as New names one when nothing is, and puts it in the field; the picker closes, and one of several stays open with the new one picked. The form stays, its unsaved edits as they were, and making it is one undo step of its own. The name is made unique, checked and refused as New's is.
- The picker of a point or a search area has the **+** too, but closes and picks a new one on the screen ([recording-input.md](recording-input.md)). A key's picker has the record circle in its place ([fields.md](fields.md)). Keys, colours, fixed choices, windows, monitors and variables are not made in a picker, and neither is anything while a run's Prompt asks.
- What a picker makes in a program goes in the one typed before the name (`Game~Rope`), else the one the field already names, else the one its form is about: in the Data Editor the program selected, in Navigate and Select the action's Program, for any other action the program that one of the macro's tags names; else the only program there is. The **+** names the program in its tooltip. When none can be told, it is disabled and says to type one first. It is disabled as New is, too, while a macro runs or the library cannot be saved.
- An empty list says what it would hold ("No macros yet"); a filter that matches nothing says so ("No match for …").

### Groups

- Rows may sit in groups by path (`Farm/Wheat`, a program), nested as the path nests, each group header showing its count in a bubble ([layout.md](layout.md)). It has no arrow: a click anywhere in its row, its icons and name included, opens and closes the group. The header of a submenu's own group opens and closes nothing. In the macro list a button at the right end of the row, however long the name, switches the group's hotkeys ([global-keys.md](../runtime/global-keys.md)); a group with none to switch has no such button. Open and closed groups last for the session; they are not saved. A group header leads with the saved icons of the programs whose name or tags are that group, when they have them. With compact headers on, such a header shows its icons and count, and its name as its tip. The header of a submenu's own group shows its name without the icons ([layout.md](layout.md)).
- A list may gather rows that have no group into a trailing named group (the macro list's Untagged).

### Nesting

- Each level stands in from the one holding it. In the macro list each open group also has a block behind it: a faint tint of the accent behind its header and every row it holds, from its own indent to the panel's edge, over the rows' light and dark. A group inside another has its block on the other's, so each level is a step stronger, and blocks that follow each other stand a little apart. A closed group has none of its own.
- In the action tree each open row that holds others has a guide: a line down from its arrow that branches to each row directly inside it and ends at the last one, or at its Else ([action-tree.md](action-tree.md)). A closed or empty one has none.
- A guide is in its row's colour, the action type's ([action-tree.md](action-tree.md)), bright enough to read on the panel. Each branch is in the colour of the row it reaches. The guide the selected row hangs from is brighter and thicker.

### Selection and keys

- Dragging a list with the mouse or a finger scrolls it ([layout.md](layout.md)) and selects nothing; a click or a tap selects.
- The macro list, the program list and the settings sections keep the one selected row. A list of a macro's actions or variables, a program's entities or items, an item's icon variants, and Action defaults' types may have none: a click or a tap on empty space of that list, tree or grid unselects, and the form of what was selected goes. A click on its form, the toolbar or any other control keeps the selection. A selection made from outside the list (a command, the palette, navigation) scrolls it into view once.
- Wherever something opens and closes, a group of a list, an action or its Else in the action tree, a section of the Logs window, a form's Advanced group, ← closes it and → opens it while its header has the keyboard or, in the action tree, while it is the one row selected. They do nothing else there.
- ↑ / ↓ move the selection in the order shown, wrapping from the last row to the first and back and skipping rows in closed groups; with no shown row selected, ↓ goes to the first and ↑ to the last. Enter opens the selected row. In a grid ↑ / ↓ move by a row, staying in the column and wrapping within it, through every section of a grid that has them (a row across the whole grid is in every column), and ← / → move to the item before or after, wrapping at the ends. Every suggestion list (variable autocomplete, the builders' suggestions, tag, item and search suggestions, pickers) wraps the same way.
- A double click on a row that can be renamed, or Rename in its menu, starts that rename ([entities.md](entities.md#names)). A macro takes it on its icon on the left bar and on its row in a submenu, where the first click picks it and leaves the submenu open. A program takes it on its icon. Renaming a macro opens the list with its row, or leaves open the submenu it was picked in. A macro's row becomes a text field with the whole name selected. While it stands it has the keyboard: the arrows, Delete and the clipboard's keys act on its text, not on the list or the action tree. Enter saves the name, Esc and its Cancel button put the row back, and so does leaving it with nothing typed. A macro listed in several groups has the field in the first. Where the macro cannot be renamed no field opens. Any other kind shows its form and puts the keyboard in its name field, all of the name selected. The header of a tag's group in a submenu is renamed the same way, by a double click or Rename in its menu: it becomes a field for the last segment of the tag ([entities.md](entities.md#names)), and its submenu stays open under the new name. Untagged, and the group of a program whose name is fixed, have no Rename.

## Examples

### Rows

- the one where a focused row is right-clicked, or Shift+F10 is pressed on it → its menu offers only its kind's commands, and picking one runs it
  `Test: crates/sqyre-ui/src/widgets/list.rs::row_menu_offers_only_the_kinds_row_commands`
- the one where Wheat and farm potions of three macros tagged Crops become favorites, then the list is searched for potions → both lead the left bar, over Crops (3), and the search leaves the bar as it is  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::favorites_lead_the_list`
- the one where a macro with no hotkey is right-clicked, Favorite is picked, and it is right-clicked again → Rename, Favorite and Disable hotkey stand on one line over Duplicate and Delete, then the star reads Unfavorite  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_macros_menu_has_its_switches_beside_rename`
- the one where a macro has an unsaved delay, is made a favorite, and the delay is saved → the favorite is saved alone, then both are  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_macros_menu_switches_it_and_keeps_its_unsaved_settings`
  `Test: crates/sqyre-ui/src/test.rs::row_menu_opens_on_secondary_click_and_picks_a_command`
- the one where a picker's three options are sorted Z to A, then searched → the rows shown stay light and dark in turn, inside the popup  
  `Test: crates/sqyre-ui/src/test.rs::a_pickers_rows_stay_striped_when_sorted_and_searched`
- the one where a group's submenu is open, a nested action tree's Else is closed, then the macro list is searched → the rows shown stay light and dark in turn, whatever their level  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_rows_are_striped_as_they_show`
- the one where Farm and one of its actions each have a problem → the action's row has the one and Farm's list row both, each tooltip saying its reasons
  `Test: crates/sqyre-app/src/tests.rs::a_problem_marks_its_row_and_its_macros`
- the one where Farm is selected and its Image Search has no items → Farm's list row, the action's row and the Items field are marked, and the field no longer once items are picked, saved or not
  `Test: crates/sqyre-app/src/tests.rs::a_click_on_a_rows_mark_goes_to_the_marked_field`
- the one where a Wait inside an Image Search has a problem and the Image Search's row is closed → that row is marked, and no longer once it is open again
  `Test: crates/sqyre-app/src/tests.rs::a_closed_tree_row_is_marked_for_what_it_hides`
- the one where a closed Image Search is marked for a Wait inside it, and that mark is clicked → the Image Search opens, the Wait is selected, and its form shows
  `Test: crates/sqyre-app/src/tests.rs::clicking_a_problem_mark_goes_to_the_problem_it_hides`
- the one where Barley, in Crops and in Farm/Fields, and Wheat, in Farm/Fields, each have a problem, and Farm's submenu is open → each is marked once; with Fields closed, it is marked for Wheat; the whole list marks each macro's own row
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_problem_marks_one_row_of_the_macro_list`
- the one where Farm cannot run because its Image Search has no search area and a Mouse Move under another action's Else has no point → each of the two rows is marked with its own reason and no other open row is, while the Else row or any row above, when closed, has the reasons below it; with that Else hidden, the action that hides it is marked instead
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::each_action_that_keeps_its_macro_from_running_is_marked_where_it_shows`
  `Test: crates/sqyre-validate/src/lib.rs::action_findings_name_every_failing_action`
- the one where an action with an Else has a problem of its own → its row is marked and its Else row is not
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::an_else_row_does_not_take_its_own_actions_problem`
- the one where a Set names a variable the macro does not know → its field and its row in the tree both warn
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::unknown_variable_warnings_show_on_the_field_and_never_block_save`
- the one where Barn's saved action names an unknown variable → Barn's list row warns, whichever macro is selected and view shows, and so does the action's row in the tree, also after the warnings are dismissed, until a save fixes the action; while Barn's action is edited, its row warns before the save too
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_macro_is_marked_with_its_unknown_variables`
- the one where a new macro is saved → only it is checked, and what was found in the others stands
  `Test: crates/sqyre-persist/src/history/tests.rs::a_commit_checks_only_the_macros_it_changed`
- the one where an action of Farm has a problem, and Barn then Farm is selected while the settings cannot be saved → the action's row is marked again
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::problem_marks_are_back_with_their_macro_when_settings_cannot_be_saved`
- the one where saving point Close fails, and the points are then searched for "close" → its row is still marked, and its program's is too, also when a search leaves Close out
  `Test: crates/sqyre-app/src/data/lists/tests.rs::searching_a_list_keeps_the_problem_marks_of_its_rows`
- the one where Game has a saved icon → its program list row is that icon, and clicking it still selects Game
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_saved_program_icon_reaches_the_program_list_row`
  `Test: crates/sqyre-ui/src/view.rs::program_icons_answer_by_name_key_and_freshen`
- the one where a program row has an icon → it paints the icon with the name beside it, and a click on it still selects it
  `Test: crates/sqyre-ui/src/test.rs::a_program_row_shows_its_name_and_keeps_its_click`
  `Test: crates/sqyre-ui/src/widgets/list.rs::a_row_with_an_icon_is_wider_than_the_same_label_plain`
- the one where a program has no saved icon → its list row leads with the Programs glyph and its picker is that glyph alone
  `Test: crates/sqyre-ui/src/test.rs::a_program_without_an_icon_is_the_programs_glyph`
  `Test: crates/sqyre-ui/src/test.rs::a_program_picker_without_an_icon_is_the_programs_glyph`
- the one where a program option has a saved icon and no images → its picker cell is that icon, not the Programs glyph
  `Test: crates/sqyre-ui/src/test.rs::a_picker_grid_falls_back_to_the_saved_icon`
- the one where Game has overlay button Farm and mask Round → Farm's row leads with Farm drawn as the overlay draws it, at the icon size, its rounded corners clear and its border in its colour, and Round's row leads with nothing
  `Test: crates/sqyre-app/src/data/lists/tests.rs::an_overlay_buttons_row_leads_with_its_face`
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::a_button_icon_is_its_face_at_the_side_asked`
- the one where Game has point Spot and search area Zone on a 1920×1080 monitor, and Gone is not known → Spot's and Zone's rows lead with their monitor, Zone boxed inside its row, and Gone's row with nothing
  `Test: crates/sqyre-ui/src/test.rs::a_places_row_leads_with_a_picture_of_it`

- the one where search area Inv has an image and search area Bare has none → hovering Inv's row shows the image with its size, hovering Bare's shows its place on the screen, and only Inv's picker option has an image
  `Test: crates/sqyre-app/src/data/images/tests.rs::a_saved_image_shows_in_the_tooltip_of_its_row_and_option`
- the one where point Close's row, then atlas members Close and Tiny are hovered → each shows its place, and Close's jump in the palette has it too
  `Test: crates/sqyre-app/src/data/images/tests.rs::points_and_atlas_members_show_their_place_in_a_tooltip`
- the one where Bag has icon variants and Rope has none → the item grid holds a cell named for each, and clicking a cell selects its item
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_item_grid_shows_every_item_and_selects_by_click`
- the one where an item has no icon → its cell draws an image and no text
  `Test: crates/sqyre-ui/src/widgets/icon_grid.rs::a_cell_without_an_icon_draws_the_shield_and_no_text`
- the one where an item has three icon variants → its cell shows each in turn, one a second, then the first again; an item with one keeps it
  `Test: crates/sqyre-ui/src/widgets/icon_grid.rs::variants_take_turns_each_second`

### Order

- the one where a grouped macro list is reversed with a macro selected → the named groups reverse their order, the trailing Untagged group stays at the end, and the selection stays on the same macro
  `Test: crates/sqyre-app/src/macros/list/tests.rs::grouped_reversal_keeps_the_trailing_group_and_the_selection`
- the one where Game's items Zebra, apple and Mango are one cell each, without tags → by size or by tags they show as apple, Mango, Zebra
  `Test: crates/sqyre-app/src/data/lists/tests.rs::items_that_tie_in_the_chosen_order_are_in_name_order_whatever_their_case`
- the one where runtime variables zeta, alpha, mid are published in that order → the Runtime list shows them in that order, not A–Z; Add Action likewise starts with its types in table order
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::runtime_variables_keep_their_snapshot_order`  
  `Test: crates/sqyre-domain/src/action/meta.rs::table_is_every_type_in_order`
- the one where macros sharing a chord queue Farm, Fish, Mine and Farm again → the chooser groups are Farm and Mine together on press and Fish on its own on release, each name once, in queue order
  `Test: crates/sqyre-bridges/src/pending/tests.rs::macros_sharing_a_chord_and_trigger_are_one_group`

- the one where the magnifier of a list's search is clicked → a menu offers A to Z, marked, and Z to A; picking Z to A closes it, reverses the list and is still chosen after a restart, the field keeping its size
  `Test: crates/sqyre-ui/src/test.rs::a_search_sorts_from_its_magnifier`
- the one where a list's sort menu is opened and picked from with the keyboard alone → Enter on the magnifier opens it, ↓ and Enter pick
  `Test: crates/sqyre-ui/src/test.rs::a_sort_is_picked_by_keyboard`
- the one where a picker of Farm, Barn and Field is sorted A to Z → the picker stays open and lists Barn, Farm, Field; ↓ and Enter pick Farm, and opened again it is still A to Z; Esc over its sort menu closes only the menu
  `Test: crates/sqyre-ui/src/test.rs::a_picker_sorts_and_its_keys_follow`
- the one where Add Action is sorted Z to A → each category keeps its place and its types run Z to A
  `Test: crates/sqyre-ui/src/test.rs::action_types_sort_inside_their_categories`
- the one where the Data Editor's items are sorted by larger footprint from the search → the items follow, the choice is saved, and choosing Tags in Settings shows as the list's order
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_items_sort_every_way_and_share_the_settings_choice`
- the one where Settings sets the macro list's order to Z to A → the list follows and stays so
  `Test: crates/sqyre-app/src/macros/list/tests.rs::the_macro_list_follows_the_order_chosen_in_settings`
- the one where a log's search sorts A to Z → each attempt keeps its place, its lines run A to Z, and the log's own order puts them back
  `Test: crates/sqyre-app/src/logs/tests.rs::a_log_sorts_inside_each_attempt`
- the one where the settings are sorted Z to A → the sections run Z to A, and the settings' own order puts General first again
  `Test: crates/sqyre-app/src/settings/tests.rs::the_settings_sections_sort`
- the one where the palette is sorted Z to A → its matches run Z to A and Enter picks the first shown
  `Test: crates/sqyre-app/src/palette/tests.rs::the_palette_sorts_and_picks_in_that_order`

### Filter

- the one where a filter query is typed in another case, spaces around it → rows whose label or keywords hold it as a case-folding subsequence stay; the command palette's matches list A–Z the same way
  `Test: crates/sqyre-ui/src/widgets/list.rs::filter_matches_casefolded_subsequence_trimmed`
  `Test: crates/sqyre-app/src/palette/tests.rs::palette_rows_are_commands_then_jumps_a_to_z`
- the one where no macros exist, then a filter matches none of them → the list says "No macros yet", then 'No match for "farm"'
  `Test: crates/sqyre-app/src/tests.rs::empty_and_no_match_states_say_so`
- the one where "f" is typed in the search of a list with Barn, Farm and Field → Farm and Field are suggested; ↓ and Enter put Field in the search and the suggestions go; a click picks one too, and Esc clears the search
  `Test: crates/sqyre-ui/src/test.rs::a_search_suggests_the_lists_names`
- the one where a suggestion is pressed and held for half a second before it is let go → the suggestions stay until then, and it is picked
  `Test: crates/sqyre-ui/src/test.rs::a_suggestion_held_down_is_picked_when_let_go`
- the one where twenty names are suggested for "f" and the suggestions' scrollbar is clicked → nothing is picked, they stay, and the search keeps the keyboard
  `Test: crates/sqyre-ui/src/test.rs::a_click_beside_the_suggestions_keeps_the_keyboard_in_the_box`
- the one where the macros, programs, a program's points, the settings and a log are searched → each suggests its own names, whatever it is filtered to
  `Test: crates/sqyre-app/src/data/lists/tests.rs::each_search_suggests_the_names_of_its_whole_list`
- the one where any picker is opened, "f" typed, and ↓ and Enter pressed → its search has the keyboard, only Farm and Field stay, and the highlighted one is picked; the picker closes, a grid stays until Esc, and opened again it finds everything
  `Test: crates/sqyre-ui/src/test.rs::every_picker_is_searched_and_picked_from_by_keyboard`
- the one where a picker of Barn, Farm and Field shows each as its icon → the closed button and the open cells keep those names and draw none of them, and a click on Farm picks it and closes the picker
  `Test: crates/sqyre-ui/src/test.rs::an_icon_picker_is_a_grid_and_draws_no_names`
- the one where an Image Search's Search area picker is opened and its **+** clicked → the button is right of the search and not in the form, the picker closes, and the pick on the screen starts
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::a_places_picker_adds_one_from_the_screen_at_its_top_right`
- the one where Rope is typed in an Image Search's Items picker, the macro is tagged Game, and **+** is clicked → item Rope is in Game and picked in the field, the picker stays open, the form's unsaved Blur is still there, and Undo takes only Rope away
  `Test: crates/sqyre-app/src/making/tests.rs::a_pickers_plus_makes_an_item_and_picks_it`
- the one where a Run Macro's Macro picker's **+** is clicked with nothing typed, then again with "New Macro" typed → New Macro, then New Macro 2, is in the field, and the picker closed
  `Test: crates/sqyre-app/src/making/tests.rs::a_pickers_plus_names_what_it_makes_as_new_does`
- the one where two programs stand and nothing tells which a new item goes in → the **+** is disabled and says why; with `Game~Rope` typed it makes Rope in Game, with `Nope~Rope` it says there is no program Nope
  `Test: crates/sqyre-app/src/making/tests.rs::a_plus_that_cannot_tell_the_program_says_so`
- the one where Navigate and Select has Program Game → its Atlas picker's **+** makes the atlas in Game, and with a program that does not exist it is disabled
  `Test: crates/sqyre-app/src/making/tests.rs::an_atlas_is_made_in_the_actions_program`
- the one where an item's Mask picker's **+** is clicked with "Ring" typed → mask Ring is in the item's program and in the field, and the item's form still shows
  `Test: crates/sqyre-app/src/making/tests.rs::a_mask_is_made_from_an_items_form`
- the one where an overlay button's Macro picker's **+** is clicked with "Bake" typed → macro Bake exists and the button is of it, as if it were picked
  `Test: crates/sqyre-app/src/making/tests.rs::an_overlay_buttons_macro_is_made_from_its_form`
- the one where a picker is open while a macro runs → its **+** is disabled and says why, and nothing is made
  `Test: crates/sqyre-app/src/making/tests.rs::nothing_is_made_while_a_macro_runs`
- the one where the typed name cannot be saved → nothing is made, the field keeps its value, and the reason is reported
  `Test: crates/sqyre-app/src/making/tests.rs::a_name_that_cannot_be_saved_is_reported`
- the one where a picker whose field holds Barn is opened and ↓, Enter pressed → Farm, the next, is picked
  `Test: crates/sqyre-ui/src/test.rs::a_picker_starts_at_its_value`
- the one where a macro's Hotkey trigger is picked by typing "rel" → Release
  `Test: crates/sqyre-ui/src/test.rs::a_fields_choices_are_searched_too`
- the one where a Run Macro's Macro picker is opened, "brn" typed and Enter pressed → a popup over the form lists the macros, Barn alone is left, and it is written into the field
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_macro_is_picked_from_a_searchable_popup`
- the one where a search row holds a query → its Clear button empties the query
  `Test: crates/sqyre-ui/src/test.rs::a_search_sorts_from_its_magnifier`
- the one where the whole list has Wheat, a favorite with two tags, barley with one, Solo with none and Mad, which does not load → each is there once, by name, with no group, and reversed they are the other way round
  `Test: crates/sqyre-app/src/macros/list/tests.rs::the_whole_list_has_each_macro_once_and_no_groups`
- the one where the macro list is searched for "rye", "winter", "FARM", "solo" and "zzz", with Barley tagged Farm, Rye tagged Farm/Winter and Solo untagged → Rye, Rye, Barley and Rye, Solo, and nothing
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_search_finds_macros_by_name_and_by_tag`
- the one where the settings search is given "advanced" → sections holding advanced settings stay (Sound and Permissions go), General stands selected, and its Worker threads knob shows in the right panel once that is opened
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_search_for_advanced_finds_sections_holding_advanced_knobs`

### Groups

- the one where macros are tagged Farm/Wheat → nested group headers show their counts, and collapsing a group hides its subtree for the session
  `Test: crates/sqyre-app/src/macros/list/tests.rs::macro_list_groups_by_tag_path_and_collapses`
- the one where macros have no tag → they gather in a trailing Untagged group at the end of the list
  `Test: crates/sqyre-app/src/macros/list/tests.rs::macro_list_groups_by_tag_path_and_collapses`
- the one where a group is collapsed and the app is reopened over the same data → the group is expanded again, its open state never saved
  `Test: crates/sqyre-app/src/macros/list/tests.rs::collapsed_groups_are_not_saved`
- the one where Game is bound with a saved icon and tagged Farm, and macros are tagged Game, Game/raid and Farm → the Game and Farm group headers lead with Game's icon, and raid's header carries none
  `Test: crates/sqyre-app/src/macros/list/tests.rs::macro_list_group_headers_carry_their_programs_icon`
- the one where headers are compact and only Game has an icon → Game's header is its icon and count, and Longish's keeps its name
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_compact_header_shows_its_icon_and_count_and_keeps_its_name`
- the one where a group led by its program's icon has the button at its row's right end clicked, then its icon, its name and its row beside them → its hotkeys are switched on while it stays open, then it closes, opens and closes
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_headers_switch_is_at_its_rows_end_and_the_rest_closes_it`
- the one where a group's name is too long for the panel, and its hotkey button, then its name are clicked → the button is at the row's end and switches its hotkeys, and the name closes the group  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_group_with_a_long_name_keeps_its_switch_and_closes`

### Nesting

- the one where a loop holds a search with two actions inside and then a third action → the loop's guide branches to the search and the third action, the search's to its two, and selecting one of those two brightens the search's guide alone
  `Test: crates/sqyre-ui/src/widgets/tree.rs::a_guide_branches_to_the_rows_directly_inside`
- the one where a loop holds a search → the line down from the loop is in the loop's colour, and its branch to the search in the search's
  `Test: crates/sqyre-ui/src/widgets/tree.rs::a_branch_is_in_the_colour_of_the_row_it_reaches`
- the one where that search is closed → its guide goes and the loop's still reaches the third action
  `Test: crates/sqyre-ui/src/widgets/tree.rs::a_closed_row_has_no_guide`
- the one where Farm, in its submenu, holds Barley and the group Grain, which holds Rye → one block is behind Farm, Barley, Grain and Rye, and one further in behind Grain and Rye; with Grain closed, its own is gone
  `Test: crates/sqyre-app/src/macros/list/tests.rs::an_open_group_has_a_block_behind_all_it_holds`
- the one where groups are nested three deep, with any accent → each block stands apart from what is under it, and the rows' text reads on it
  `Test: crates/sqyre-theme/src/palette.rs::group_blocks_stand_apart_and_read`

### Selection and keys

- the one where Farm is selected and empty space of the macro list is clicked → Farm stays selected
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_click_on_empty_space_of_the_macro_list_keeps_the_selection`
- the one where a declared variable is selected and empty space of its list is clicked → none is selected, and the right panel asks for one
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::a_click_on_empty_space_unselects_the_variable`
- the one where Game's item Bag is selected and empty space of the item grid is clicked → none is selected, and Game stays
  `Test: crates/sqyre-app/src/data/lists/tests.rs::a_click_on_empty_space_unselects_the_item`
- the one where Barn's icon on the left bar is double-clicked, "Silo" typed and Enter pressed → Barn is selected, its row in the list is a field with the keyboard, and the row then reads Silo; a double click on Untagged opens no field
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_double_click_on_its_icon_renames_a_macro_in_its_row`
- the one where Bag's cell is double-clicked, "Sack" typed and Enter pressed → Bag is selected, its name field has the keyboard with all of the name selected, and the item is then Sack
  `Test: crates/sqyre-app/src/data/entities/tests.rs::a_double_click_renames_an_item_in_its_form`
- the one where Wheat is double-clicked in Farm's submenu, "Rye" typed and Enter pressed → Wheat is selected, its row there is a field, and it then reads Rye, with the submenu still open  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_double_click_renames_a_macro_in_its_tags_submenu`
- the one where Farm's header is double-clicked in its submenu and "Field" entered, then Rename is picked in the menu of Grain in it and "Corn" entered → each header is a field for its own segment, the submenu stays open, every macro's tags and the chosen hotkey tags follow, and two undos take both back  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_tag_is_renamed_at_its_header`
- the one where Rename is picked in Barn's menu and a name typed, then Esc or Cancel rename pressed → Barn keeps its name and nothing is asked
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_rename_from_the_menu_is_cancelled_by_esc_and_by_its_button`
- the one where the arrows, Delete, Cut and Paste are pressed in the field with an action selected → the selections stay, the action is not cut or deleted, and the text is pasted into the name
  `Test: crates/sqyre-app/src/macros/list/tests.rs::the_keys_of_a_row_being_renamed_are_its_own`
- the one where a macro runs and Rename is asked for → no field opens
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_running_macro_keeps_rows_from_being_renamed`
- the one where Farm is tagged Alpha/One and Alpha/Two, and renamed in Alpha's submenu → one field shows
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_macro_in_two_groups_has_one_name_field`
- the one where a long macro list is dragged up with a finger, then with the mouse, and a row is tapped → the list follows with the selection unchanged, and the tap selects its row
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_drag_scrolls_the_macro_list`
- the one where Deep's header, in Farm's submenu, has the keyboard and ← ← → are pressed → Deep closes, stays closed, then opens, its hotkeys untouched and its header still holding the keyboard
  `Test: crates/sqyre-app/src/macros/list/tests.rs::left_and_right_close_and_open_the_focused_group`
- the one where Find's Else, its action, then a row with nothing inside is selected and ← and → are pressed → the Else closes and opens, Find does with its Else, the last does nothing, and the selection never moves
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::left_and_right_close_and_open_the_selected_row`
- the one where a Logs section's header has the keyboard, then a form's Advanced, and ← and → are pressed → each closes and opens
  `Test: crates/sqyre-app/src/logs/tests.rs::logs_window_sections_finds_and_clear`, `crates/sqyre-ui/src/test.rs::left_and_right_close_and_open_the_advanced_group`
- the one where the only macro in Untagged does not load → Untagged's header has no hotkey button
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_header_with_no_hotkeys_to_switch_has_no_switch`
- the one where Barley is focused with Wheat selected, and Enter is pressed → Barley opens
  `Test: crates/sqyre-app/src/macros/list/tests.rs::list_arrows_wrap_and_enter_opens_the_focused_row`
- the one where Barley holds focus in Farm's submenu and ↓ ↓ ↓ ↑ are pressed → the selection steps Wheat (skipping the subgroup header), Solo (skipping the next one), wraps to Barley, then wraps back up to Solo
  `Test: crates/sqyre-app/src/macros/list/tests.rs::list_arrows_wrap_and_enter_opens_the_focused_row`
- the one where the settings search hides the selected section, and ↓ or ↑ is pressed on a shown one → ↓ selects the first section shown and ↑ the last
  `Test: crates/sqyre-app/src/settings/tests.rs::arrows_start_at_the_ends_when_the_search_hides_the_section`
- the one where seven items stand three to a grid row and ↓, ↑, → and ← are pressed → ↓ and ↑ stay in the column and wrap within it, → from the last item reaches the first, and ← goes back
  `Test: crates/sqyre-ui/src/widgets/icon_grid.rs::grid_keys_stay_in_the_column_and_wrap`
- the one where an Items picker has three items on a row above two variables, and →, ↓, ↓, ↓ are pressed → the highlight goes to the second item, each variable in turn, and round to the first item; Enter on a variable picks it, "co" finds only `{count}`, Z to A turns each section round in its place, and with no variables there is no Variables heading
  `Test: crates/sqyre-ui/src/test.rs::a_grids_variables_are_searched_sorted_and_reached_by_keyboard`
- the one where a grid's sections hold four, one and three items, three to a row, and ↓ is pressed → it goes on in the same column of the next section, past a row too short for it, and ↑ comes back
  `Test: crates/sqyre-ui/src/widgets/icon_grid.rs::grid_keys_stay_in_the_column_across_sections`
- the one where the last of forty macros is selected by command from outside the list → its row scrolls into the painted window
  `Test: crates/sqyre-app/src/macros/list/tests.rs::an_outside_selection_scrolls_into_view`
- the one where the palette stands on its last row and ↓ is pressed, then ↑ → the selection wraps to the first row and back to the last
  `Test: crates/sqyre-ui/src/test.rs::palette_arrows_move_and_enter_picks`
- the one where a `{sco` field offers scone and score, and ↓ ↓ ↑ Enter are pressed → the highlight wraps down to score, back to scone, up to score, and Enter picks it, leaving "plus {score}"
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::brace_completion_arrows_wrap_and_enter_picks`

## Out of scope

- The action tree's own rules: Else branches and where actions may go (see [action-tree.md](action-tree.md))
- Which settings a settings search finds (see [settings-preferences.md](settings-preferences.md))
