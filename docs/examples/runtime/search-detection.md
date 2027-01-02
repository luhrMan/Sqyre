# Search detection (Image Search, OCR, Find Pixel)

## Story

Authors get one wait/branch story across detection kinds; searches stay region-first and skip wasted match work when the frame did not change.

## Rules

- Image Search, OCR, and Find Pixel wait, time out, retry and stop identically. Only their latency differs (OCR stays heavier).
- The author's wait choice is **Once** | **Until appears** | **Until disappears**; repeat-as-loop is an advanced option of the same wait. The wait's fields the choice does not use are unused ([action-tree.md](../ui/action-tree.md)).
- An empty X, Y or text output writes nothing ([action-tree.md](../ui/action-tree.md#saved-values)).
- After a wait times out, one final search runs.
- With only some cells of a search area selected, every search finds only what lies in those cells. OCR sees the others as white.
- A capture or resolve failure is a miss (logged, then retried), not an abort of the macro.
- An OCR action without text recognition installed is an error that ends the run, not a miss ([settings-preferences.md](../ui/settings-preferences.md#optional-downloads)).
- A blank detection action searches `General~Monitor 1 Center Square`: a centered square covering 25% of monitor 1's area.
- A search reuses the last result when the frame and region have not changed, and takes a fresh frame after input that may have changed the screen.
- An Image Search looks for its items, or for one item in its grid cells, at the same time. Finds, claimed cells and log lines are as if it had looked for them one after another.
- A stop ends an Image Search before its next icon. What it had not finished is neither a find nor a miss: no branch runs.
- An item's mask leaves its circle or rectangle out of every icon variant when matching or, inverse, keeps only that. Image Search, Match Check and an overlay button's Show when found read the same mask alike, and an edited mask counts from the next search.
- A mask's centre and size are percentages of the icon, a circle's radius of the icon's shorter side; the mask is mirrored with an icon that is searched for mirrored. A shape without size covers nothing.
- An icon its mask leaves nothing of is not searched for. The reason is logged, once per Image Search that runs; Match Check shows it.
- A search looks for an image as it was last saved: a new picture saved over an old one is the one the next search uses.
- With "appear in detection" off, overlay buttons are hidden for the whole run, and no search answers from a frame taken before they went. With it on, a search sees them as they are on screen.
- Find Pixel's target colour is a colour (`#RRGGBB`, `#RGB` or `#AARRGGBB`, with or without `#`, any case; saved as `rrggbb`) or one `{variable}` whose value is a colour when the search runs; a value that is not one is a run error. Other text is reported by validation, saving included.

## Examples

- the one where an icon is searched for, then another picture is saved over it → the next search looks for the new picture  
  `Test: crates/sqyre-vision/src/ports/search_tests.rs::a_replaced_icon_is_searched_for_once_the_old_one_is_forgotten`  
  `Test: crates/sqyre-app/src/tests.rs::a_library_change_forgets_the_searched_templates`
- the one where an icon's masked part looks different on the screen, then its kept part, for a circle and a rectangle, inverse or not, mirrored or not → the first is found and the second is not  
  `Test: crates/sqyre-vision/src/search/tests.rs::a_masked_search_compares_only_what_the_mask_keeps`  
  `Test: crates/sqyre-domain/src/mask.rs::a_mask_leaves_out_its_shape_or_inverse_keeps_only_it`
- the one where Gem has the mask Round → an Image Search, Match Check and an overlay button each search with Round  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_masked_item_is_searched_with_its_mask_and_skipped_when_nothing_is_left`  
  `Test: crates/sqyre-app/src/data/tools/tests.rs::match_check_looks_through_the_items_mask`  
  `Test: crates/sqyre-overlay/src/gate_poll.rs::a_target_is_searched_with_its_items_mask`
- the one where a mask is made inverse between two searches → the second search uses it inverse  
  `Test: crates/sqyre-vision/src/search/tests.rs::an_edited_mask_is_used_by_the_next_search`
- the one where Gem's mask leaves nothing of its Original icon and an Image Search looks twice → the reason is in the log once, and Gem's other variant is still looked for  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_masked_item_is_searched_with_its_mask_and_skipped_when_nothing_is_left`
- the one where a mask's shape has no size → the search is the one without a mask; inverse, nothing is left to look for  
  `Test: crates/sqyre-vision/src/search/tests.rs::a_mask_that_leaves_nothing_is_an_error_and_one_that_leaves_all_is_none`
- the one where a Find Pixel colour is "#FFF", "#00ffffff", "{Shade}", "red" or "#{Shade}" → the first two are white, saved as `ffffff`; the third is a variable; the last two are kept as written  
  `Test: crates/sqyre-domain/src/color.rs::a_colour_is_a_literal_or_one_variable`  
  `Test: crates/sqyre-domain/src/color.rs::colour_wire_round_trip`
- the one where a colour is "é1", which has as many bytes as "#123" has digits → it is no colour, like any other text  
  `Test: crates/sqyre-domain/src/color.rs::a_colour_is_read_in_each_spelling`
- the one where a Find Pixel colour is "green" or "#{Shade}" → validation reports Target color, saving included; "0f0" and "{Shade}" pass  
  `Test: crates/sqyre-validate/src/lib.rs::a_colour_is_a_literal_or_one_variable`
- the one where an Image Search, an OCR and a Find Pixel each wait up to half a second, 100 ms apart, for a target that never shows → each sleeps five times and looks six times: once, four times waiting, once after the time out  
  `Test: crates/sqyre-executor/src/detect/tests.rs::the_three_searches_wait_and_time_out_alike`
- the one where a Find Pixel's target shows only at the look after its wait timed out → that last look finds it and the branch runs  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_timed_out_wait_looks_once_more`
- the one where a find's Y output is left empty → X is written and no variable without a name is  
  `Test: crates/sqyre-executor/src/detect/tests.rs::an_empty_output_writes_nothing`
- the one where the first two captures fail, or the search area names an unset variable → each is a "Miss" in the log, the wait looks again, and the macro does not stop  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_capture_or_resolve_failure_is_a_logged_miss_and_is_retried`
- the one where a blank Find Pixel runs → it captures General's Monitor 1 Center Square  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_blank_detection_searches_the_general_center_square`
- the one where General seeds on a 1920x1080 monitor → its Center Square is the centered 720-sided square, a quarter of the monitor
  `Test: crates/sqyre-app/src/seed.rs::the_seeded_center_square_covers_a_quarter_of_the_monitor`
- the one where a loop runs one Find Pixel twice with no input between, then with a Move between → the second look reuses the first frame's finds, then takes a fresh frame  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_search_reuses_an_unchanged_frame_and_input_takes_a_fresh_one`
- the one where cells 1 and 3 of a row are selected → OCR and Find Pixel do not see cell 2, and a match reported there does not count; with cells 1 to 3 selected they see all of it  
  `Test: crates/sqyre-executor/src/detect/tests.rs::ocr_and_find_pixel_leave_out_the_cells_between_the_selected_ones`
- the one where text recognition is not installed → the run ends at the OCR action with an error, and its else branch does not run  
  `Test: crates/sqyre-executor/src/detect/tests.rs::an_ocr_without_text_recognition_ends_the_run_instead_of_missing`
- the one where the first of two items is found in the first of two cells → the second item is looked for only in the other cell  
  `Test: crates/sqyre-executor/src/detect/tests.rs::over_cells_a_found_block_claims_its_cells`
- the one where an item two cells wide shows in blocks that share a cell → one find, the first block  
  `Test: crates/sqyre-executor/src/detect/tests.rs::blocks_of_one_item_that_share_a_cell_are_one_find`
- the one where twenty items are searched for and the last is done first → they are logged in the action's order  
  `Test: crates/sqyre-executor/src/detect/tests.rs::items_searched_at_once_are_logged_and_found_in_their_order`
- the one where the run is stopped while the first of forty cells is searched → the cells not begun are not searched, and the else branch does not run  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_stop_during_an_image_search_ends_it_before_the_other_cells`
- the one where the run is stopped during a search that waits until its target is gone → the target does not count as gone  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_stop_during_a_wait_until_gone_is_not_the_target_gone`
- the one where "appear in detection" is turned off, then on → the hiding and the capture each learn of it once per change
  `Test: crates/sqyre-app/src/overlay/tests.rs::a_settings_change_pushes_detection_exactly_once`
  `Test: crates/sqyre-app/src/overlay/tests.rs::appear_in_detection_reaches_the_capturer_once_per_change`
- the one where a Find Pixel's colour is "{Shade}" and Shade holds "red" → the run fails at that action  
  `Test: crates/sqyre-executor/src/detect/tests.rs::a_colour_variable_that_holds_no_colour_is_a_run_error`
- the one where a detection's wait choice leaves its seconds and interval unused → those fields are unchecked until the mode uses them
  `Test: crates/sqyre-validate/src/lib.rs::ignored_fields_are_unchecked_until_their_mode_uses_them`

## Out of scope

- Match / OCR / pixel algorithm internals, bench budgets, and cache eviction
- Portal / Wayland capture backend specifics
