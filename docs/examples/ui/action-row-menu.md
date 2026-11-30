# Action row menu: Else and Disable

## Story

Right-click an action to add an Else branch when that action has one, or to disable the action so it stays in the tree but does not run.

## Rules

- Else starts hidden. If, Image Search, OCR, and Find Pixel offer **Add else**. Other actions do not.
- A saved action that already has Else children and no `elseenabled` flag still shows Else (those children keep running).
- **Add else** shows the folder, including when it was hidden with children still stored.
- **Disable** on the Else row hides the folder and does not run its children. The children stay in the action until the parent action is deleted.
- **Disable** on any action grays that row and skips it (and anything it would run) during execution. **Enable** clears that. The root loop is not disableable.
- Children of a disabled branch stay in the tree and stay editable. Their own enable flags are unchanged. They do not run while the branch is disabled.
- Nested rows under a disabled ancestor are grayed the same way (visual only). Their right-click menu still toggles that row's own Disable/Enable.

## Examples

- the one where a new If has no Else row until right-click **Add else**  
  `Test: crates/sqyre-app/src/ui_macro_tree.rs::else_folder_stays_out_of_the_visible_tree_until_enabled`
- the one where right-click on If offers Add else and Disable, and Wait does not offer Add else  
  `Test: crates/sqyre-app/src/tree_chrome.rs::conditional_menu_adds_else_and_disables`
- the one where a disabled action is named as disabled and Enable is the menu entry  
  `Test: crates/sqyre-app/src/tree_chrome.rs::disabled_row_is_labeled_and_offers_enable`
- the one where Disable on Else hides the folder and keeps its child  
  `Test: crates/sqyre-domain/src/action/model.rs::else_folder_hidden_until_enabled_and_disable_keeps_children`
- the one where the Else row menu is Disable and does not offer Delete  
  `Test: crates/sqyre-app/src/tree_chrome.rs::else_folder_menu_hides_the_folder`
- the one where a disabled Wait does not sleep, and a disabled loop does not run its child  
  `Test: crates/sqyre-executor/src/run.rs::disabled_action_does_not_run`
- the one where a nested Wait under a disabled ancestor is labeled disabled but the menu still offers Disable  
  `Test: crates/sqyre-app/src/tree_chrome.rs::nested_under_disabled_ancestor_is_labeled_disabled_but_menu_toggles_own_flag`
- the one where a hidden Else does not run its child, and a visible Else does  
  `Test: crates/sqyre-executor/src/run.rs::hidden_else_does_not_run_its_children`
- the one where a detection miss skips Else when the folder is hidden  
  `Test: crates/sqyre-executor/src/search/tests/cache.rs::run_matches_skips_else_when_folder_hidden`

## Questions

_(none)_

## Out of scope

- Disabling the macro root loop
- Deleting Else children when the folder is hidden
- A separate confirm before Disable
