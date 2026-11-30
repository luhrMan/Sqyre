# Search-area cell pick adds and removes rectangles

The grid is the search area's rows and columns. The background is the saved example at `images/SearchAreas/{program}/{name}.png`. A name click on a search area still selects the whole rectangle; the grid control opens this picker.

## Rules

- Left click adds that cell. Left drag unions every cell in the rectangle with the cells already selected.
- Right click removes that cell. Right drag subtracts every cell in the rectangle.
- A drag is applied to the set from when the pointer went down. Shrinking the rectangle drops only cells that belonged to the larger preview.
- Each selected cell paints its own selection stroke inside the cell.

## Examples

- the one where a drag grows and then shrinks → cells outside the rectangle stay selected, and cells that were only in the larger preview do not  
  `Test: crates/sqyre-app/src/pickers/collection_cell.rs::drag_union_keeps_cells_outside_and_shrinks`
- the one where a right-drag covers part of the selection → only cells inside that rectangle are removed  
  `Test: crates/sqyre-app/src/pickers/collection_cell.rs::right_drag_removes_only_the_rectangle`
- the one where two cells are selected → each cell's selection stroke stays inside that cell  
  `Test: crates/sqyre-app/src/pickers/collection_cell.rs::disjoint_cells_each_stroke_inside`

## Questions

_(none)_

## Out of scope

- Stroke kind on other grids (see [cell-strokes.md](cell-strokes.md))
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))
