# Data Editor forms: running program, collections, and overlay buttons

## Story

The program form identifies a bound app with one icon, and the folder opens that process path in the platform file manager.

A collection picks out parts of the catalog: an atlas collects search areas and points from the active resolution bucket, and a search-area cell pick collects cells of one search area's grid. Editing a collection changes only the collection; what it refers to stays in the catalog.

An item's icon variants can start from a picked image file. A mask is a rectangle or a circle, drawn over the icon of an item that uses it.

An overlay button belongs to a program and starts one macro; how it is named after that macro and follows it is in [entities.md](entities.md).

Two tools use the catalog without changing what they list: Screen Cap takes a search area's picture, and Match Check shows what an item's icon matches in one.

## Rules

### Running program

- The running-program row is one pair: the bound window's name, then Clear and the folder. The name is led by one icon, the loaded process icon or otherwise the window glyph, and clicking anywhere on the two opens the window picker. A name too long for the row is cut short.
- Saving a binding saves the picked window's icon as the program's icon in the same step, so one Undo takes both back; saving a new binding that has no icon drops the stale one. The picker's rows lead with each window's OS icon when it has one.
- The folder glyph is shown only when a process path is set. Its tooltip is that path.
- Clicking the folder opens the file manager at the tooltip path. A directory opens itself. A file opens the folder that contains it; Windows Explorer selects the file.
- On Android the tooltip path is the app package. The folder opens that package's system App info screen.

### Coordinates

- A point's or search area's monitor is chosen from the connected ones, each listed with its size. A saved monitor that is not connected stays chosen and says it is not connected; its coordinates stay when another is chosen.
- A decimal coordinate of a point or search area is the pixel nearest it, in a run as in the editor, its outline and an overlay button.
- A place on a monitor that is not connected is nowhere: a run that needs it fails and says so, and no outline or overlay button is put there.

### Atlas members

- The add list includes every search area and every point in the active bucket that is not already a member, including 1×1 areas.
- Edit opens Search Areas for a search-area member and Points for a point.
- A disabled member ([lists.md](lists.md)) is skipped by neighbor arrows.
- Delete removes that member from the atlas draft. The search area or point remains.

### Previews of places

- A search area is drawn over the live screen, close up: about a quarter of its size shows on each side, and at least 320 pixels across where the monitor has them. A hairline box marks the area, which is what is searched.
- A point is drawn over the live screen the same way, with a thin marker on it and 320 pixels of screen across. Clicking or dragging in the preview places it on the pixel under the pointer.
- Opening a search area or a point, or choosing cells in a run's Prompt, looks at its monitor once; selecting something else and coming back looks anew, and the preview's refresh button ([layout.md](layout.md)) looks again. That the first look is under way, or why the last failed, is said under the preview. The screen is as it is at that moment, Sqyre's own window included. The prompt about a recording looks anew too. No look starts while a macro runs, unless its Prompt is waiting.
- A look that fails says why, keeps the last picture, and is not tried again until it is asked for. For a monitor that is not connected there is no picture, never another monitor's screen.
- The area's saved example image, when it has one, is painted inside the box. Once the box is moved or resized the screen shows there instead, since the saved image is of the saved place.
- A tooltip pictures a point or a search area the same way, without handles, with the point's coordinates or the area's size beside it, but in an action's tooltip, whose pictures are at most half as large each way and have no such words; an area's chosen cells are filled in. An area with a saved example image, and no cells chosen, shows that image instead and needs no look. Several places of one action stand under each other. A variable, a place that is not there, and one with an expression for a coordinate have no picture.
- Pointing at a place looks at its monitor when nothing has yet; the forms and every tooltip share that look.
- The box around an area and the marker on a point blink, half a second on and half a second off, in the forms and in tooltips. They start on when the preview opens and whenever the place changes, so one being dragged stays in sight. The grid, the chosen cells and the drag handles do not blink.
- The view stands still while the box or the point is dragged, and follows it afterwards. A drag that starts beside the box moves nothing.

