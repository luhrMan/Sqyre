# Image Search included and excluded items

## Story

Pick items, the action edit tip, and the action view tip show the same picture of which items Image Search will look for, and which tag filters include or exclude them.

## Rules

- Include (`+`) and exclude (`−`) tag filters list their items in color-coded blocks: include uses `tag_include_fill`, exclude uses `tag_exclude_fill`.
- The Items grid is the resolved search set (explicit targets plus tag expansion) in the action's search sort order.
- The Pick items dialog, the edit tip, and the view tip all paint that same summary.
- Exclude filters do not drop explicit targets.

## Examples

- the one where include and exclude tags are set on the summary → green and red blocks name those tags  
  `Test: crates/sqyre-app/src/tree_chrome/image_search.rs::inclusion_summary_paints_include_and_exclude_colors`
- the one where the view tip shows those tags → the same color-coded blocks  
  `Test: crates/sqyre-app/src/tree_chrome/image_search.rs::view_tip_paints_include_and_exclude_summary`
- the one where the edit tip shows those tags → the same color-coded blocks  
  `Test: crates/sqyre-app/src/action_tooltip/edit.rs::edit_tip_paints_include_and_exclude_summary`
- the one where Pick items is open for Image Search → the same color-coded blocks  
  `Test: crates/sqyre-app/src/pickers/tests.rs::pick_items_paints_include_and_exclude_summary`

## Questions

_(none)_

## Out of scope

- Tree-row thumbnail strip (count and overflow pill)
- Tag-chip editing (add, remove, polarity toggle) beyond this summary
