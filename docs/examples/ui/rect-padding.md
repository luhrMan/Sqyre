# Framed list rows keep even 2px padding

## Story

Selection fills sit with the same 2px pad left and right of the content lane, are vertically centered in the row band, and keep icon + label left-justified inside the fill. List hairlines add **no** pad of their own — room above and below the stroke comes from the flanking widgets' padding.

## Rules

- Outer inset of a framed list selection from its content lane is [`RECT_PAD`](../../../crates/sqyre-app/src/theme/visuals.rs) (2px, same as `SCROLL_HOST_TRAILING`) on left and right.
- The selection fill is vertically centered in its list row band; icon and text are left-justified (icon on the left), not horizontally centered in the fill.
- Inner `button_padding` is symmetric (`RECT_PAD`) so content has equal top/bottom room inside the fill.
- Top/bottom [`RECT_PAD`] are real layout `add_space` (not only centering in a taller `max_rect`); otherwise the unused bottom pad is skipped when the button is taller than `interact_size` and the fill sits closer to the separator below.
- Paint selectables through [`list_selectable_row`](../../../crates/sqyre-app/src/widgets/list_row.rs); do not stretch a bare `selectable_label` / `Button::selectable` to full available width in product lists.
- Between top-level list rows, [`list_item_separator`](../../../crates/sqyre-app/src/widgets/sections.rs) is a 1px hairline only (cancels layout `item_spacing` so it does not stack on row pad). Do not give the separator its own `SPACE_2` band.

## Examples

- the one where a framed list row is selected → left/right gaps equal `RECT_PAD`, the fill is vertically centered in the row band, and the label sits toward the left of the fill  
  `Test: crates/sqyre-app/src/widgets/list_row.rs::list_selectable_row_insets_evenly_and_centers_fill_vertically`
- the one where a framed list row sits between hairlines → gap from upper line to the fill equals gap from the fill to the lower line (`RECT_PAD` only)  
  `Test: crates/sqyre-app/src/widgets/list_row.rs::list_selectable_row_pads_evenly_between_separators`
- the one where two framed rows have a hairline between them → gap from each fill to the line equals `RECT_PAD` (separator adds none)  
  `Test: crates/sqyre-app/src/widgets/sections.rs::list_item_separator_defers_pad_to_flanking_rows`}

## Questions

_(none)_

## Out of scope

- Scroll host trailing pad / bar flush (see [scroll-edge.md](scroll-edge.md))
- Cell selection stroke kind (see [cell-strokes.md](cell-strokes.md))
