# Action tree: row menu, drag, and drop

## Story

Right-click an action to add an Else branch when that action has one, or to disable the action so it stays in the tree but does not run. Reorder an action by dragging from its type icon or the trailing grip; release it in the empty space below the tree to append it to the root.

## Rules

### Row menu: Else and Disable

- **Disable** follows [lists.md](lists.md): the row grays and is skipped during execution, along with anything it would run; **Enable** clears it. The root loop is not disableable.
- Disabled is inherited for display and execution, never written: rows under a disabled ancestor gray and do not run, but keep their own flag, stay editable, and their menu still toggles that flag.
- Else is a disableable branch that starts disabled. If, Image Search, OCR, and Find Pixel have one; other actions do not. Its Enable is labeled **Add else**, and while disabled it is hidden rather than grayed. Its row menu offers Disable but not Delete; its children stay in the action until the parent is deleted, and a saved action whose Else already has children stays enabled.

### Drag

- Every action row paints a right-justified grip that indicates draggability.
- Tree DnD starts only when the press origin is on the type icon or the grip ([dismissal.md](dismissal.md): press decides). Summary pills, thumbs, swatches, and empty row space do not start a reorder drag (they stay free for scroll / tips).
- Hovering the type icon or the grip shows the open grab hand. A reorder drag that is underway shows the closed hand. The gap between the spots, and a scroll or swipe already in progress, keep the default cursor.
- Else folder rows are not reorderable (press there still scrolls).

### Drop below the tree

- Releasing a reorder drag in the tree pane below the last row inserts at the end of the root action; while the pointer is there, the end-of-root drop line shows.
- Space outside the tree pane does not append. A tree that already fills the pane has no tail void, so dragging past the bottom edge does not append.

### Number ranges

- Every number field of an action with a fixed range has one range: the editor keeps its value in it, the YAML schema advertises it, and a value outside it (from YAML or an import) is kept as written and marked as an error on the row, as "‹action›: ‹field› must be between ‹min› and ‹max›". Saving such an action is refused until it is back in range, and the range error is the one reported, before anything else the action lacks.

### Field checks

- The editor labels every field with the same words its checks and pick buttons use, so a check's field is the one the editor shows by that name. A condition's clauses read Left, Operator and Right, and how they combine is a Match choice of "All clauses" or "Any clause".
- A check names the action and the field as the UI labels them: "Mouse Move: set Point", "Image Search: Blur must be between 0 and 99". A field inside a row names the row: "Prompt: set Variable in Questions 1".
- A required field that is empty is reported as "set", "record" (keys) or "add" (rows). An empty reference (a point, search area, cell range or macro) can be saved: the row is marked and the macro won't run until it is set. Any other required field refuses saving.
- Run Macro runs the macro it names only if that macro would run on its own. One that won't stops the run with an error naming it, before any of its actions.

### Unused fields

- A field the action does not use in its current mode is unused: the editor hides it, checks skip it, the run ignores it, and it keeps its value, so switching back shows it as it was. A required field is required only while it is used.
- The unused fields: Wait's time in Continue Key mode, and its message, continue keys and pass through in Timed mode; Focus Window's app and title when it focuses the previous window; Mouse Move's smooth low, high and delay while Smooth is off; a detection's wait seconds and interval when it searches Once, and its max iterations unless it repeats as a loop; Image Search's then-order when sorted manually, and its tag priority unless sorted by tags; a clause's right side for "is set" and "is empty".

### Saved values

- A field is left out of the saved file only when it holds its default. Any other value, an emptied field included, is saved as it is and reloads the same.
- An output variable left empty writes nothing when the action runs. This holds for every output: a detection's X, Y and text, a row source's column, and Navigate Select's outputs.
- An action's type, and every choice field of an action or a macro, holds one of its listed values. A macro holding any other value does not load: it is listed with its load error, which names the field and the values it allows ([app-shell.md](app-shell.md)), and the file keeps it as written. Nothing falls back to a default.

### Where actions go

- A Navigate Key goes only directly inside a Navigate Select, and a Navigate Select holds only Navigate Keys. Adding, pasting or dropping an action where it cannot go is refused, and a loaded action out of place is marked as an error on its row.

### Action types

- Each behaviour has one action type. A press of a key or a mouse button is one Press action, and Navigate Select's select is a press too ([playback-input.md](../runtime/playback-input.md)). Turning the wheel is its own Scroll action.
- A new Press taps the left mouse button; the user picks a key or another button in the editor. A press names exactly one key or one mouse button, and Tap is what it does unless it says Down or Up.
- Loop repeats its actions up to its count, and, when its condition is on, while that condition holds; the condition is checked before each pass. A condition that is on needs a clause, as an If's does, and is saved even with none yet. An empty count sets no count limit, and the run's loop limit still applies; a count of 0 runs nothing. A count is a whole number from 0 or a number expression (a variable, or arithmetic over variables) evaluated when the loop starts; one that evaluates below 0 is a run error, and anything else is reported by validation. There is no separate While.
- A name is optional on every action that has one.

### Pills and tip

