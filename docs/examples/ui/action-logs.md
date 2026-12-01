# Action logs window lays out image cards responsively

## Story

Per-action log window shows text / image / item entries with a card grid that grows columns as the floater widens.

## Rules

- Few item cards keep a max card width (do not stretch a single card across the pane).
- Many items wrap onto additional rows at the same card size.
- Widening the window adds columns before stretching cards.

## Examples

- the one where few pipeline items are logged → cards stay at max width  
  `Test: crates/sqyre-app/src/action_logs_ui/mod.rs::few_items_stay_at_max_card_width`
- the one where many items are logged → cards fill the row and wrap  
  `Test: crates/sqyre-app/src/action_logs_ui/mod.rs::many_items_fill_row_and_wrap`
- the one where the window is wider → another column appears  
  `Test: crates/sqyre-app/src/action_logs_ui/mod.rs::wider_window_adds_columns`

## Questions

_(none)_

## Out of scope

- Esc cascade for inspect / zoom / search (interaction; covered by focus-layers helpers)
- Desktop outline feed while hovering finds
