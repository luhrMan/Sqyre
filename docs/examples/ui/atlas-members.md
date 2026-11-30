# Atlas collection members

## Story

Right-click a collection on the Atlas tab to edit it, disable it, or remove it from this atlas.

## Rules

- Added collections are icon rows. A disabled row is grayed and named `{name} (disabled)`.
- The member row and the collection rectangle on the Atlas plane share one menu: **Edit**, **Disable** / **Enable**, **Delete**.
- **Delete** drops the name from this atlas draft. The collection stays in the program. There is no confirm. Update saves it.
- **Edit** opens the Collections tab on that collection. Unsaved atlas edits are dropped, the same as switching tabs in the combo.
- **Disable** stays on the atlas until Update. The plane still draws the rectangle, grayed, and neighbor arrows skip it. Navigate Select does not walk it. **Enable** clears that.
- An atlas can be saved with every member disabled. Navigate Select then reports that the atlas has no enabled collections.
- A disabled name that is not a member is dropped when the atlas is loaded. Renaming or deleting a collection updates the disabled list with the members.

## Examples

- the one where right-click on an added collection offers Edit, Disable, and Delete  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::atlas_member_menu_offers_edit_disable_and_delete`
- the one where a disabled collection is named as disabled and Enable is the menu entry  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::disabled_atlas_member_is_labeled_and_offers_enable`
- the one where Delete removes the collection from the atlas draft  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::delete_removes_atlas_member_from_the_draft`
- the one where Edit opens that collection on the Collections tab  
  `Test: crates/sqyre-app/src/data_editor/forms/collections.rs::edit_atlas_member_opens_the_collection_tab`
- the one where neighbor arrows are built without the disabled collection  
  `Test: crates/sqyre-app/src/data_editor_preview.rs::enabled_layout_omits_disabled_collections`
- the one where Navigate Select is given only the enabled members  
  `Test: crates/sqyre-app/src/catalog.rs::catalog_resolver_resolves_point_and_area`
- the one where renaming or deleting a collection keeps the atlas disabled list in step  
  `Test: crates/sqyre-persist/src/programs/mod.rs::atlas_roundtrip_and_collection_cascade`

## Questions

_(none)_

## Out of scope

- Deleting the collection from the program
- A confirm before Delete
- Disabling a collection in every atlas at once