- A row's summary pills and its view tip show the action's fields as the editor labels them, in the editor's order: tree fields as pills, the rest in the tip only. A choice shows its label ("Right", "Tap", "All clauses"), a checked box shows its own label ("Append", "Exit"), and a number shows its unit ("250 ms", "12%").
- An empty field the action needs shows "Not set"; an unset point, search area or cell range shows as a pill even when a set one is tip-only. Other empty fields are left out.
- Two summaries stand for several fields: a detection's wait (mode, seconds, loop) reads as one Wait mode line, and a condition's clauses as one line joined by "&" (all) or "|" (any).

## Examples

### Row menu: Else and Disable

- the one where a new If has no Else row until right-click **Add else**  
  `Test: crates/sqyre-ui/src/tree/view.rs::else_folder_stays_out_of_the_visible_tree_until_enabled`
- the one where right-click on If offers Add else and Disable, and Wait does not offer Add else  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::conditional_menu_adds_else_and_disables`
- the one where a disabled action is named as disabled and Enable is the menu entry  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::disabled_row_is_labeled_and_offers_enable`
- the one where Disable on Else hides the folder and keeps its child  
  `Test: crates/sqyre-domain/src/action/children.rs::else_folder_hidden_until_enabled_and_disable_keeps_children`
- the one where the Else row menu is Disable and does not offer Delete  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::else_folder_menu_hides_the_folder`
- the one where a disabled Wait does not sleep, and a disabled loop does not run its child  
  `Test: crates/sqyre-executor/src/run.rs::disabled_action_does_not_run`
- the one where a nested Wait under a disabled ancestor is labeled disabled but the menu still offers Disable  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::nested_under_disabled_ancestor_is_labeled_disabled_but_menu_toggles_own_flag`
- the one where a hidden Else does not run its child, and a visible Else does  
  `Test: crates/sqyre-executor/src/run.rs::hidden_else_does_not_run_its_children`
- the one where a detection miss skips Else when the folder is hidden  
  `Test: crates/sqyre-executor/src/search/tests/shell.rs::run_matches_skips_else_when_folder_hidden`

### Where actions go

- the one where a Navigate Key outside a Navigate Select is rejected
  `Test: crates/sqyre-domain/src/action/tree.rs::navigate_key_goes_only_directly_under_navigate_select`
- the one where any other action inside a Navigate Select is rejected
  `Test: crates/sqyre-domain/src/action/tree.rs::navigate_select_holds_only_navigate_keys`
- the one where rejected paste leaves both the tree and undo history unchanged
  `Test: crates/sqyre-app/src/app/edit/editor.rs::paste_rejects_misplaced_navigate_key_without_changing_tree_or_history`
- the one where rejected drop leaves the source in its original place
  `Test: crates/sqyre-domain/src/action/tree.rs::misplaced_move_is_refused_without_detaching_source`
- the one where loaded actions out of place are marked as errors on their rows
  `Test: crates/sqyre-validate/src/lib.rs::misplaced_actions_finds_each_misplaced_node`

### Drag

