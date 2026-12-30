# Action logs: what each action did

## Story

Each action's log is one list of what it did, attempt by attempt: its text, the images it looked at, and what it found, each find shown on its image and on the desktop.

## Rules

- The logs are the last run's: starting any macro empties them, and the live variables, first.
- Each attempt is a group; what came before the first attempt is "Start". Only Start and the latest attempt are open at first.
- An image is saved unmarked; the log draws its finds and marks on it wherever it is shown (a thumbnail, its tooltip, the zoom view), the hovered or selected find on top. Hovering a thumbnail shows it larger; clicking it opens the zoom view. A log opens with every image whole.
- Each find is a row under its finds line. Hovering it outlines it on the desktop ([desktop-marks.md](../runtime/desktop-marks.md)); selecting it keeps the outline.

## Examples

- the one where First runs, then Second → First's log is empty and its variables are gone  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_run_starts_with_an_empty_log_and_no_variables_and_forgets_its_templates`
- the one where a run logs an attempt with a find → the Logs window shows the attempt's lines open, the find row pins on click, collapsing the attempt hides its lines, and Clear empties the log  
  `Test: crates/sqyre-app/src/logs/tests.rs::logs_window_sections_finds_and_clear`
- the one where a run logs lines before its first attempt, then Attempt 1, then Attempt 2 → Start and Attempt 2 start open and Attempt 1 starts collapsed
  `Test: crates/sqyre-app/src/logs/tests.rs::logs_window_only_start_and_the_latest_attempt_start_open`
- the one where a logged image's thumbnail is clicked → the image expands to its zoom view in the Logs window
  `Test: crates/sqyre-app/src/logs/tests.rs::logs_image_click_expands_it`
- the one where an image is zoomed in, another action's log is opened, then the first again → the images of both are whole
  `Test: crates/sqyre-app/src/logs/tests.rs::a_log_opens_with_its_images_unzoomed`
- the one where a logged image's thumbnail, then its find row, is hovered → the tooltip shows the image with its marks, the hovered find on top and its screen rect in words, and leaves with the hover
  `Test: crates/sqyre-app/src/logs/tests.rs::logs_hover_shows_the_image_tooltip`
- the one where a 720×540 logged image is painted for hover → it fits the 450×337.5 hover box, larger than its thumbnail fit
  `Test: crates/sqyre-ui/src/test.rs::log_hover_image_paints_at_the_hover_box`
- the one where a logged find row is hovered, then pinned and hovered away from → while hovered it is the outlined find and its rect rides the image row as the zoom view's hot stroke; pinned, both stay after the hover leaves
  `Test: crates/sqyre-app/src/logs/tests.rs::hovering_a_find_outlines_it_and_marks_it_in_the_zoom`

## Out of scope

- How a run writes its log (see [search-detection.md](../runtime/search-detection.md))
