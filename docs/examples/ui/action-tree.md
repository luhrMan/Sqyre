# Action tree: the actions of a macro

## Story

A macro's actions are one tree: select an action to edit it in the right panel, hover it to read its fields, right-click it to add an Else branch, paste after it or disable it, and drag it by its grip to move it.

## Rules

### The tree

- The tree is the one tree view ([lists.md](lists.md)): its rows, keys, selection and drag and drop are the tree view's. Selecting an action shows its form in the right panel ([shell.md](shell.md)); hovering it shows its fields in a tooltip ([surfaces.md](surfaces.md)). A click or a tap on empty space of the tree unselects every action, and the right panel asks for one.
- The tree shows a macro's actions, not the root that holds them: the root is no row, and cannot be selected, dragged or disabled.
- Every action has a grip at its row's right end. Dragging the grip, with the mouse or a finger, moves the action, or every selected one when it is among them; a drag from anywhere else in the tree scrolls it ([layout.md](layout.md)) and changes nothing. An Else has no grip: it moves with its action.
- An action's guide ([lists.md](lists.md)) is in its type badge's colour, and an Else's is in its action's.
- An Else stands level with its action, after the actions inside it. The action's guide runs on down to the Else, and the guide around them does not branch to it. Closing the action hides its Else too; an Else also closes on its own.
- An action dropped just before an Else goes last inside the Else's action, and one dropped just after a closed Else goes after that action. No action drops inside itself, its own Else included.
- An action's form leaves out the actions inside it, its Else's included; the tree is where they show.
- An action's row is its icon and its pills, all in its category's colour, with no other text; the tooltip's first line is that icon and the action's type. Under that line, before its fields, it always pictures the points and search areas they name, small and without their sizes and coordinates ([data-editor-forms.md](data-editor-forms.md#previews-of-places)). An action with no pills, and an Else, shows its name instead. A pill that does not fit is cut short, and the pills after it show only in the tooltip.
- In a panel too narrow for its deepest rows the tree scrolls sideways, by the wheel, its scrollbar or a drag, and each row's grip stands after all the row shows, at one x. A row keeps the width of what it shows, up to that of the widest entry box and to what a row of the first level has; only a longer one is cut short. Selecting a row by a key, or adding one, scrolls it into view that way too. A tree that fits does not scroll sideways.
- A row's pills and tooltip follow [fields.md](fields.md#pills-and-tips). Two summaries stand for several fields: a detection's wait (mode, seconds, loop) is one Wait mode line, and a condition's clauses are one line joined by "&" (all) or "|" (any). An unset point, search area or cell range shows as a pill even when a set one would be tooltip-only.
- A row whose action references a program (a point, search area, item or program field) leads its pills with that program's saved icon when it has one ([lists.md](lists.md)); a Focus Window row leads with the icon of the bound program its app and title name. A row referencing no program, or an unbound one, carries none.

### Search

- A search stands over the tree, with Add action's **+** last inside it, and stays there while the tree scrolls. It shows the actions it finds, each with the actions and Else that hold it, all open; what a found action holds shows only if it is found too. Nothing found says so ([lists.md](lists.md#filter)).
- It finds an action by its name or its type, as every list is filtered, and by any text its pills or its tooltip's values hold, its items and variables among them. The names of its fields find nothing. An action inside a hidden Else has no row and is not found.
- It has no orders to pick: the tree is in the order it runs.
- While it holds a query no action moves, by its grip or by Alt+↑/↓: the grips are dimmed, and their tooltip says to clear the search. What was selected stays selected, found or not.
- Clearing it, by its X or Esc, brings the whole tree back with the rows open that were, and scrolls to the action selected meanwhile, opening what hides it. Selecting another macro, adding or pasting an action, and going to an action it leaves out end it too.

### Several actions

- Ctrl (Cmd) with a click adds an action to the selection or takes it out, and Shift with a click or an arrow selects a range. The form stays on its action while that is still selected.
- Copy, Cut, Delete and Alt+↑/↓ act on every selected action, with what is inside each; from the row menu of an action outside the selection, on that one. Alt+↑/↓ moves them only when they share a list.
- Copy puts the actions on the clipboard as YAML text, so they paste into any macro. Cut puts them there too, then deletes them without asking. Paste adds the clipboard's actions where Add action would and selects them; text that holds none is refused with a warning that says why and goes by itself ([layout.md](layout.md)).
- A new or pasted action goes inside the selected action when that can hold others, or inside the selected Else, else right after the last selected one, or at the macro's end with none selected.
- Every menu of the tree has Cut, Paste and Copy side by side. A row's Paste goes where it would with that row alone selected, whether it is or not.
- The space no row covers, under the last one or in a macro with no actions, has a menu too, by a right click or a held finger. It offers Add action and Paste, which go to the macro's end whatever is selected; Cut and Copy, which act on the selected actions; and Undo and Redo while there is a step to take. What cannot be done now is off, and its tooltip says why. Scrolled to its end, the tree always shows a row's height of that space; a tree with that much room under its rows does not scroll.

### Else and Disable

- A disabled action's row is dimmed and its text struck through.
- Else is a branch that starts disabled. If, Image Search, OCR and Find Pixel have one; other actions do not. Its Enable reads **Add else**, and while disabled it is hidden rather than shown disabled. Its menu offers Disable and Paste but not Delete, and its Cut and Copy are off; its actions stay until its action is deleted, and a saved action whose Else already has actions stays enabled.

- An Else's row is selected as an action's is, by a click or the arrows, with its action's form in the right panel. Copy, Cut, Delete and Alt+↑/↓ do nothing for an Else: they act on the actions selected with it, if any. When a selected Else is hidden, its action is selected instead.

### Where actions go

- A Navigate Key goes only directly inside a Navigate Select, and a Navigate Select holds only Navigate Keys. Adding, pasting or dropping an action where it cannot go is refused, and a loaded action out of place is reported on its row.
- Run Macro runs the macro it names only if that macro would run on its own; one that won't stops the run with an error naming it, before any of its actions.

### Add action

- Add action's popup is a picker ([lists.md](lists.md#filter)) of every action type, each once: a search over a section for each category, headed by its name, in the order Settings lists their colours. What is typed is matched with the types' names, and a section with no match is hidden.
- A type is its icon on its category's colour, as its badge in the tree is, with its name beside it; its tooltip says what it does. The types stand in as many columns of one width as the popup has room for, the same in every section.

### Action types

- Each behaviour has one action type. A press of a key or a mouse button is one Press, and Navigate Select's select is a press too ([playback-input.md](../runtime/playback-input.md)). Turning the wheel is its own Scroll.
- A new action starts with its type's default from Settings ([settings-preferences.md](settings-preferences.md)), blank where there is none. A default that cannot be read is reported, and the new action is blank.
- A new Press taps the left mouse button. A press names exactly one key or one mouse button, and Tap is what it does unless it says Down or Up.
- A Press of a mouse button fills that button on its mouse, or the wheel for the middle button, or the matching side button for `mouse4` or `mouse5`. The other buttons stay empty.
- Loop repeats its actions up to its count, and, when its condition is on, while that condition holds; the condition is checked before each pass. A condition that is on needs a clause, as an If's does, and is saved even with none yet. An empty count sets no count limit, and the run's loop limit still applies; a count of 0 runs nothing. A count is a whole number from 0 or a number expression (a variable, or arithmetic over variables) evaluated when the loop starts; one that evaluates below 0, or to no number that fits (10 divided by 0), is a run error. Every other number a run works out is held to the same: a wait or a coordinate that does not fit is an error, not the nearest that does. There is no separate While.
- A name is optional on every action that has one.
- Image Search's items, in the form and its tooltip, are the set it will search: its picked items and the items its tag filters bring in, in the action's search order, each outlined by whether a filter includes or excludes it ([lists.md](lists.md)). An exclude filter never drops a picked item.
- An Image Search's form and tooltip show its items as icon grids ([lists.md](lists.md)): one for each tag filter, in the filters' order, in a green card when it includes and a red one when it excludes, then the whole set it will search. The form's follow each edit; an item a tag brings in has no menu to remove it, since it comes from the tag. An include filter's grid holds the items that filter brings in once every filter is applied; an exclude filter's holds every item with its tag. The tooltip's grids stand before its fields, which do not list or count the items and tags again, and their cells are smaller than the item grid's. A grid too long for the tooltip ends with how many more there are.
- An action's unused fields ([fields.md](fields.md)): Wait's time in Continue Key mode, and its message and continue keys in Timed mode; Focus Window's app and title when it focuses the previous window; Mouse Move's smooth low, high and delay while Smooth is off; a detection's wait seconds and interval when it searches Once, and its max iterations unless it repeats as a loop; Image Search's then-order when sorted manually, and its tag priority unless sorted by tags; a clause's right side for "is set" and "is empty".
- While Smooth is on, Mouse Move's smooth low is at most its smooth high; a glide with low above high is reported on the low field and the macro does not run until it is fixed. While Smooth is off, neither is checked.

## Examples

### Search

- the one where "barley", then "rope", is searched, the one in a Loop in an If and the other in that If's Else → each shows with just the If and the Loop, or the If and the Else, around it
  `Test: crates/sqyre-app/src/macros/actions/search/tests.rs::a_match_shows_with_the_actions_that_hold_it`
- the one where a Loop is found by its name → the actions in it are left out, and it has no arrow
  `Test: crates/sqyre-app/src/macros/actions/search/tests.rs::a_found_action_does_not_bring_what_it_holds`
- the one where an Image Search is searched by its type, an item and a variable, then by "tolerance", a field it has → the first three find it and the last does not
  `Test: crates/sqyre-app/src/macros/actions/search/tests.rs::a_search_reads_what_a_row_shows_but_not_its_fields_names`
- the one where "drop all" is typed, Esc is pressed, and "zzz" is typed → three rows, then the whole tree, then "No match"
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::searching_the_tree_shows_what_it_finds`
- the one where the last of two actions found is dragged over the first → nothing moves, and once the search is cleared it does
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::no_action_moves_while_the_tree_is_searched`
- the one where an If is closed, the action in its Else is picked in a search, and the search is cleared → the If is open and that action is selected
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_cleared_search_opens_what_hides_the_action_picked_in_it`
- the one where the tree is searched and an action is added, one the search leaves out is gone to, or another macro is selected → the search ends; going to one it found keeps it
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_search_of_the_tree_ends_for_what_it_leaves_out`

### The tree

- the one where an action's name is clicked in the tree → the action is selected and its form shows, and no row stands for the root  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::clicking_an_actions_name_selects_it`
- the one where an action is selected and empty space under the tree's rows is clicked → none is selected, the form goes, and the macro stays
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_click_on_empty_space_unselects_the_action`
- the one where an action that holds others is selected → its form names neither its actions nor its Else actions
  `Test: crates/sqyre-ui/src/test.rs::every_blank_action_type_renders_each_visible_label_once`

### Several actions

- the one where the space under the rows is right-clicked with Find, which holds others, selected → its menu has Cut, Paste and Copy in one row, and what is pasted, or added by its Add action, lands at the macro's end
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::the_space_under_the_rows_pastes_and_adds_at_the_end`
- the one where a macro has no actions → the same menu opens, with Undo but no Redo, and its Cut and Copy say that no action is selected
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::an_empty_macro_has_the_menu_too`
- the one where a macro runs → the menu has no Undo, and its Paste is off and says why
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::the_trees_menus_are_off_while_a_macro_runs`
- the one where D is selected and Paste is picked in B's menu → the action goes into B, which holds others, and is selected
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_rows_paste_goes_by_that_row`
- the one where the pasted text holds no actions → nothing is added, and a warning at the macro says so until its time is over
  `Test: crates/sqyre-app/src/tests.rs::a_refused_paste_is_a_warning_that_goes_by_itself`
- the one where an Image Search without items is marked in the tree, and that mark is clicked while the right panel is closed and the list is at its icons → its form slides out, with the Items field marked, and the list stays at its icons
  `Test: crates/sqyre-app/src/tests.rs::a_click_on_a_rows_mark_goes_to_the_marked_field`
- the one where a Save Variable names no variable and its problem is gone to → the action is selected and the keyboard is in Variable
  `Test: crates/sqyre-app/src/tests.rs::going_to_an_actions_error_puts_the_keyboard_in_its_field`
  `Test: crates/sqyre-validate/src/lib.rs::an_actions_error_leads_to_its_field`
- the one where a menu's Paste finds nothing on the clipboard, and a paste by the keys follows → that one goes by the selection
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_menus_paste_with_nothing_on_the_clipboard_is_forgotten`
- the one where B is clicked and D Ctrl+clicked, then copied, pasted and cut with the keys → both are added after D in order and selected; the cut puts them on the clipboard and takes them out without asking, and one undo brings both back  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::several_actions_are_copied_pasted_and_cut_with_the_keys`
- the one where B and C are selected and moved up twice, then deleted → they pass Find together and stop at the top; one prompt names 2 actions  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::selected_actions_move_and_delete_together`
- the one where "hello", or a Navigate Key outside a Navigate Select, is pasted → nothing is added and the error says why  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::text_that_is_no_action_is_refused_and_a_misplaced_action_too`
- the one where a Wait before a Loop is selected and a Move is added, then a Loop Jump → Wait, Move, Loop Jump, Loop  
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_new_action_goes_right_after_the_selected_one`

- the one where a tree longer than the panel is scrolled to its end → a row's height of space stands under its last action, whose right click opens the menu, and an action dropped on the last one's lower edge goes after it; a tree of three actions does not scroll
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_full_tree_ends_in_space_for_the_menu`
- the one where a tree of three actions shows in windows of several heights, on a display whose scale is not a whole number → it has no scrollbar in any
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_tree_that_fits_has_no_scrollbar_at_a_fractional_scale`

### Add action

- the one where the popup opens in a large and a small window → its categories head their sections in order, and every action type stands once, under its own
  `Test: crates/sqyre-ui/src/test.rs::action_types_stand_once_each_under_their_category`
- the one where "loo" is typed → only Control flow shows, and Enter picks Loop and closes the popup; "zzz" says that nothing matches
  `Test: crates/sqyre-ui/src/test.rs::a_search_of_the_action_types_hides_the_sections_with_no_match`
- the one where ↓ is pressed twice from Mouse Move, with two types to a row → Image Search is reached in the next section, and with → pressed first, OCR beside it; ↑ from Mouse Move wraps to Navigate Select
  `Test: crates/sqyre-ui/src/test.rs::the_arrows_cross_the_sections_of_the_action_types`
- the one where Add action is pressed, "scr" typed and Enter pressed → a Scroll is added and selected, and the popup closes
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::add_action_is_searched_and_added_from_by_keyboard`

### Action types

- the one where a Press names the wheel, a Scroll names no direction, and one says "up" or "left" → the Press does not load; the Scroll turns down, then up; "left" does not load  
  `Test: crates/sqyre-domain/src/action/model.rs::scroll_is_its_own_action_not_a_pressed_button`
- the one where Add Action inserts a Press → it taps the left mouse button  
  `Test: crates/sqyre-domain/src/action/blank.rs::a_new_press_taps_the_left_mouse_button`
- the one where a Press of the left, right or middle mouse button is drawn → the left button, the right button, or the wheel is filled, and the other button is not
  `Test: crates/sqyre-ui/src/widgets/icon.rs::a_mouse_press_fills_only_that_button`
- the one where a Press of mouse4 or mouse5 is drawn → that side button is filled, and the other side button is not
  `Test: crates/sqyre-ui/src/widgets/icon.rs::a_mouse_press_fills_only_that_button`
- the one where a Press is saved as the key mouse4 → the row shows the mouse with that side button filled
  `Test: crates/sqyre-app/src/view/summary/tests.rs::press_icons_follow_input_and_state`
- the one where a saved Press names "left" as a key, the left button pressed down, nothing, both a key and a button, or the wheel → the arrow key tapped; the button down; the last three do not load  
  `Test: crates/sqyre-domain/src/action/press.rs::a_press_names_one_key_or_one_button`
- the one where a Loop, an Image Search and every other action with a name are saved with none → none writes a name, and each loads back as it was saved  
  `Test: crates/sqyre-domain/src/action/blank.rs::every_action_with_a_name_saves_and_loads_without_one`
- the one where a Navigate Select's select presses E down → it is saved as a key and a state under Select, and a select left as the left button tapped is not saved at all  
  `Test: crates/sqyre-domain/src/action/model.rs::a_navigate_select_saves_its_select_as_a_press`

### Loop conditions

- the one where a saved Loop writes no clauses or match, writes clauses, or writes only "match: any" → its condition is off; on with those clauses, all of them; on with any clause and none yet; a While does not load  
  `Test: crates/sqyre-domain/src/action/model.rs::a_loop_condition_is_on_when_its_clauses_or_match_are_written`
- the one where a Loop's condition is off, or on with no clauses → it passes; "Loop: add Clauses"  
  `Test: crates/sqyre-validate/src/lib.rs::a_loop_needs_a_clause_only_while_its_condition_is_on`
- the one where a Loop with no count increments M while its condition holds below 3 → it stops at 3, the condition having been checked before each pass
  `Test: crates/sqyre-executor/src/run/tests.rs::an_empty_count_runs_to_the_loop_limit_and_a_condition_ends_it_early`

### Loop counts

- the one where a Loop count is "3", " 0 ", "{n}*2", "-1" or "many" → 3 and 0 passes; an expression; the last two are kept as written  
  `Test: crates/sqyre-domain/src/count.rs::a_count_is_a_whole_number_or_an_expression`
- the one where counts evaluate with n = 4, none = 0 and debt = -2 → "{n}*2" makes 8 passes, "{none}" makes none, "{debt}" is a run error saying the count must be 0 or more  
  `Test: crates/sqyre-domain/src/count.rs::evaluating_gives_passes_or_says_why_not`
- the one where a count, a wait or a coordinate is "10 / {n}" with n = 0, "3000000 * 1000" or 5000000000 → a run error that names the value  
  `Test: crates/sqyre-domain/src/set_value.rs::a_number_that_does_not_fit_is_an_error`
- the one where a Loop count is empty, 0, 3 or "{n}*2" → it saves; "-1" or "many" → validation reports Count  
  `Test: crates/sqyre-validate/src/lib.rs::a_loop_count_is_a_whole_number_from_zero_or_an_expression`
- the one where a Loop's count is 0, then an expression over a variable its body increments → no pass runs for the zero; the expression is evaluated once at the start, so exactly the starting count's passes run
  `Test: crates/sqyre-executor/src/run/tests.rs::a_loop_count_of_zero_runs_nothing_and_an_expression_evaluates_at_the_start`

### Where actions go

- the one where a Navigate Key is made outside a Navigate Select, or a non-key action inside one → the placement is refused, and a loaded action out of place is reported on its row
  `Test: crates/sqyre-domain/src/action/tree.rs::navigate_key_goes_only_directly_under_navigate_select`  
  `Test: crates/sqyre-validate/src/lib.rs::validate_action_tree_rejects_misplaced_navigate_key`
- the one where a running macro calls a macro that will not run on its own → the run stops with an error naming it, before any of its actions
  `Test: crates/sqyre-executor/src/run/tests.rs::every_launch_gives_the_same_error_for_a_macro_that_cannot_run`
- the one where Second is dropped before Find at the head of the tree → the rows swap and the saved tree swaps with them, and one Undo puts the drag back
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::dragging_an_action_before_another_moves_it`
- the one where a long tree is dragged by a row, then an action by its grip, with a finger and with the mouse → the first scrolls the tree with every action in its place and the same one selected, and the second moves that action while the tree stays
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::an_action_moves_by_its_grip_and_the_tree_scrolls_under_any_other_drag`
- the one where an action stands two, then sixteen loops deep in windows from 760 to 1900 wide → only the deep one in the two narrower windows scrolls sideways; the action is in view with its grip after its pill, a drag to the right brings its loops back, and ↓ to the first row and ↑ to the last scroll to each
  `Test: crates/sqyre-app/src/tests/wrapping.rs::a_tree_too_deep_for_its_panel_scrolls_sideways`

### Else

- the one where every action type is asked whether it has an Else branch → exactly If, Image Search, OCR and Find Pixel do
  `Test: crates/sqyre-domain/src/action/children.rs::only_conditionals_and_detections_have_an_else_branch`
- the one where an Image Search row is right-clicked → its menu offers Edit, Add else, Disable and Delete; Add else shows the Else folder, whose own menu offers Disable but not Delete, and Disable on the row marks the action disabled
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::tree_row_menu_adds_else_and_toggles_disabled`
- the one where an Else holding a Wait is clicked, then ↓ and ↑ are pressed around the whole tree → the Else is selected with its action's form beside it; each press goes one row on, the Else included, and none jumps back
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::the_arrows_step_onto_an_else_and_past_it`
- the one where an Else is selected and a Move is added, then Copy, Cut, Delete or Alt+↓ pressed → the Move is last in the Else, and the keys do nothing; with two actions selected too, Delete asks about those two
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_selected_else_takes_new_actions_and_gives_none`
- the one where an Image Search in a loop has an Else → the Else row is at the Image Search's level, whose guide runs on to it and is the bright one while the Else is selected; the loop's guide branches to the Image Search but not to the Else
  `Test: crates/sqyre-app/src/view/summary/tests.rs::tree_rows_include_else_folder_when_visible`
  `Test: crates/sqyre-ui/src/widgets/tree.rs::an_actions_guide_runs_on_to_its_else`
- the one where that Image Search is closed → its actions, its Else and the Else's actions are hidden, and the action after them still shows
  `Test: crates/sqyre-ui/src/widgets/tree.rs::closing_an_action_hides_its_else`
- the one where an action is dropped before an Else, after it closed, or into it, and then the Else's own action is → the first goes last in that action, after it, or into the Else; its own action does not move
  `Test: crates/sqyre-ui/src/widgets/tree.rs::a_drop_after_an_else_goes_after_its_action`
- the one where a selected Else is hidden → its action is selected
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::hiding_a_selected_else_selects_its_action`
- the one where a saved conditional's Else already holds an action, and a conditional holding one is deleted → the saved one's Else folder shows enabled; the deleted one's Else actions go with it
  `Test: crates/sqyre-domain/src/action/children.rs::else_folder_hidden_until_enabled_and_disable_keeps_children`
  `Test: crates/sqyre-domain/src/action/tree.rs::deleting_a_parent_takes_its_else_children_with_it`

### Image Search targets

- the one where a picked item is tagged "holy" and the filters are "+rare" and "-holy" → the picked item stays in the search set, beside the rare items the filters bring in
  `Test: crates/sqyre-domain/src/item_sort.rs::an_explicit_target_survives_an_excluding_tag_filter`
- the one where a Move goes to Game~Spot → its row carries that point for its tooltip to picture
  `Test: crates/sqyre-app/src/view/summary/tests.rs::a_rows_places_are_those_its_fields_name`
- the one where Sword is picked and tagged holy, the filters are `-holy` and `+rare`, and Gem is tagged rare → the form and the tree tooltip both show a `-holy` grid of Sword, a `+rare` grid of Gem, then both in search order, Gem included and Sword excluded
  `Test: crates/sqyre-app/src/macros/actions/targets/tests.rs::image_search_targets_tint_by_filter_inclusion`

### Unused fields

- the one where a Wait stands in Timed mode, a glide stands still, or a detection searches Once → the fields those modes leave unused (Wait's message and continue keys; smooth high and delay; the wait's seconds) are unchecked until the mode uses them
  `Test: crates/sqyre-validate/src/lib.rs::ignored_fields_are_unchecked_until_their_mode_uses_them`
- the one where a Mouse Move's smooth low is above its high → while Smooth is on it is reported on the low field and will not save; while Smooth is off neither end is checked
  `Test: crates/sqyre-validate/src/lib.rs::smooth_low_above_high_is_rejected_only_while_smooth`

### Program icons

- the one where a macro holds a Move to Game~Spawn, a Navigate Select in Game, an Image Search targeting Game~Bag and a Focus Window bound as Game → each row carries Game's saved icon; the loop, a Wait and a blank search's own Move to unbound General carry none
  `Test: crates/sqyre-app/src/macros/actions/targets/tests.rs::tree_rows_carry_the_referenced_programs_icon`
- the one where a tree row leads with a program icon → its label still renders in the tree
  `Test: crates/sqyre-ui/src/test.rs::a_tree_row_with_a_program_icon_still_renders_its_label`

### Summaries

- the one where a row has pills, another has none, and a third's one pill is longer than the row → the first shows only its pills, the second its name, and the third its pill cut short with "…"
  `Test: crates/sqyre-ui/src/test.rs::a_tree_row_shows_its_pills_in_place_of_its_name`
- the one where a Loop has a pill and one that holds a variable, and a Wait has a pill → each pill is the colour of its own row's icon, none is the accent colour, and the variable's chip is outlined
  `Test: crates/sqyre-ui/src/test.rs::a_tree_rows_pills_are_the_colour_of_its_icon`
- the one where a condition holds two clauses, all or any → its row tip is one line joining the clauses with & or |
  `Test: crates/sqyre-app/src/view/summary/tests.rs::summaries_join_clauses_and_name_empty_needed_fields`

## Out of scope

- Deleting an Else branch's actions while the branch is hidden
- A confirm before Disable
- Selecting or dragging several actions at once