- the one where a Wait row’s drag handles are the type icon and a right-edge grip, with a gap between them  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::paint_action_row_drag_handles_are_icon_and_grip_only`
- the one where a wide Image Search row keeps thumbs between the handles without growing the drag hit area across them  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::image_search_row_drag_handles_stay_icon_and_grip`
- the one where the type icon and grip show the grab hand, the space between them does not, and a reorder drag closes the hand  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::drag_spots_show_grab_cursor`

### Drop below the tree

- the one where a nested Wait dropped in the empty space below the tree becomes the last root action, and the end-of-root line shows before release  
  `Test: crates/sqyre-app/src/shell/macro_tree.rs::drop_in_tail_void_appends_to_root`
- the one where a point on a row, beside the pane, above the pane, below the pane, or inside a full pane is not that empty space  
  `Test: crates/sqyre-ui/src/tree/dnd.rs::tail_void_is_only_the_empty_pane_below_the_tree`

### Number ranges

- the one where each ranged field is set to its minimum, its maximum, and one step past either end → both ends save; past either end is the field's range error  
  `Test: crates/sqyre-validate/src/lib.rs::bounded_fields_accept_their_range_and_reject_outside_it`
- the one where macro global, keyboard and mouse delays accept 0 and 1000 ms and reject values outside that range
  `Test: crates/sqyre-validate/src/lib.rs::macro_delays_accept_their_range_and_reject_outside_it`

### Field checks

- the one where every action type's blank, each ranged field past its maximum, and bad expressions and names give the labeled messages  
  `Test: crates/sqyre-validate/src/message_snapshot.rs::message_snapshot_matches`
- the one where a Move with no point saves but won't run, as "Mouse Move: set Point"  
  `Test: crates/sqyre-validate/src/lib.rs::validate_move_requires_point`
- the one where a Find Pixel with no target color does not save  
  `Test: crates/sqyre-validate/src/lib.rs::validate_find_pixel_requires_color`
- the one where Run Macro names a macro holding a Run Macro with no macro set → the run stops naming the invalid macro, and none of its actions ran  
  `Test: crates/sqyre-executor/src/actions/mod.rs::run_macro_refuses_an_invalid_target_before_running_it`
- the one where every action type opens in the editor, filled, blank, as a Continue Key Wait and as a Focus Window on the previous window, and each point, search area and cell range is picked by a button named "Pick ‹field›…"  
  `Test: crates/sqyre-ui/src/action_tooltip/edit/every_type_test.rs::every_type_opens_its_editor`

### Action types

- the one where a Press names the wheel, a Scroll names no direction, and one says "up" or "left" → the Press does not load; the Scroll turns down, then up; "left" does not load  
  `Test: crates/next/sqyre-next-domain/src/action/model.rs::scroll_is_its_own_action_not_a_pressed_button`

- the one where Add Action inserts a Press → it taps the left mouse button and has no release paired below it  
  `Test: crates/next/sqyre-next-domain/src/action/blank.rs::a_new_press_taps_the_left_mouse_button`
- the one where a saved Press names "left" as a key, the left button pressed down, nothing, both a key and a button, or the wheel → the arrow key tapped; the button down; the last three do not load  
  `Test: crates/next/sqyre-next-domain/src/action/press.rs::a_press_names_one_key_or_one_button`
- the one where a Loop, an Image Search and every other action with a name are saved with none → none writes a name, and each loads back as it was saved  
  `Test: crates/next/sqyre-next-domain/src/action/blank.rs::every_action_with_a_name_saves_and_loads_without_one`
- the one where a Navigate Select's select presses E down → it is saved as a key and a state under Select, and a select left as the left button tapped is not saved at all  
  `Test: crates/next/sqyre-next-domain/src/action/model.rs::a_navigate_select_saves_its_select_as_a_press`

### Loop conditions

- the one where a saved Loop writes no clauses or match, writes clauses, or writes only "match: any" → its condition is off; on with those clauses, all of them; on with any clause and none yet; a While does not load  
  `Test: crates/next/sqyre-next-domain/src/action/model.rs::a_loop_condition_is_on_when_its_clauses_or_match_are_written`
- the one where a Loop's condition is off, or on with no clauses → it passes; "Loop: add Clauses"  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::a_loop_needs_a_clause_only_while_its_condition_is_on`

### Loop counts

- the one where a Loop count is "3", " 0 ", "{n}*2", "-1" or "many" → 3 and 0 passes; an expression; the last two are kept as written  
  `Test: crates/next/sqyre-next-domain/src/count.rs::a_count_is_a_whole_number_or_an_expression`
- the one where counts evaluate with n = 4, none = 0 and debt = -2 → "{n}*2" makes 8 passes, "{none}" makes none, "{debt}" is a run error saying the count must be 0 or more  
  `Test: crates/next/sqyre-next-domain/src/count.rs::evaluating_gives_passes_or_says_why_not`
- the one where a Loop count is empty, 0, 3 or "{n}*2" → it saves; "-1" or "many" → validation reports Count  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::a_loop_count_is_a_whole_number_from_zero_or_an_expression`

### Unused fields

- the one where a timed Wait with no continue keys, and a Continue Key Wait with a broken time, both pass  
  `Test: crates/sqyre-validate/src/lib.rs::a_field_the_mode_does_not_use_is_not_checked`
- the one where an "equals" clause with no right side is reported as "set Right in Clauses 1", and an "is set" clause passes whatever its right side holds  
  `Test: crates/sqyre-validate/src/lib.rs::a_unary_clause_ignores_its_right_operand`
- the one where a straight (not smooth) Mouse Move's smooth curve is out of range and still saves  
  `Test: crates/sqyre-validate/src/lib.rs::a_field_the_mode_does_not_use_is_not_checked`

### Pills and tip

- the one where every action type, filled and blank, shows its labeled fields, pills and tip lines  
  `Test: crates/sqyre-ui/src/model/display_snapshot.rs::display_snapshot_matches`
- the one where a timed Wait's pill is "250 ms"  
  `Test: crates/sqyre-ui/src/model/mod.rs::wait_summary_includes_time_ms`
- the one where an If's pills are its name and "Any clause", and its clauses are one tip line  
  `Test: crates/sqyre-ui/src/model/mod.rs::conditional_summary_omits_clauses_from_pills`
- the one where an empty Focus Window title, Run Macro and continue key show "Not set"  
  `Test: crates/sqyre-ui/src/model/mod.rs::empty_non_catalog_scalars_use_not_set`

## Questions

- **Else on files without its flag.** "A saved action whose Else already has children stays enabled" reads files saved before Else could be disabled. Keep that rule, or store Else's state on every action that has one and drop the case? Dropping it hides the Else children of such files until re-enabled.
- **Smooth curve order.** Must Mouse Move's smooth low be at most its smooth high? Nothing checks it today.

## Out of scope

- Disabling the macro root loop
- Deleting Else children when the folder is hidden
- A separate confirm before Disable
- Making Else folder rows reorderable
- Before / after / into-branch drop quarters, and multi-select drag payload rules
