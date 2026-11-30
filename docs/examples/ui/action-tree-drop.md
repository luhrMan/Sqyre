# Action tree drop: empty space below

## Story

A reorder drag released in the empty space under the macro tree appends the action as the last child of the root.

## Rules

- Releasing a reorder drag in the tree pane below the last row inserts at the end of the root action.
- While the pointer is in that space, the end-of-root drop line is shown.
- Space outside the tree pane does not append.
- A tree that already fills the pane has no tail void, so dragging past the bottom edge does not append.

## Examples

- the one where a nested Wait dropped in the empty space below the tree becomes the last root action, and the end-of-root line shows before release  
  `Test: crates/sqyre-app/src/ui_macro_tree.rs::drop_in_tail_void_appends_to_root`
- the one where a point on a row, beside the pane, above the pane, below the pane, or inside a full pane is not that empty space  
  `Test: crates/sqyre-app/src/tree_dnd.rs::tail_void_is_only_the_empty_pane_below_the_tree`

## Questions

_(none)_

## Out of scope

- Before / after / into-branch drop quarters
- Multi-select drag payload rules