### Search-area cells

- The grid is the search area's rows and columns over its preview. Picking a search area by name chooses the whole of it. The button that leads its field opens a popup with the grid, which changes nothing until something in it is chosen: **Whole area**, **Every cell**, or cells on the grid. With no cell left the field goes back to the whole area.
- The button shows the icon of the area's program while the whole area is chosen, and a grid in the accent colour once cells are. It is a plain grid for a program without an icon. An area that is not known has no such button.
- A run's Prompt shows the same two buttons and grid without a popup ([waiting-actions.md](../runtime/waiting-actions.md)). The pin over the preview, left of its refresh button ([layout.md](layout.md)), picks them on the desktop instead ([recording-input.md](recording-input.md)).
- Left click adds a cell and left drag unions the dragged rectangle with the selection; right click removes a cell and right drag subtracts the rectangle.
- A drag works on the selection from when the pointer went down ([surfaces.md](surfaces.md)): shrinking the rectangle drops only cells that belonged to the larger preview.
- Each selected cell paints its own hairline stroke inside the cell.
- A reference can keep cells its search area's grid no longer has. They are not drawn, and a line under the preview says there are some.
- A drag that starts beside the grid selects nothing and keeps the selection.

### Item images

- An item's icon variants are a grid of icon cells ([lists.md](lists.md#rows)), with Pick variant image after it. The first is selected when the item opens, and its name stands in a field under the grid ([entities.md](entities.md#names)). A click or a tap on empty space of the grid unselects it, and the name field goes until one is selected again. An item with no variants has no such field.
- Pick variant image starts a new variant from the picked image, through the same commit door as every other change: an item's first variant is Original, a later one takes the picked file's name with a counter while that name is taken, and the new variant is selected afterwards.
- Cancelling the pick changes nothing and reports nothing. A pick that fails, or a file that no longer reads or does not decode as an image, is a problem at the item form and creates nothing.

### Mouse paths

- A mouse path's form has its name, how many steps its file holds and how long they take, and its line drawn to fit, a dot where it starts and a ring where it ends; or why the file gave none. **Record path** records it, or records it anew ([recording-input.md](recording-input.md)), and saves it at once.
- Whatever names a mouse path, a field, an option, a row or an action, pictures its line the same way in its tooltip. By itself a path is nowhere on the desktop, so none is outlined there.

### Masks

- A circle mask's base and height, and a rectangle mask's radius, are unused ([fields.md](fields.md)): hidden, not checked, kept.
- A mask's centre and size are whole numbers from 0 to 100, in percent of the icon; they take no variables.
- The preview covers exactly the pixels of the icon that a search leaves out, so a circle is round over an icon that is not square.
- A mask has no image, only its shape. What a search does with it is in [search-detection.md](../runtime/search-detection.md).

### Overlay buttons

- Overlay buttons are stored in their program.
- New Overlay Button picks the first macro without a button in the selected program; when every macro has one, nothing is created and the banner says so.
- The form names the macro of the button it edits. Choosing another macro in the form renames the button. Choosing a macro that already has a button in that program is a rename onto a taken name ([entities.md](entities.md)).
- The Quick Access Hub is a button in the General program. It is created with General and can be disabled.

### Screen Cap

- Screen Cap lists the program's search areas. Selecting one takes its picture, and Take again takes it anew: it is the refresh button over the picture's corner ([layout.md](layout.md)), and while there is no picture, as after a take that failed, a button in the panel's foot. Picking two corners on the screen makes a Temporary search area and selects it.
- Save picture keeps the picture as a file in the data folder, named by the time and the typed name; two pictures never share a file. The folder button opens where they are.
- New item from picture makes an item in the selected program with the picture as its Original icon, as one undo step.
- While something in the Temporary program is selected, New and New item from picture make theirs in the program selected before it. A tab that does not list the selected thing shows that program, and so does the page once the thing is gone.
- A search area with a variable for an edge has no place here: that is said, and no picture is taken.

