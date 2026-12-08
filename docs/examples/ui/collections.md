# Collections: atlas members and search-area cells

## Story

A collection picks out parts of the catalog: an atlas collects search areas and points from the active resolution bucket, and a search-area cell pick collects cells of one search area's grid. Editing a collection changes only the collection; what it refers to stays in the catalog.

## Rules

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

## Examples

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

## Out of scope

- Saved images for points
- A second grid that is not on the search area
- Stroke kind on other grids (see [spacing-roles.md](spacing-roles.md))
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))

## Implementation note (not acceptance criteria)

The cell picker's background is `images/SearchAreas/{program}/{name}.png`.
