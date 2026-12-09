# Data Editor forms: running program, collections, overlay buttons, and deletes

## Story

The program form identifies a bound app with one icon, and the folder opens that process path in the platform file manager.

A collection picks out parts of the catalog: an atlas collects search areas and points from the active resolution bucket, and a search-area cell pick collects cells of one search area's grid. Editing a collection changes only the collection; what it refers to stays in the catalog.

An overlay button belongs to a program and starts one macro. It is named after that macro, so a program has at most one button per macro, and it follows the macro when the macro is renamed or deleted.

## Rules

### Running program

- The running-program row has one leading icon. A loaded process icon is that icon; otherwise it is the window glyph. Clicking it opens the window picker.
- The folder glyph is shown only when a process path is set. Its tooltip is that path.
- Clicking the folder opens the file manager at the tooltip path. A directory opens itself. A file opens the folder that contains it; Windows Explorer selects the file.
- On Android the tooltip path is the app package. The folder opens that package's system App info screen.

### Atlas members

- A point and a search area may share a name; their kind keeps them apart.
- The add list includes every search area and every point in the active bucket that is not already a member, including 1×1 areas.
- Edit opens Search Areas for a search-area member and Points for a point.
- A disabled member ([lists.md](lists.md)) is skipped by neighbor arrows.
- Delete removes that member from the atlas draft. The search area or point remains.

### Search-area cells

- The grid is the search area's rows and columns over its saved example image. A name click on a search area still selects the whole rectangle; the grid control opens the cell picker.
- Left click adds a cell and left drag unions the dragged rectangle with the selection; right click removes a cell and right drag subtracts the rectangle.
- A drag works on the selection from when the pointer went down ([dismissal.md](dismissal.md)): shrinking the rectangle drops only cells that belonged to the larger preview.
- Each selected cell paints its own selection stroke inside the cell.

### Overlay buttons

- Overlay buttons are stored in their program. A button's name is the macro it starts.
- A program has at most one button per macro. New Overlay Button picks the first macro without a button in the selected program; when every macro has one, nothing is created and the banner says so.
- Choosing another macro in the form renames the button. A macro that already has a button in that program cannot be chosen.
- Renaming a macro (in its name field or the YAML Macro Builder) renames its buttons in every program. Deleting a macro deletes them; the delete confirm names the programs whose button goes too.
- Deleting a point or a search area clears it from the buttons that use it (as button position or visibility-gate area).
- The Quick Access Hub is a button in the General program. It is created with General and cannot be deleted; it can be disabled.
- No macro may be named "Quick Access Hub". Renaming onto it is rejected; a new or imported macro asking for it gets "Quick Access Hub 2".

### Delete confirm

- Deleting a program or entity clears every reference to it: macro fields and tags, atlas members, item masks, overlay button points and gate areas, and hotkey tag filters.
- The confirm lists each reference it will clear before anything changes, as "holder — field". Past twelve lines it says how many more there are.

## Examples

### Running program

- the one where no process icon is loaded → a single window glyph is the picker, and there is no folder  
  `Test: crates/sqyre-ui/src/data_editor/forms/programs.rs::unbound_row_has_one_window_glyph`
- the one where a process icon is loaded → that icon replaces the window glyph, and the folder is present  
  `Test: crates/sqyre-ui/src/data_editor/forms/programs.rs::process_icon_replaces_the_window_glyph`
- the one where the folder is clicked → the row asks to open the path shown in its tooltip  
  `Test: crates/sqyre-ui/src/data_editor/forms/programs.rs::folder_click_reveals_the_tooltip_path`
- the one where the window glyph is clicked → the row asks to pick a window  
  `Test: crates/sqyre-ui/src/data_editor/forms/programs.rs::window_glyph_click_picks_a_window`
- the one where the path is a file → Linux opens the parent directory and Windows selects the file  
  `Test: crates/sqyre-persist/src/settings/paths.rs::file_manager_directory_opens_a_directory_and_a_files_parent`  
  `Test: crates/sqyre-persist/src/settings/paths.rs::explorer_selects_a_file_and_opens_a_directory`