### Match Check

- Match Check lists the program's items. With an item and a search area chosen, it looks at the area again and again and shows how well the item's icon variant matches everywhere, with the matches marked, the way an Image Search with these settings finds them. The Icon variant field and its picker show each variant as its icon, with the name in the tooltip.
- The settings start as a new Image Search's and are kept only while Sqyre runs.
- Hold the picture stops looking at the screen; changing a setting then matches the held picture again.
- A look that fails says why and is not tried again until Look again is clicked, or the item, variant, search area or a setting changes.

### Both tools

- Loading the library again clears the picture, and why a look failed.
- Android has neither: a phone shows one app at a time, so they would only see Sqyre.
- Neither offers New, nor changes to its rows.
- Neither looks at the screen while a macro runs or while its tab is not showing.

## Examples

### Running program

- the one where Game has no bound window → the row's value leads with the window glyph, names "(none)", shows no folder, and no process icon stands
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::an_unbound_program_row_leads_with_the_window_glyph_and_no_folder`
- the one where Game's saved process icon is on disk and Game is bound to /games/farm → that saved icon leads the row instead of the window glyph
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::running_program_leads_with_the_saved_process_icon_when_bound`
- the one where Game is bound to a window whose title is longer than the row, and the middle of its value is clicked → the value takes the room that Clear and the folder leave, and the window picker opens
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::the_running_programs_value_opens_the_window_picker`
- the one where Zeta Farm and Alpha Fish windows are listed → the picker rows stand in the focuser's own order with Zeta above Alpha, not A–Z
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_keeps_the_window_lists_own_order`
- the one where the picker search is given "FRM" over Farm Game and Zeta Fish → Farm Game stays and Zeta Fish goes
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_filter_matches_case_folding_subsequence`
- the one where Farm Game, carrying its OS icon, is clicked in the picker → the draft holds /games/farm and Farm Game and is dirty until Save, the picker closes, the picked icon leads the row, and the folder labelled /games/farm appears
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_pick_sets_the_draft_binding`
- the one where Esc is pressed in the picker with "farm" typed → the picker closes and the draft is unchanged and clean
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_escape_closes_without_picking`
- the one where bound Game's Clear is clicked → the draft's path and title are empty and dirty, the leading icon is the window glyph again, and the folder is gone
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::running_program_clear_empties_the_binding`
- the one where Farm Game is picked carrying its OS icon and the program is saved → the program's icon file holds that icon, the walk reads it for Game, and one Undo takes binding and icon back together
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::saving_a_picked_binding_saves_the_program_icon`
- the one where Game, bound with a saved icon, is rebound by picking Zeta Fish, which has no icon, and saved → the stale icon file is gone and no icon stands for the new binding
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::saving_a_binding_with_no_icon_drops_the_stale_program_icon`
- the one where the picker lists Farm Game carrying an icon above Zeta Fish with none → Farm's row carries its icon and Zeta's does not
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_rows_carry_the_window_icon`
- the one where bound Game's folder, whose tooltip is /games/farm, is clicked → the revealer receives /games/farm and no problem stands at the row
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::running_program_folder_reveals_the_bound_path`
- the one where revealing /games/farm fails → the attempting path is recorded and the failure is a problem at the row, and Game's list row is marked instead once another tab shows
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::running_program_reveal_failure_is_reported_at_the_row`
- the one where Game's path is the package com.example.game, as Android bindings hold it → the folder is labelled with the package and clicking it hands that package unchanged to the revealer, for its App info screen
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::running_program_android_package_reveals_as_app_info_path`
- the one where listing windows fails → the picker shows why, and the failure is also a problem at the row
  `Test: crates/sqyre-app/src/data/window_picker/tests.rs::window_picker_list_failure_is_reported_at_the_row`
