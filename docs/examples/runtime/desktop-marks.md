# Desktop marks: outlines and points drawn on the screen

## Story

While a recorder runs, Sqyre draws on the desktop itself: the search-area outline being dragged and the points a macro recording holds. It can also outline the place the window shows. They never take a click from the app underneath.

## Rules

- The search-area outline and the recorded-point markers are gold rectangles drawn by one surface per session: layer-shell surfaces on Wayland (X11 windows when the compositor has no layer-shell), X11 windows on X11, popups on Windows.
- While cells are picked, the outline goes around the block being dragged, else the whole search area, and a marker stands on the middle of each picked cell (up to the marker limit).
- Both are click-through and topmost, so markers show on Wayland as the outline does.
- With the preview setting on, the outline goes around the point or search area being edited in the Data Editor, as its form has it, unsaved edits included. One under the pointer, in that list or in an action's picker, comes first. There is none while a macro runs, a place is being recorded or Sqyre is hidden, nor on Screen Cap, whose picture it would be in.

## Examples

- the one where a search area is rubber-banded, held, then released too small → four gold edges show once, the same rectangle again sends nothing, and the too-small release clears them  
  `Test: crates/sqyre-overlay/src/marks.rs::the_outline_sends_its_four_edges_once`
- the one where points are recorded, a thousand of them and then none → each point draws a gold square centered on it, capped at the marker limit, and clearing sends nothing
  `Test: crates/sqyre-overlay/src/marks.rs::markers_are_squares_on_the_points`
- the one where nothing is marked and a pick shows its first marker, then three, then one → each is drawn as it comes, and only the two no longer used are put away  
  `Test: crates/sqyre-capture/src/linux/wayland/marks.rs::only_marks_no_longer_used_are_parked`
- the one where one cell is picked and a drag from it reaches the next → the outline is around both cells and one marker is on the picked cell; before the drag the outline is around the whole area
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::a_cells_pick_outlines_the_block_and_marks_the_picked`
- the one where a search area is being edited and the pointer moves onto another → the outline follows the edit before it is saved, then goes around the other one
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::the_edited_place_is_outlined_and_the_one_under_the_pointer_first`
- the one where a point is selected and Sqyre is hidden, or Screen Cap opens → a square on the point, then no outline
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_point_is_outlined_and_nothing_is_while_it_would_be_in_the_way`
- the one where the pointer is on an option of an action's point picker → that point is outlined, until the pointer leaves
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_pickers_option_under_the_pointer_is_outlined`

## Out of scope

- What each recorder does with its keys and clicks: [ui/recording-input.md](../ui/recording-input.md)
- Overlay buttons and the Quick Access hub: [overlay-buttons.md](overlay-buttons.md)
