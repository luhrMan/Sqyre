# Search detection (Image Search, OCR, Find Pixel)

## Story

Authors get one wait/branch story across detection kinds; searches stay region-first and skip wasted match work when the frame did not change.

## Rules

- Image Search, OCR, and Find Pixel wait, time out, retry and stop identically. Only their latency differs (OCR stays heavier).
- The author's wait choice is **Once** | **Until appears** | **Until disappears**; repeat-as-loop is an advanced option of the same wait.
- After a wait times out, one final search runs.
- A capture or resolve failure is a miss (logged, then retried), not an abort of the macro.
- A blank detection action searches `General~Monitor 1 Center Square`: a centered square covering 25% of monitor 1's area.
- A search reuses the last result when the frame and region have not changed, and takes a fresh frame after input that may have changed the screen.

## Examples

- the one where a blank Image Search / OCR / Find Pixel is created → search area is `General~Monitor 1 Center Square`  
  `Test: crates/sqyre-domain/src/blank.rs::blank_detection_kinds_seed_move_to_match`
- the one where General is seeded for 1920×1080 → `Monitor 1 Center Square` is the centered 720×720 (25% area) rect  
  `Test: crates/sqyre-persist/src/programs/seed_general.rs::seeds_single_monitor_geometry`
- the one where center-square side is derived from monitor size → area is exactly one quarter of `w·h`  
  `Test: crates/sqyre-persist/src/programs/seed_general.rs::center_quarter_square_covers_quarter_area`
- the one where wait/repeat polls see the same frame token + rect → prior hits are reused without re-matching  
  `Test: crates/sqyre-executor/src/search/common.rs::frame_memo_tests::reuses_result_when_token_and_rect_match`
- the one where Image Search wait-until arms after a miss → the shared shell logs wait intent once  
  `Test: crates/sqyre-executor/src/search/tests/image.rs::image_search_wait_until_found_retries_then_succeeds`

## Questions

_(none)_

## Out of scope

- Match / OCR / pixel algorithm internals and bench budgets (see skill)
- Template / SearchPrep cache eviction policy details (skill + vision tests)
- Portal / Wayland capture backend specifics

## Implementation note (not acceptance criteria)

All three kinds are thin adapters over one shell, `run_detection_shell` in `crates/sqyre-executor/src/search/common.rs`; there is no second wait/search architecture beside it, and no per-kind "always fresh" capture stack (input marks the capture dirty with `mark_capture_dirty`; an unchanged frame token + rect skips match / OCR / scan). The shell also logs the wait intent once when until / while arms; kinds do not fork pre-shell copies. Efficiency how-to and measurement: [`.agents/skills/search-timing-consistency/SKILL.md`](../../../.agents/skills/search-timing-consistency/SKILL.md). Seeded geometry: `ensure_general_program` / `DEFAULT_SEARCH_AREA`.