- the one where the bound path is a directory, then a file → the directory reveals itself and the file its parent folder; on Windows the file is selected instead
  `Test: crates/sqyre-app/src/files.rs::a_directory_reveals_itself_and_a_file_its_parent`
  `Test: crates/sqyre-app/src/files.rs::explorer_selects_a_file_and_opens_a_directory`

### Atlas members

- the one where an atlas member is disabled → the enabled-members walk excludes it, so the mover's neighbor layout skips it while the member stays in the atlas
  `Test: crates/sqyre-domain/src/program.rs::an_atlas_member_names_one_point_or_search_area`
- the one where atlas Grid already holds point Close, with a 1×1 search area Tiny also in the bucket → the add list offers Tiny and does not offer Close again
  `Test: crates/sqyre-app/src/data/draft/tests.rs::atlas_candidates_offer_every_non_member_and_edit_opens_its_tab`
- the one where Edit is clicked on member point Close, then on candidate search area Tiny → the editor switches to the Points tab with Close selected, then to Search Areas with Tiny selected
  `Test: crates/sqyre-app/src/data/draft/tests.rs::atlas_candidates_offer_every_non_member_and_edit_opens_its_tab`
- the one where Remove is clicked on member point Close → the draft loses the member and is dirty, the saved atlas keeps it until Save, and Close itself remains in the program afterwards
  `Test: crates/sqyre-app/src/data/draft/tests.rs::atlas_member_remove_touches_only_the_draft`

### Coordinates

- the one where a point is saved on monitor 3 and two monitors are connected → Monitor reads "Monitor 3 (not connected)" and lists both with their sizes; "Monitor 2 (2560×1440)" is picked and the point is on it
  `Test: crates/sqyre-ui/src/test.rs::a_monitor_is_chosen_among_the_connected_ones`
- the one where a coordinate is 100.7, a variable holding 100.7, or 201 / 2 → it is pixel 101 each time, and 100.4 is pixel 100
  `Test: crates/sqyre-domain/src/set_value.rs::a_decimal_coordinate_is_the_nearest_pixel`
- the one where point Spot is on monitor 2 and only monitor 1 is connected → a run that needs it fails, naming the monitor
  `Test: crates/sqyre-executor/src/coords/tests.rs::a_missing_monitor_or_reference_is_an_error`

### Previews of places

- the one where a 400×200 area on a 1920×1080 monitor is dragged 50 pixels right → 100 pixels of screen show on each side of a hairline box, the view stands still during the drag, and the box is back in the middle after it
  `Test: crates/sqyre-ui/src/test.rs::a_search_area_is_shown_close_up_and_holds_still_in_a_drag`
- the one where areas are large, small in a corner, as large as the monitor, and past its edge → each has its room, moved onto the monitor, and none of any area is left out
  `Test: crates/sqyre-ui/src/widgets/coord.rs::a_close_up_has_room_around_the_area`
- the one where a drag starts beside the box, after one that moved it → the area stays
  `Test: crates/sqyre-ui/src/test.rs::a_drag_from_beside_the_search_area_moves_nothing`
- the one where a point at 1000, 500 on a 1920×1080 monitor is shown and the preview is clicked over 1100, 400 → the screen lies under the marker, and the point is at 1100, 400
  `Test: crates/sqyre-ui/src/test.rs::a_point_is_placed_on_the_screen_shown_close_up`
- the one where point Spot, areas Zone and Shot, and two of Zone's cells are each named, and Shot has a saved image → pointing at Shot shows the image and looks at nothing; pointing at Zone looks at its monitor and shows it close up; the cells are filled in; Spot shows its marker and "1000, 500" from an option, a label and a field's box; an action naming Spot and Zone pictures both without words; a place that is not there and `{where}` show nothing
  `Test: crates/sqyre-ui/src/test.rs::whatever_names_a_place_pictures_it_in_its_tooltip`
- the one where an area is pointed at, and one is open in its form, for two seconds → each box is there half the time, once a second, and is there when the tooltip opens again
  `Test: crates/sqyre-ui/src/test.rs::a_places_marker_blinks_from_when_it_shows`
