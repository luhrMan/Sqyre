# Scrollbars sit on a declared edge

## Story

A floating scrollbar is placed from the frame or pane that owns the edge, not by measuring how close two rectangles happen to be.

## Rules

- Two placements exist. **Lane**: the scroll keeps the rect egui assigned and the parent's clip. **Frame**: the bar's outer edge is the frame fill edge (the content box plus that frame's `inner_margin`). The stroke is the next pixel.
- The caller chooses the placement. `show_scroll_edge` / `show_scroll_edge_fit` / `show_dialog_scroll` are Frame. `show_overflow` is Lane.
- A Frame scroll that *is* the frame body always uses that frame's margin. A descendant uses the fill edge only on an axis whose available edge is the same physical pixel as the frame's content edge. A narrower column keeps its own edge.
- In a split pane, Frame X is the separator span stored when the pane was built, when the scroll ends on that pane's content edge.
- A Lane strip never grows its clip out to a stroke. Buttons in the strip stay inside the window at every UI scale.
- A Frame scroll reports a parent claim that does not include the reclaimed margin, so the frame does not grow a second copy of its padding.

## Examples

- the one where a framed scroll is the frame body at several UI scales → the scrollbar stays one stroke inside the border  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::framed_scrollbar_stays_on_the_stroke_across_ui_scales`
- the one where a column inside a frame is narrower than the frame → the scrollbar stays on the column, not the frame edge  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::column_bound_scroll_does_not_expand_past_a_gap`
- the one where an overflow strip shares a short frame with other content at several UI scales → its buttons are not painted outside the window  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::overflow_strip_stays_inside_the_frame_across_ui_scales`
- the one where a list fills a split pane → the scrollbar reaches the separator the pane was created with  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::scroll_viewport_expands_to_split_separator`

## Questions

_(none)_

## Out of scope

- Hover tip width ratchet (see [tooltip-ratchet.md](tooltip-ratchet.md))
- Dialogs that grow every frame (see [dialog-layout.md](dialog-layout.md))
- View tip pin / dismiss (see [action-view-tip.md](action-view-tip.md))
