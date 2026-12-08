# Dialogs and windows do not runaway-grow

## Rules

- Resizable dialogs/windows must not expand every frame toward the screen edge because content treated available space as a minimum.
- Scroll regions inside those surfaces must not inflate the parent by claiming more than `min(content, viewport)`.
- Right-anchored Save/Confirm/Dismiss rows must not stretch an auto-sized surface to the full constrain width, and in a column take one control row, never the rest of the column.
- A body sized above a footer, edit form, or status line reserves what that content measured last frame, so the body shrinks to fit it and neither grows frame over frame.
- Confirms, the key / hotkey record prompt and other modal prompts are one untitled `show_prompt` (no title bar or ✕; the body says what it asks and ends in Confirm / Cancel) and block the rest of the window until they close.

## Examples

- the one where a dialog body tries `set_min_width(available)` inside `fill_resize_body` → window width stays stable and far below the constrain rect  
  `Test: crates/sqyre-ui/src/layout/dialogs.rs::fill_resize_body_stops_available_as_min_from_growing_window`
- the one where a confirm footer is right-aligned in a wide offered rect → row min width does not reach the right edge  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_row_right_aligns_without_inflating_width`
- the one where a Save row sits in a column above more content → it uses one control row, so the content below stays right under it  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::save_row_in_a_column_is_one_row_tall`
- the one where a column inside a padded frame is narrower than the frame → scroll does not expand past the gap or inflate the parent  
  `Test: crates/sqyre-ui/src/layout/scroll.rs::column_bound_scroll_does_not_expand_past_a_gap`
- the one where a fill-row hosts TextEdit + trailing button → parent pane is not widened past its max  
  `Test: crates/sqyre-ui/src/layout/trailing.rs::fill_row_keeps_trailing_inside_pane_and_parent_unwidened`
- the one where a list-choice option is longer than its popup → it truncates instead of widening the popup  
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::rows_span_the_list_and_long_text_does_not_widen_it`
- the one where a header row ends in a right-aligned tail → the tail sits at the row's right end and does not overlap the leading content  
  `Test: crates/sqyre-ui/src/layout/trailing.rs::align_right_packs_against_the_row_end`

- the one where a `show_prompt` (confirm, key / hotkey record, permissions intro, run gate) is open → the window under it is dimmed, ignores clicks, and shell shortcuts / palette wait until it closes; so the page cannot change under it  
  `Test: crates/sqyre-ui/src/layout/dialogs.rs::prompt_blocks_clicks_underneath`
- the one where a footer wraps to more rows → the body above it shrinks on the next frame and the footer stays on screen  
  `Test: crates/sqyre-ui/src/layout/footer.rs::a_taller_footer_shrinks_the_body_next_frame`
- the one where a body has a footer under a rule → exactly one rule separates them  
  `Test: crates/sqyre-ui/src/layout/footer.rs::a_ruled_footer_draws_one_rule`

## Out of scope

- Tip hug / tip ratchet (see [hover-tips.md](hover-tips.md))
- Cell selection stroke geometry (see [spacing-roles.md](spacing-roles.md))
- Overlay picker layout in `sqyre-overlay` (cannot import `sqyre-app`; share portable pieces through `sqyre-ui`, keep overlay-only policy local)
- When Delete / overwrite must confirm (see [confirms.md](confirms.md))

## Implementation note (not acceptance criteria)

Every floating window goes through `show_floater` / `FloaterOpts` (dialog bounds, viewport rescale, optional `fill_body` / Esc; `fixed`, `panel`, `popup` presets); every blocking prompt is `show_prompt`; raw `egui::Window::new` is disallowed by clippy. `layout::fill_row` for trailing controls (`desired_width(INFINITY)`, trailing first), `layout::trailing_fill` for the same split inside an open row, `layout::align_right` for a row tail with no fill. Scroll via `sqyre_ui::widgets::sqyre_scroll_area` (one constructor) / `popup_scroll_max_height`. Footers via `save_row` / `confirm_*_row` / `dismiss_row` (`right_button_row`); a floating or inline Save-style button is `save_button`; space below a body comes from `layout::Footer` (measured; `.ruled()` for a rule above it) or `metrics::button_row_reserve` for a fixed one-row footer — never bare `Layout::right_to_left` in auto-sized surfaces. Do not `set_min_width(available)` / uncapped `ScrollArea` / fill `TextEdit` + siblings left-to-right.