### Atlas members

- the one where a 1×1 search area and a point are both not yet members → both appear in the add list  
  `Test: crates/sqyre-ui/src/data_editor/forms/collections.rs::one_by_one_area_and_point_are_both_addable`
- the one where the member menu is open → Edit, Disable, and Delete are offered  
  `Test: crates/sqyre-ui/src/data_editor/forms/collections.rs::atlas_member_menu_offers_edit_disable_and_delete`
- the one where a member is disabled → the row says disabled and the menu offers Enable  
  `Test: crates/sqyre-ui/src/data_editor/forms/collections.rs::disabled_atlas_member_is_labeled_and_offers_enable`
- the one where Delete is chosen → that member leaves the draft and the search area or point stays  
  `Test: crates/sqyre-ui/src/data_editor/forms/collections.rs::delete_removes_atlas_member_from_the_draft`
- the one where Edit is chosen on a search-area member → the editor switches to Search Areas  
  `Test: crates/sqyre-ui/src/data_editor/forms/collections.rs::edit_atlas_member_opens_the_search_area_tab`

### Search-area cells

- the one where a drag grows and then shrinks → cells outside the rectangle stay selected, and cells that were only in the larger preview do not  
  `Test: crates/sqyre-ui/src/pickers/collection_cell.rs::drag_union_keeps_cells_outside_and_shrinks`
- the one where a right-drag covers part of the selection → only cells inside that rectangle are removed  
  `Test: crates/sqyre-ui/src/pickers/collection_cell.rs::right_drag_removes_only_the_rectangle`
- the one where two cells are selected → each cell's selection stroke stays inside that cell  
  `Test: crates/sqyre-ui/src/pickers/collection_cell.rs::disjoint_cells_each_stroke_inside`

### Overlay buttons

- the one where buttons are stored in two programs → each takes its program and an id from where it is stored  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::buttons_take_their_program_and_id_from_where_they_are_stored`
- the one where a program already has a button for its first macro → New Overlay Button uses the next macro; once every macro has a button, New adds nothing  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::new_overlay_button_takes_the_first_macro_without_one`
- the one where a macro with buttons in two programs is renamed and then deleted → both buttons are renamed, then both are deleted  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::macro_rename_and_delete_follow_to_every_program`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::rename_and_delete_carry_the_macros_overlay_buttons`
- the one where a macro with buttons in two programs is about to be deleted → the confirm names both programs  
  `Test: crates/sqyre-ui/src/macro_page/list.rs::delete_confirm_lists_the_programs_whose_button_goes_too`
- the one where a point a button sits on is deleted → the button's point is cleared and the change is reported  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::deleting_a_point_clears_button_refs_and_reports_them`  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::on_delete_point_clears_overlay_refs_and_selection`
- the one where General is seeded → it has the Quick Access Hub, and deleting the hub fails  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::the_hub_is_seeded_into_general_and_cannot_be_deleted`
- the one where a macro is renamed to "Quick Access Hub" → the rename is rejected; an imported macro of that name is saved as "Quick Access Hub 2"  
  `Test: crates/sqyre-validate/src/lib.rs::macro_names_may_not_take_the_hub_name`  
  `Test: crates/sqyre-ui/src/macro_page/meta.rs::rename_rejects_empty_and_duplicate`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::added_macros_skip_the_hub_name`

### Delete confirm

- the one where a point used by a macro and an overlay button is about to be deleted → the confirm lists both, and nothing changes until Delete  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::delete_confirm_lists_what_the_delete_clears`  
  `Test: crates/sqyre-persist/src/programs/mod.rs::delete_preview_reports_what_a_delete_clears_and_changes_nothing`
- the one where the confirm is shown → it paints its reference lines  
  `Test: crates/sqyre-ui/src/data_editor/dialogs.rs::draw_confirm_paints_without_data_editor`

## Out of scope

- Launching the executable itself
- Choosing a different path than the one stored on the program
- Saved images for points
- A second grid that is not on the search area
- Stroke kind on other grids
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))
