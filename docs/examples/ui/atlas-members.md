# Atlas member edit, disable, delete

An atlas lists search areas and points from the active resolution bucket. A point and a search area may share a name; kind keeps them apart. Delete drops the member only. The search area or point stays in the catalog.

## Rules

- The add list includes every search area and every point in the active bucket that is not already a member, including 1×1 areas.
- Edit opens Search Areas for a search-area member and Points for a point.
- Disable keeps the member and skips it in neighbor arrows. Enable puts it back.
- Delete removes that member from the atlas. The search area or point remains.

## Examples

- the one where a 1×1 search area and a point are both not yet members → both appear in the add list  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::one_by_one_area_and_point_are_both_addable`
- the one where the member menu is open → Edit, Disable, and Delete are offered  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::atlas_member_menu_offers_edit_disable_and_delete`
- the one where a member is disabled → the row says disabled and the menu offers Enable  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::disabled_atlas_member_is_labeled_and_offers_enable`
- the one where Delete is chosen → that member leaves the draft and the search area or point stays  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::delete_removes_atlas_member_from_the_draft`
- the one where Edit is chosen on a search-area member → the editor switches to Search Areas  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::edit_atlas_member_opens_the_search_area_tab`

## Questions

_(none)_

## Out of scope

- Saved images for points
- A second grid that is not on the search area
