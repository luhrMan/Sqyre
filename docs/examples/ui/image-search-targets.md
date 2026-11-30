# Image Search included and excluded items

## Story

The action edit tip and the action view tip show which items Image Search will look for, and which tag filters include or exclude them. Pick items shows only those tag filters, in a short footer.

## Rules

- Include (`+`) and exclude (`−`) tag filters list their items in color-coded blocks: include uses `tag_include_fill`, exclude uses `tag_exclude_fill`.
- On the edit tip and the view tip, the Items grid is the resolved search set (explicit targets plus tag expansion) in the action's search sort order.
- Pick items does not repeat that search set. Explicit picks are already in the catalog grid. Tag filters sit in the footer as one row of tree-sized thumbs.
- Exclude filters do not drop explicit targets.

## Examples

- the one where include and exclude tags are set on the summary → green and red blocks name those tags  
  `Test: crates/sqyre-app/src/tree_chrome/image_search.rs::inclusion_summary_paints_include_and_exclude_colors`
- the one where the view tip shows those tags → the same color-coded blocks  
  `Test: crates/sqyre-app/src/tree_chrome/image_search.rs::view_tip_paints_include_and_exclude_summary`
- the one where the edit tip shows those tags → the same color-coded blocks  
  `Test: crates/sqyre-app/src/action_tooltip/edit.rs::edit_tip_paints_include_and_exclude_summary`
- the one where Pick items is open for Image Search → tag filters are a short footer row, and the searched-items list is not repeated  
  `Test: crates/sqyre-app/src/pickers/tests.rs::pick_items_footer_shows_compact_tag_filters_only`

## Questions

_(none)_

## Out of scope

- Tree-row thumbnail strip on the macro tree (count and overflow pill)
- Tag-chip editing (add, remove, polarity toggle) beyond this summary