- the one where the look a tooltip needs fails → the area is drawn without a screen, and it says why
  `Test: crates/sqyre-ui/src/test.rs::a_place_tooltip_says_why_there_is_no_screen`
- the one where that point is dragged on through three places → it ends on the pixel under the pointer, the view having stood still
  `Test: crates/sqyre-ui/src/test.rs::a_dragged_point_follows_the_pointer`
- the one where point Spot is opened → its monitor is looked at
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::an_opened_point_shows_its_monitor`
- the one where Zone is opened and left alone, then the look button is clicked → its whole monitor is looked at once, then once more
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::an_opened_area_shows_its_whole_monitor_and_looks_again_when_asked`
- the one where a run's Prompt shows a search area's cells → its monitor is looked at, though the macro runs
  `Test: crates/sqyre-app/src/run/tests.rs::a_prompts_cells_are_picked_on_the_desktop`
- the one where another look fails → it says why, the last picture stays, and nothing is tried again
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::a_failed_look_says_why_and_waits_to_be_asked`
- the one where Zone is put on monitor 2, which is not connected → no screen shows and it says why; once it is connected the look button shows it
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::a_place_on_a_missing_monitor_shows_no_screen_and_says_so`
- the one where Zone is no longer selected → its look is gone, so opening it again looks anew
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::a_look_ends_with_the_selection`
- the one where Zone's monitor was looked at and a recording then ends in its prompt → that look is gone, so a place in the prompt looks anew
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::a_look_ends_with_the_prompt_about_a_recording`
- the one where only the box's left edge is changed → it is no longer the saved place, so its saved image is not shown
  `Test: crates/sqyre-app/src/monitor_looks/tests.rs::the_saved_place_is_told_from_a_moved_one`

### Search-area cells

- the one where cells 1–10 of row 1 are selected on a 3×4 grid → the row's four cells are drawn, nothing is drawn beside the area, and a line says some cells are outside the grid
  `Test: crates/sqyre-ui/src/test.rs::cells_outside_the_grid_are_not_drawn`
- the one where a cell drag starts beside the grid and ends on it → the selection stays as it was
  `Test: crates/sqyre-ui/src/test.rs::a_drag_from_beside_the_grid_keeps_the_selection`
- the one where a single cell is already selected and another cell is left-clicked → the clicked cell joins the selection and the first stays
  `Test: crates/sqyre-ui/src/test.rs::cell_canvas_left_click_adds_its_cell`
- the one where the cell canvas is right-dragged over rows 1–2, cols 1–3 of a full selection, then right-clicked on a remaining cell → the dragged rectangle is subtracted, and the clicked cell is removed
  `Test: crates/sqyre-ui/src/test.rs::cell_canvas_right_drag_subtracts_and_right_click_removes`
- the one where a cell drag grows out to row 2, col 3 then shrinks back to row 1, col 1, over a selection holding row 3, col 4 → only row 1, col 1 is added, the grown preview is dropped, and row 3, col 4 stays
  `Test: crates/sqyre-ui/src/test.rs::cell_canvas_shrinking_a_drag_drops_only_its_preview`
- the one where For Each Cell holds the whole of a 3×4 Game~Grid and its cells popup is opened → nothing changes until cell 2,3 is clicked, which alone is then chosen, and right-clicking it brings the whole area back; Every cell chooses all 12, Esc closes the popup and keeps them, and Whole area clears them
  `Test: crates/sqyre-ui/src/test.rs::the_cells_popup_chooses_cells_and_the_whole_area`
- the one where cells are selected on the canvas → each selected cell paints its own stroke inside the cell
  `Test: crates/sqyre-ui/src/test.rs::cell_canvas_left_click_adds_its_cell`
- the one where Game's Inv search area has a saved image on disk and is selected in the Data Editor → its bytes reach the editor's canvas and the walk's cell-canvas geometry for the same area
  `Test: crates/sqyre-app/src/data/images/tests.rs::a_search_areas_saved_image_reaches_its_canvases`

