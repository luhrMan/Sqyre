# Search detection (Image Search, OCR, Find Pixel)

## Story

Authors get one wait/branch story across detection kinds; searches stay region-first and skip wasted match work when the frame did not change.

## Rules

- Image Search, OCR, and Find Pixel wait, time out, retry and stop identically. Only their latency differs (OCR stays heavier).
- The author's wait choice is **Once** | **Until appears** | **Until disappears**; repeat-as-loop is an advanced option of the same wait. The wait's fields the choice does not use are unused ([action-tree.md](../ui/action-tree.md#unused-fields)).
- An empty X, Y or text output writes nothing ([action-tree.md](../ui/action-tree.md#saved-values)).
- After a wait times out, one final search runs.
- A capture or resolve failure is a miss (logged, then retried), not an abort of the macro.
- A blank detection action searches `General~Monitor 1 Center Square`: a centered square covering 25% of monitor 1's area.
- A search reuses the last result when the frame and region have not changed, and takes a fresh frame after input that may have changed the screen.
- Find Pixel's target colour is a colour (`#RRGGBB`, `#RGB` or `#AARRGGBB`, with or without `#`, any case; saved as `rrggbb`) or one `{variable}` whose value is a colour when the search runs; a value that is not one is a run error. Other text is reported by validation, saving included.

## Examples

- the one where a blank Image Search / OCR / Find Pixel is created → search area is `General~Monitor 1 Center Square`  
  `Test: crates/sqyre-domain/src/action/blank.rs::blank_detection_kinds_seed_move_to_match`
- the one where General is seeded for 1920×1080 → `Monitor 1 Center Square` is the centered 720×720 (25% area) rect  
  `Test: crates/sqyre-persist/src/programs/seed_general.rs::seeds_single_monitor_geometry`
- the one where center-square side is derived from monitor size → area is exactly one quarter of `w·h`  
  `Test: crates/sqyre-persist/src/programs/seed_general.rs::center_quarter_square_covers_quarter_area`
- the one where a Find Pixel colour is "#FFF", "#00ffffff", "{Shade}", "red" or "#{Shade}" → the first two are white, saved as `ffffff`; the third is a variable; the last two are kept as written  
  `Test: crates/next/sqyre-next-domain/src/color.rs::a_colour_is_a_literal_or_one_variable`  
  `Test: crates/next/sqyre-next-domain/src/color.rs::colour_wire_round_trip`
- the one where a Find Pixel colour is "green" or "#{Shade}" → validation reports Target color, saving included; "0f0" and "{Shade}" pass  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::a_colour_is_a_literal_or_one_variable`
- the one where wait/repeat polls see the same frame token + rect → prior hits are reused without re-matching  
  `Test: crates/sqyre-executor/src/search/common.rs::frame_memo_tests::reuses_result_when_token_and_rect_match`
- the one where Image Search wait-until arms after a miss → the shared shell logs wait intent once  
  `Test: crates/sqyre-executor/src/search/tests/image.rs::image_search_wait_until_found_retries_then_succeeds`

## Out of scope

- Match / OCR / pixel algorithm internals, bench budgets, and cache eviction (see the `search-timing-consistency` skill)
- Portal / Wayland capture backend specifics
