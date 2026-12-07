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
- An image row shows a thumbnail with the hovered / pinned find marks; hover
  previews it larger, click opens the zoom view.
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
- the one where an image row is clicked → the zoom view opens  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::clicking_an_image_row_opens_the_zoom_view`
- the one where two attempts are logged → only the latest is open  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::only_the_latest_attempt_opens_by_default`
- the one where section labels repeat or contain `/` → groups stay flat and unique  
  `Test: crates/sqyre-ui/src/action_logs_ui/mod.rs::section_paths_are_unique_and_flat`


## Out of scope

- Esc cascade for inspect / zoom / search (interaction; covered by focus-layers helpers)
- Desktop outline feed while hovering finds