### Item images

- the one where Bag has the variants Original, Gold and Silver → each is a square cell, a click or an arrow key selects one, its cell is all that pictures it, and the field under the grid names it
  `Test: crates/sqyre-app/src/data/entities/tests.rs::an_items_icon_variants_are_a_grid_with_the_selected_ones_name_under_it`
- the one where Bag's Gold variant is selected and empty space of the variant grid is clicked → none is selected, the name field goes, and Bag stays
  `Test: crates/sqyre-app/src/data/entities/tests.rs::a_click_on_empty_space_unselects_the_icon_variant`
- the one where Bag, holding Original, picks gold.png → a gold variant is created with the picked bytes, selected with its cell showing its image, and both survive the item's Save and an undo/redo through the door
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::picking_an_image_creates_and_selects_a_variant_with_the_picked_bytes`
- the one where Bag has no variant yet and picks gold.png → its first variant is Original, holding the picked image rather than a blank
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::a_first_picked_variant_is_original_with_the_picked_bytes`
- the one where the variant pick is cancelled → Bag's variants are unchanged and no problem stands at the item form
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::cancelling_a_variant_image_pick_changes_nothing`
- the one where picking fails for Bag → the failure is a problem at the item form and no variant is created
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::a_failed_variant_image_pick_is_a_problem_at_the_item_form_and_creates_nothing`
- the one where the picked file no longer reads → the failure is a problem at the item form and no variant is created
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::an_unreadable_picked_file_is_a_problem_at_the_item_form_and_creates_nothing`
- the one where the picked file does not decode as an image → the failure is a problem at the item form and no variant is created
  `Test: crates/sqyre-app/src/data/image_picker/tests.rs::a_non_image_pick_is_a_problem_at_the_item_form_and_creates_nothing`

### Mouse paths

- the one where Open's file holds two steps and Gone's is missing → Open's form reads "2 steps" and Gone's says its file is missing
  `Test: crates/sqyre-app/src/data/entities/tests.rs::a_mouse_paths_form_counts_its_steps_or_says_why_it_has_none`
- the one where a path goes right, then as far down → it is drawn as those two sides, as large as there is room for
  `Test: crates/sqyre-ui/src/widgets/path_picture.rs::a_path_fills_its_room_and_keeps_its_shape`

### Masks

- the one where a circle mask and a rectangle mask are edited → the circle's base and height and the rectangle's radius are left unused, hidden and unchecked, their values kept
  `Test: crates/sqyre-domain/src/program.rs::a_mask_leaves_unused_what_its_shape_has_not`
- the one where a mask's form is listed → its centre, width, height and radius each take a number from 0 to 100
  `Test: crates/sqyre-domain/src/program.rs::a_masks_geometry_is_whole_percentages`
- the one where a circle mask covers half the shorter side of an 8 by 4 icon → the preview is clear in a round circle and covered around it; not inverse, the other way about
  `Test: crates/sqyre-ui/src/widgets/mask.rs::the_preview_covers_the_pixels_a_search_leaves_out`
- the one where a rectangle mask is edited → its shape fields show, over a preview of the icon it covers
  `Test: crates/sqyre-ui/src/test.rs::mask_editor_shows_geometry_and_preview`

### Overlay buttons

- the one where General has no hub yet (and a tampered one later) → seeding creates the hub with its locked brand face, re-seeding restores that face while keeping its stored position, and ordinary button creation still refuses the hub's name  
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::the_hub_seeds_through_the_door_and_creation_still_refuses_its_name`
- the one where New Overlay Button is asked for in a program → it is made for the first macro without a button there; when every macro has one, nothing is created and the refusal is reported
  `Test: crates/sqyre-app/src/data/entities/tests.rs::data_editor_overlay_button_names_first_free_macro`
- the one where buttons are made for Bake and Farm, and Bake's is then clicked → its form says Bake
  `Test: crates/sqyre-app/src/data/entities/tests.rs::the_overlay_button_form_shows_the_selected_buttons_macro`
