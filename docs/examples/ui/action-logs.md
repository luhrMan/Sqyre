# Action logs window lays out image cards responsively

## Story

Per-action log window shows text / image / item entries with a card grid that grows columns as the floater widens.

## Rules

- Few item cards keep a max card width (do not stretch a single card across the pane).
- Many items wrap onto additional rows at the same card size.
- Widening the window adds columns before stretching cards.
- Text, image and finds entries are `ListView` rows in log order; item cards
  stay in the grid below them.
- Each attempt section is a group; the lead-in before the first attempt is
  "Start". Only Start and the latest attempt open by default; clearing the log
  drops section toggles.
- Logged images are stored unmarked; the window paints every mark. An image
  (row thumbnail, hover preview, item step, zoom view) strokes each of its
  finds and annotations at rest, and the hovered / pinned find highlighted on
  top. Hover previews it larger, click opens the zoom view.
- Each find is a row under its finds line. Hover shows its context and outlines
  it on the desktop; click pins it (the row stays selected), click again unpins.

## Examples

- the one where few pipeline items are logged → cards stay at max width  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::few_items_stay_at_max_card_width`
- the one where many items are logged → cards fill the row and wrap  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::many_items_fill_row_and_wrap`
- the one where the window is wider → another column appears  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::wider_window_adds_columns`
- the one where a find row is clicked → it is pinned; clicked again → unpinned  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::clicking_a_find_row_pins_it_and_again_unpins`
- the one where an image carries a find and an OCR word → both are stroked at
  rest; pinning the find highlights only it  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::image_row_strokes_every_mark_and_highlights_the_hot_find`
- the one where an image search finds a match → its "Where found" step is
  the capture with no boxes drawn in  
  `Test: crates/sqyre-executor/src/search/tests/image.rs::image_search_where_found_step_is_the_unmarked_capture`
- the one where an image search logs a match crop → the crop carries the
  match rect as a mark pointing at the find  
  `Test: crates/sqyre-executor/src/search/tests/image.rs::image_search_crop_step_carries_its_match_mark`
- the one where OCR reads words → its word-box image is the unmarked OCR
  input with one mark per word  
  `Test: crates/sqyre-executor/src/search/tests/ocr.rs::ocr_writes_text_and_target_coords`
- the one where an image row is clicked → the zoom view opens  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::clicking_an_image_row_opens_the_zoom_view`
- the one where two attempts are logged → only the latest is open  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::only_the_latest_attempt_opens_by_default`
- the one where section labels repeat or contain `/` → groups stay flat and unique  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::section_paths_are_unique_and_flat`

## Out of scope

- Esc cascade for inspect / zoom / search (interaction; see keyboard-focus.md)
- Desktop outline feed while hovering finds
