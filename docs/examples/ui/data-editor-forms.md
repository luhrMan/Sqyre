# Data Editor forms: running program, collections, and overlay buttons

## Story

The program form identifies a bound app with one icon, and the folder opens that process path in the platform file manager.

A collection picks out parts of the catalog: an atlas collects search areas and points from the active resolution bucket, and a search-area cell pick collects cells of one search area's grid. Editing a collection changes only the collection; what it refers to stays in the catalog.

An overlay button belongs to a program and starts one macro; how it is named after that macro and follows it is in [entities.md](entities.md).

## Rules

### Running program

- The running-program row has one leading icon. A loaded process icon is that icon; otherwise it is the window glyph. Clicking it opens the window picker.
- The folder glyph is shown only when a process path is set. Its tooltip is that path.
- Clicking the folder opens the file manager at the tooltip path. A directory opens itself. A file opens the folder that contains it; Windows Explorer selects the file.
- On Android the tooltip path is the app package. The folder opens that package's system App info screen.

### Atlas members

- The add list includes every search area and every point in the active bucket that is not already a member, including 1×1 areas.
- Edit opens Search Areas for a search-area member and Points for a point.
- A disabled member ([lists.md](lists.md)) is skipped by neighbor arrows.
- Delete removes that member from the atlas draft. The search area or point remains.

### Search-area cells

- The grid is the search area's rows and columns over its saved example image. A name click on a search area still selects the whole rectangle; the grid control opens the cell picker.
- Left click adds a cell and left drag unions the dragged rectangle with the selection; right click removes a cell and right drag subtracts the rectangle.
- A drag works on the selection from when the pointer went down ([surfaces.md](surfaces.md)): shrinking the rectangle drops only cells that belonged to the larger preview.
- Each selected cell paints its own selection stroke inside the cell.

### Masks

- A circle mask's base and height, and a rectangle mask's radius, are unused ([fields.md](fields.md)): hidden, not checked, kept.
### Overlay buttons

- Overlay buttons are stored in their program.
- New Overlay Button picks the first macro without a button in the selected program; when every macro has one, nothing is created and the banner says so.
- Choosing another macro in the form renames the button. Choosing a macro that already has a button in that program is a rename onto a taken name ([entities.md](entities.md)).
- The Quick Access Hub is a button in the General program. It is created with General and can be disabled.

## Examples

### Running program

- the one where Game has no bound window → the row leads with the window glyph button, names "(none)", shows no folder, and no process icon stands
  `Test: crates/next/sqyre-next-app/src/lib.rs::an_unbound_program_row_leads_with_the_window_glyph_and_no_folder`
- the one where Game's saved process icon is on disk and Game is bound to /games/farm → that saved icon leads the row instead of the window glyph
  `Test: crates/next/sqyre-next-app/src/lib.rs::running_program_leads_with_the_saved_process_icon_when_bound`
- the one where Zeta Farm and Alpha Fish windows are listed → the picker rows stand in the focuser's own order with Zeta above Alpha, not A–Z
  `Test: crates/next/sqyre-next-app/src/lib.rs::window_picker_keeps_the_window_lists_own_order`
- the one where the picker search is given "FRM" over Farm Game and Zeta Fish → Farm Game stays and Zeta Fish goes
  `Test: crates/next/sqyre-next-app/src/lib.rs::window_picker_filter_matches_case_folding_subsequence`
- the one where Farm Game, carrying its OS icon, is clicked in the picker → the draft holds /games/farm and Farm Game and is dirty until Save, the picker closes, the picked icon leads the row, and the folder labelled /games/farm appears
  `Test: crates/next/sqyre-next-app/src/lib.rs::window_picker_pick_sets_the_draft_binding`
- the one where Esc is pressed in the picker with "farm" typed → the picker closes and the draft is unchanged and clean
  `Test: crates/next/sqyre-next-app/src/lib.rs::window_picker_escape_closes_without_picking`
- the one where bound Game's Clear is clicked → the draft's path and title are empty and dirty, the leading icon is the window glyph again, and the folder is gone
  `Test: crates/next/sqyre-next-app/src/lib.rs::running_program_clear_empties_the_binding`
- the one where bound Game's folder, whose tooltip is /games/farm, is clicked → the revealer receives /games/farm and no problem stands at the row
  `Test: crates/next/sqyre-next-app/src/lib.rs::running_program_folder_reveals_the_bound_path`
- the one where revealing /games/farm fails → the attempting path is recorded and the failure is a problem at the row, with Game's list row marked too
  `Test: crates/next/sqyre-next-app/src/lib.rs::running_program_reveal_failure_is_reported_at_the_row`
- the one where Game's path is the package com.example.game, as Android bindings hold it → the folder is labelled with the package and clicking it hands that package unchanged to the revealer, for its App info screen
  `Test: crates/next/sqyre-next-app/src/lib.rs::running_program_android_package_reveals_as_app_info_path`
- the one where listing windows fails → the picker shows why, and the failure is also a problem at the row
  `Test: crates/next/sqyre-next-app/src/lib.rs::window_picker_list_failure_is_reported_at_the_row`
