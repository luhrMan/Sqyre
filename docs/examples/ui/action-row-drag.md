# Action row drag: grip + type icon only

## Story

Reorder a tree action by dragging from its type icon or the trailing grip — not from summary pills or empty row space (those stay free for scroll / tips).

## Rules

- Every action row paints a right-justified grip that indicates draggability.
- Tree DnD starts only when the press origin is on the type icon or the grip.
- Summary pills, thumbs, swatches, and empty row space do not start a reorder drag.
- The grip exposes an AccessKit / hover name (`ht::ACTION_ROW_DRAG`).
- Hovering the type icon or the grip shows the open grab hand. A reorder drag that is underway shows the closed hand. The gap between the spots, and a scroll or swipe already in progress, keep the default cursor.
- Else folder rows are not reorderable (press there still scrolls).

## Examples

- the one where a Wait row’s drag handles are the type icon and a right-edge grip, with a gap between them  
  `Test: crates/sqyre-app/src/tree_chrome.rs::paint_action_row_drag_handles_are_icon_and_grip_only`
- the one where a wide Image Search row keeps thumbs between the handles without growing the drag hit area across them  
  `Test: crates/sqyre-app/src/tree_chrome.rs::image_search_row_drag_handles_stay_icon_and_grip`
- the one where the grip is labeled for AccessKit / hover  
  `Test: crates/sqyre-app/src/tree_chrome.rs::paint_action_row_grip_exposes_drag_label`
- the one where the type icon and grip show the grab hand, the space between them does not, and a reorder drag closes the hand  
  `Test: crates/sqyre-app/src/tree_chrome.rs::drag_spots_show_grab_cursor`

## Questions

_(none)_

## Out of scope

- Changing TreeView drop-target rules or multi-select drag payloads
- Making Else folder rows reorderable