- the one where Bake's overlay button, its stored position set, is pointed at Farm by choosing Farm in its form → the button is Farm's now, at the same stored position
  `Test: crates/sqyre-app/src/data/entities/tests.rs::data_editor_overlay_button_names_first_free_macro`
- the one where Farm's overlay button form chooses Bake while Bake already has a button in the program → the rename-onto prompt asks first, and Cancel keeps both buttons unchanged
  `Test: crates/sqyre-app/src/data/entities/tests.rs::overlay_button_pick_onto_a_taken_macro_asks_first`
- the one where the Quick Access Hub's Enabled box is unchecked and the button saved → the library holds it disabled and no hub reaches the overlay snapshot
  `Test: crates/sqyre-app/src/overlay/tests.rs::hub_button_can_be_disabled`

### Screen Cap

- the one where two corners are picked at (10, 20) and (110, 70) → the new Temporary search area is selected, the tab stays Screen Cap, and its 100 × 50 picture shows  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::a_picked_area_is_selected_and_its_picture_shown`
- the one where Screen Cap shows a picture, Take again is clicked, and later a take has failed → Take again lies over the picture's top right corner and nowhere else, and without a picture it is in the foot and takes one  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::take_again_lies_over_the_picture_and_stays_without_one`
- the one where the picture is saved → one file named for the search area is in the pictures' folder, and where it is is said  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::a_picture_is_saved_beside_the_data`
- the one where two pictures named "a/b: c" are saved in one second → both are kept, under a name a file can have  
  `Test: crates/sqyre-persist/src/dirs.rs::a_screen_cap_keeps_every_picture_under_a_name_a_file_can_have`
- the one where Game is selected, an area is picked and an item is made of the picture → the item is in Game with one variant, Original, and one undo takes it back  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::an_item_made_of_a_picture_is_one_undo_step`
- the one where Game is selected and an area is picked, then a search area is made on the Search Areas tab, the Items tab is opened, or the pick is undone → each time Game is selected  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::a_new_entity_after_a_pick_goes_in_the_program_selected_before`

### Match Check

- the one where Match Check has Ore's Original variant chosen → the Icon variant field and its picker keep the name Original and draw none of it
  `Test: crates/sqyre-app/src/data/tools/tests.rs::match_check_shows_the_icon_variant_as_its_icon`
- the one where the item is looked for twice, then the picture is held → it looks no more, until Blur is changed and the held picture is matched once  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::match_check_looks_again_and_again_until_held`
- the one where the icon cannot be read → the reason shows and nothing is tried again until Look again  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::a_failed_match_check_waits_to_be_asked_again`
- the one where the item's mask leaves nothing of the icon → that reason shows  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::match_check_looks_through_the_items_mask`

### Both tools

- the one where Screen Cap shows a picture and the library is loaded again → it shows none and asks for a search area
  `Test: crates/sqyre-app/src/data/tools/tests.rs::loading_the_library_again_drops_screen_caps_picture`
- the one where Match Check says that an icon cannot be read and the library is loaded again → it no longer says so
  `Test: crates/sqyre-app/src/data/tools/tests.rs::loading_the_library_again_drops_match_checks_failure`
- the one where Screen Cap shows with a search area selected → there is no New Search Area, and Delete and Rename are off for its row  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::a_tool_lists_without_new_or_row_changes`
- the one where Match Check lists Bag and Rename is asked for → the tab stays Match Check, and Bag's name is not asked for
  `Test: crates/sqyre-app/src/data/entities/tests.rs::rename_in_match_check_does_nothing`
- the one where a macro runs, or Macros shows → Match Check does not look at the screen  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::no_tool_looks_at_the_screen_unshown_or_during_a_run`

## Out of scope

- Launching the executable itself
- Choosing a different path than the one stored on the program
- Saved images for points
- A second grid that is not on the search area
- Stroke kind on other grids
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))