- the one where the bound path is a directory, then a file → the directory reveals itself and the file its parent folder; on Windows the file is selected instead
  `Test: crates/next/sqyre-next-adapters/src/files.rs::a_directory_reveals_itself_and_a_file_its_parent`
  `Test: crates/next/sqyre-next-adapters/src/files.rs::explorer_selects_a_file_and_opens_a_directory`

### Atlas members

- the one where an atlas member is disabled → the enabled-members walk excludes it, so the mover's neighbor layout skips it while the member stays in the atlas
  `Test: crates/next/sqyre-next-domain/src/program.rs::an_atlas_member_names_one_point_or_search_area`
- the one where atlas Grid already holds point Close, with a 1×1 search area Tiny also in the bucket → the add list offers Tiny and does not offer Close again
  `Test: crates/next/sqyre-next-app/src/lib.rs::atlas_candidates_offer_every_non_member_and_edit_opens_its_tab`
- the one where Edit is clicked on member point Close, then on candidate search area Tiny → the editor switches to the Points tab with Close selected, then to Search Areas with Tiny selected
  `Test: crates/next/sqyre-next-app/src/lib.rs::atlas_candidates_offer_every_non_member_and_edit_opens_its_tab`
- the one where Remove is clicked on member point Close → the draft loses the member and is dirty, the saved atlas keeps it until Save, and Close itself remains in the program afterwards
  `Test: crates/next/sqyre-next-app/src/lib.rs::atlas_member_remove_touches_only_the_draft`

### Search-area cells

- the one where a single cell is already selected and another cell is left-clicked → the clicked cell joins the selection and the first stays
  `Test: crates/next/sqyre-next-ui/src/test.rs::cell_canvas_left_click_adds_its_cell`
- the one where the cell canvas is right-dragged over rows 1–2, cols 1–3 of a full selection, then right-clicked on a remaining cell → the dragged rectangle is subtracted, and the clicked cell is removed
  `Test: crates/next/sqyre-next-ui/src/test.rs::cell_canvas_right_drag_subtracts_and_right_click_removes`
- the one where a cell drag grows out to row 2, col 3 then shrinks back to row 1, col 1, over a selection holding row 3, col 4 → only row 1, col 1 is added, the grown preview is dropped, and row 3, col 4 stays
  `Test: crates/next/sqyre-next-ui/src/test.rs::cell_canvas_shrinking_a_drag_drops_only_its_preview`
- the one where a ForEachCell reference to Game~Grid is the whole area and its Cells grid control is clicked twice → no canvas shows while whole, the picker opens on the whole 3×4 grid, and the second click returns the reference to the whole area
  `Test: crates/next/sqyre-next-ui/src/test.rs::grid_control_opens_and_closes_the_cell_picker`
- the one where cells are selected on the canvas → each selected cell paints its own stroke inside the cell
  `Test: crates/next/sqyre-next-ui/src/test.rs::cell_canvas_left_click_adds_its_cell`
- the one where Game's Inv search area has a saved image on disk and is selected in the Data Editor → its bytes reach the editor's canvas and the walk's cell-canvas geometry for the same area
  `Test: crates/next/sqyre-next-app/src/lib.rs::a_search_areas_saved_image_reaches_its_canvases`

### Masks

- the one where a circle mask and a rectangle mask are edited → the circle's base and height and the rectangle's radius are left unused, hidden and unchecked, their values kept
  `Test: crates/next/sqyre-next-domain/src/program.rs::a_mask_leaves_unused_what_its_shape_has_not`

### Overlay buttons

- the one where General has no hub yet (and a tampered one later) → seeding creates the hub with its locked brand face, re-seeding restores that face while keeping its stored position, and ordinary button creation still refuses the hub's name  
  `Test: crates/next/sqyre-next-persist/src/op/apply/tests.rs::the_hub_seeds_through_the_door_and_creation_still_refuses_its_name`
- the one where New Overlay Button is asked for in a program → it is made for the first macro without a button there; when every macro has one, nothing is created and the refusal is reported
  `Test: crates/next/sqyre-next-app/src/lib.rs::data_editor_overlay_button_names_first_free_macro`
- the one where Bake's overlay button, its stored position set, is pointed at Farm by choosing Farm in its form → the button is Farm's now, at the same stored position
  `Test: crates/next/sqyre-next-app/src/lib.rs::data_editor_overlay_button_names_first_free_macro`
- the one where Farm's overlay button form chooses Bake while Bake already has a button in the program → the rename-onto prompt asks first, and Cancel keeps both buttons unchanged
  `Test: crates/next/sqyre-next-app/src/lib.rs::overlay_button_pick_onto_a_taken_macro_asks_first`
- the one where the Quick Access Hub's Enabled box is unchecked and the button saved → the library holds it disabled and no hub reaches the overlay snapshot
  `Test: crates/next/sqyre-next-app/src/lib.rs::hub_button_can_be_disabled`

## Out of scope

- Launching the executable itself
- Choosing a different path than the one stored on the program
- Saved images for points
- A second grid that is not on the search area
- Stroke kind on other grids
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))
