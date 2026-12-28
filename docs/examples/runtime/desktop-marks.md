# Desktop marks: outlines and points drawn on the screen

## Story

While a recorder runs, Sqyre draws on the desktop itself: the search-area outline being dragged and the points a macro recording holds. It can also outline the place the window shows. While cells are picked, it fills the picked ones. They never take a click from the app underneath.

## Rules

- The search-area outline and the recorded-point markers are gold rectangles drawn by one surface per session: layer-shell surfaces on Wayland (X11 windows when the compositor has no layer-shell), X11 windows on X11, popups on Windows.
- While cells are picked, the outline goes around the block being dragged, else the whole search area, and every picked cell is filled edge to edge in see-through gold. Neighbouring cells are filled as one block, up to the marker limit of blocks. Where nothing blends windows (X11 without a compositor), a block is outlined instead.
- The outline and the recorded-point markers blink, half a second on and half a second off, covered or minimized as Sqyre may be. They start on, and start over when they change, so one that moves stays in sight. While the window pictures a place, in a form or a tooltip, the outline goes on and off together with the marker in the picture that opened or changed last. The rectangle being dragged out and the fill of picked cells do not blink.
- Both are click-through and topmost, so markers show on Wayland as the outline does.
- With the preview setting on, the outline goes around the point or search area being edited in the Data Editor, as its form has it, unsaved edits included. One under the pointer, in that list, in any picker of places (an action's, Match Check's search area) or in the prompt about a recording, comes first, on any page. There is none while a macro runs, a place is being recorded or Sqyre is hidden, nor for the area Screen Cap has selected, whose picture it would be in.

## Examples

- the one where a search area is rubber-banded, held, then released too small → four gold edges show once, the same rectangle again sends nothing, and the too-small release clears them  
  `Test: crates/sqyre-overlay/src/marks.rs::the_outline_sends_its_four_edges_once`
- the one where points are recorded, a thousand of them and then none → each point draws a gold square centered on it, capped at the marker limit, and clearing sends nothing
  `Test: crates/sqyre-overlay/src/marks.rs::markers_are_squares_on_the_points`
- the one where an outline goes out, comes back, goes out and is then moved → its edges are hidden, shown where they were, hidden, and shown at once in the new place
  `Test: crates/sqyre-overlay/src/marks.rs::a_blinking_outline_goes_out_and_comes_back`
- the one where a place is outlined at 0.1 s and points are recorded at 0.4 s and 1 s → the outline goes out at 0.6 s, and the markers stay on while points come in
  `Test: crates/sqyre-overlay/src/recording.rs::marks_blink_apart_and_say_when_they_change`
- the one where a place is outlined at 0 s, its tooltip opens at 0.7 s and Sqyre is then covered → the outline is out at 0.6 s, on at 0.71 s, out at 1.2 s with the tooltip's marker, and goes on blinking at that pace
  `Test: crates/sqyre-overlay/src/recording.rs::the_outline_blinks_with_the_picture_in_the_window`
- the one where an area is pointed at for over a second, and then another → the window says since when the first one's marker has blinked, the same time throughout, then a later one
  `Test: crates/sqyre-ui/src/test.rs::the_app_hears_since_when_the_newest_marker_blinks`
- the one where a marker joins one that started at another time → they go on and off together
  `Test: crates/sqyre-theme/src/blink.rs::a_marker_that_joins_another_goes_on_and_off_with_it`
- the one where a marker is watched for two seconds, then moves while it is out → on, off, on, off, then on at once
  `Test: crates/sqyre-theme/src/blink.rs::a_marker_goes_on_and_off_and_shows_while_it_moves`
- the one where nothing is marked and a pick shows its first marker, then three, then one → each is drawn as it comes, and only the two no longer used are put away  
  `Test: crates/sqyre-capture/src/marks.rs::only_marks_no_longer_used_are_parked`
- the one where a cell is filled and nothing blends windows → its four edges are drawn instead
  `Test: crates/sqyre-capture/src/marks.rs::a_wash_nothing_blends_is_outlined`
- the one where two neighbouring cells, one apart from them and one the grid no longer has are picked, and a drag reaches from the first to the second → the outline is around both cells, one fill covers the two and another the third; before the drag the outline is around the whole area
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::a_cells_pick_outlines_the_block_and_fills_the_picked`
- the one where a search area is being edited and the pointer moves onto another → the outline follows the edit before it is saved, then goes around the other one
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::the_edited_place_is_outlined_and_the_one_under_the_pointer_first`
- the one where a point is selected and Sqyre is hidden, or Screen Cap opens → a square on the point, then no outline
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_point_is_outlined_and_nothing_is_while_it_would_be_in_the_way`
- the one where the pointer is on an option of an action's point picker → that point is outlined, until the pointer leaves
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_pickers_option_under_the_pointer_is_outlined`
- the one where the pointer is on a search area in Match Check's picker → that area is outlined, until the picker closes
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::match_checks_area_under_the_pointer_is_outlined`

## Out of scope

- What each recorder does with its keys and clicks: [ui/recording-input.md](../ui/recording-input.md)
- Overlay buttons and the Quick Access hub: [overlay-buttons.md](overlay-buttons.md)
