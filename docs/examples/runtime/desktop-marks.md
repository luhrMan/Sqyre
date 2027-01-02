# Desktop marks: outlines and points drawn on the screen

## Story

While a recorder runs, Sqyre draws on the desktop itself: the search-area outline being dragged and the points a macro recording holds. It also outlines the places the window shows. While cells are picked, it fills the picked ones. They never take a click from the app underneath.

## Rules

- The search-area outline and the recorded-point markers are rectangles in the accent colour, or the marks' own ([../ui/settings-preferences.md](../ui/settings-preferences.md)), drawn by one surface per session: layer-shell surfaces on Wayland (X11 windows when the compositor has no layer-shell), X11 windows on X11, popups on Windows.
- While cells are picked, the outline goes around the block being dragged, else the whole search area, and every picked cell is filled edge to edge in that colour, see-through. Neighbouring cells are filled as one block, up to the marker limit of blocks. Where nothing blends windows (X11 without a compositor), a block is outlined instead.
- The outline and the recorded-point markers blink, half a second on and half a second off, covered or minimized as Sqyre may be. They start on, and start over when they change, so one that moves stays in sight. While the window pictures a place, in a form or a tooltip, the outlines go on and off together with the marker in the picture that opened or changed last. The rectangle being dragged out and the fill of picked cells do not blink.
- Both are click-through and topmost, so markers show on Wayland as the outline does.
- With the preview setting on, as it is at first, every place being edited is outlined: the point or search area in the Data Editor's form, each member of an atlas, and each point and search area that the action in the open form, or the default of an action type, names. They are where the form has them, unsaved edits included.
- What is under the pointer comes first, on any page, and everything that names a place counts: a row in the Data Editor's lists, a row of the action tree, a field and its picker, an option, an atlas member, a find in the palette, a row of the prompt about a recording. All the places it names are outlined. An overlay button's row outlines the button where it is drawn; the button being edited is on the desktop itself and has none.
- A find in the Logs window that is pointed at or kept comes after what is under the pointer and before what is edited.
- There are no such outlines while a macro runs, a place is being recorded or Sqyre is hidden, nor for the area Screen Cap has selected, whose picture they would be in. A variable, a place that is not there and one on a monitor that is not connected have none. No more are drawn than the marker limit allows.

## Examples

- the one where a search area is rubber-banded, held, then released too small → four edges show once, the same rectangle again sends nothing, and the too-small release clears them  
  `Test: crates/sqyre-overlay/src/marks.rs::the_outline_sends_its_four_edges_once`
- the one where a place is marked and the colour changes → the marks open again in the new colour  
  `Test: crates/sqyre-overlay/src/recording.rs::marks_open_in_the_colour_they_are_given`
- the one where points are recorded, a thousand of them and then none → each point draws a square centered on it, capped at the marker limit, and clearing sends nothing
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
- the one where a search area's form is open and another row in the list is pointed at, then the left panel opens → the other area is outlined both times
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_list_row_beside_the_open_form_is_outlined`
- the one where a point is selected and Sqyre is hidden, or Screen Cap opens → a square on the point, then no outline
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_point_is_outlined_and_nothing_is_while_it_would_be_in_the_way`
- the one where the pointer is on an option of an action's point picker → that point is outlined, until the pointer leaves
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::a_pickers_option_under_the_pointer_is_outlined`
- the one where the pointer is on a search area in Match Check's picker → that area is outlined, until the picker closes
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::match_checks_area_under_the_pointer_is_outlined`
- the one where two places and one too small to draw are outlined, then a thousand → the two show together, go out and come back together; then as many as the marker limit allows
  `Test: crates/sqyre-overlay/src/marks.rs::several_places_are_outlined_at_once`
- the one where the pointer is on an option, an atlas member, a point's box, and an action that names a point and an area → each tells its place, the action both
  `Test: crates/sqyre-ui/src/test.rs::whatever_names_a_place_tells_it_while_pointed_at`
- the one where an Image Search is given an area in its form, a Mouse Move a point, and then something that names both is pointed at → each form's place is outlined before it is saved, then the two together
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::an_actions_places_are_outlined_while_it_is_edited_or_pointed_at`
- the one where atlas Grid is pointed at, then opened and given another member → its one member is outlined, then both
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::an_atlases_members_are_outlined_together`
- the one where an overlay button's row is pointed at, then the button is edited → it is outlined where it is drawn, then not
  `Test: crates/sqyre-app/src/preview_outline/tests.rs::an_overlay_button_is_outlined_when_pointed_at`

## Out of scope

- What each recorder does with its keys and clicks: [ui/recording-input.md](../ui/recording-input.md)
- Overlay buttons and the Quick Access hub: [overlay-buttons.md](overlay-buttons.md)
