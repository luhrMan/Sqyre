# Action tree: row menu, drag, and drop

## Story

Right-click an action to add an Else branch when that action has one, or to disable the action so it stays in the tree but does not run. Reorder an action by dragging from its type icon or the trailing grip; release it in the empty space below the tree to append it to the root.

## Rules

### Row menu: Else and Disable

- Else starts hidden. If, Image Search, OCR, and Find Pixel offer **Add else**. Other actions do not.
- A saved action that already has Else children and no `elseenabled` flag still shows Else (those children keep running).
- **Add else** shows the folder, including when it was hidden with children still stored.
- **Disable** on the Else row hides the folder and does not run its children. The children stay in the action until the parent action is deleted.
- **Disable** on any action grays that row and skips it (and anything it would run) during execution. **Enable** clears that. The root loop is not disableable.
- Children of a disabled branch stay in the tree and stay editable. Their own enable flags are unchanged. They do not run while the branch is disabled.
- Nested rows under a disabled ancestor are grayed the same way (visual only). Their right-click menu still toggles that row's own Disable/Enable.

### Drag

- Every action row paints a right-justified grip that indicates draggability.
- Tree DnD starts only when the press origin is on the type icon or the grip. Summary pills, thumbs, swatches, and empty row space do not start a reorder drag (they stay free for scroll / tips).
- The grip exposes an AccessKit / hover name (`ht::ACTION_ROW_DRAG`).
- Hovering the type icon or the grip shows the open grab hand. A reorder drag that is underway shows the closed hand. The gap between the spots, and a scroll or swipe already in progress, keep the default cursor.
- Else folder rows are not reorderable (press there still scrolls).

### Drop below the tree

- Releasing a reorder drag in the tree pane below the last row inserts at the end of the root action; while the pointer is there, the end-of-root drop line shows.
- Space outside the tree pane does not append. A tree that already fills the pane has no tail void, so dragging past the bottom edge does not append.

## Examples

### Row menu: Else and Disable

- the one where a new If has no Else row until right-click **Add else**  
  `Test: crates/sqyre-ui/src/tree/view.rs::else_folder_stays_out_of_the_visible_tree_until_enabled`
- the one where right-click on If offers Add else and Disable, and Wait does not offer Add else  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::conditional_menu_adds_else_and_disables`
- the one where a disabled action is named as disabled and Enable is the menu entry  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::disabled_row_is_labeled_and_offers_enable`
- the one where Disable on Else hides the folder and keeps its child  
  `Test: crates/sqyre-domain/src/action/children.rs::else_folder_hidden_until_enabled_and_disable_keeps_children`
- the one where the Else row menu is Disable and does not offer Delete  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::else_folder_menu_hides_the_folder`
- the one where a disabled Wait does not sleep, and a disabled loop does not run its child  
  `Test: crates/sqyre-executor/src/run.rs::disabled_action_does_not_run`
- the one where a nested Wait under a disabled ancestor is labeled disabled but the menu still offers Disable  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::nested_under_disabled_ancestor_is_labeled_disabled_but_menu_toggles_own_flag`
- the one where a hidden Else does not run its child, and a visible Else does  
  `Test: crates/sqyre-executor/src/run.rs::hidden_else_does_not_run_its_children`
- the one where a detection miss skips Else when the folder is hidden  
  `Test: crates/sqyre-executor/src/search/tests/cache.rs::run_matches_skips_else_when_folder_hidden`

### Drag

- the one where a Wait row’s drag handles are the type icon and a right-edge grip, with a gap between them  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::paint_action_row_drag_handles_are_icon_and_grip_only`
- the one where a wide Image Search row keeps thumbs between the handles without growing the drag hit area across them  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::image_search_row_drag_handles_stay_icon_and_grip`
- the one where the grip is labeled for AccessKit / hover  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::paint_action_row_grip_exposes_drag_label`
- the one where the type icon and grip show the grab hand, the space between them does not, and a reorder drag closes the hand  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::drag_spots_show_grab_cursor`

### Drop below the tree

- the one where a nested Wait dropped in the empty space below the tree becomes the last root action, and the end-of-root line shows before release  
  `Test: crates/sqyre-app/src/app_shell/macro_tree.rs::drop_in_tail_void_appends_to_root`
- the one where a point on a row, beside the pane, above the pane, below the pane, or inside a full pane is not that empty space  
  `Test: crates/sqyre-ui/src/tree/dnd.rs::tail_void_is_only_the_empty_pane_below_the_tree`

## Out of scope

- Disabling the macro root loop
- Deleting Else children when the folder is hidden
- A separate confirm before Disable
- Making Else folder rows reorderable
- Before / after / into-branch drop quarters, and multi-select drag payload rules
