# Entities: create, rename, overwrite, delete

## Story

Anything Sqyre stores under a name is an entity. Every kind is created, renamed, overwritten and deleted the same way, and everything that refers to an entity follows the change, so a reference never names something that is gone.

## Rules

### Kinds

| Kind | Belongs to | Named | Fixed |
|------|------------|-------|-------|
| Macro | — | freely, except "Quick Access Hub" | — |
| Action | a macro | optionally, and two may share a name: an action is known by its place in the tree | the root loop can't be moved or deleted |
| Variable | a macro | without `$`, `{`, `}` or control characters, and not as a variable Sqyre sets while a macro runs | — |
| Program | — | freely, except "temporary" | General can't be renamed or deleted |
| Item | a program | freely | — |
| Point | a program, per screen resolution | freely | — |
| Search Area | a program, per screen resolution | freely | — |
| Mask | a program | freely | — |
| Atlas | a program | freely | — |
| Overlay Button | a program | after the macro it starts | the Quick Access Hub can't be renamed or deleted |
| Icon Variant | an item | freely; an item's first is "Original" | Original can't be renamed or deleted; an item's last variant can't be deleted |

### Names

- A name is unique within its kind and owner. An action is the one kind known by its place rather than its name, so its name is a label two actions may share. Different kinds may share a name: a point and a search area can both be "Bag".
- Two names are the same name when they differ only in letter case or in spaces around them: "Farm", "farm" and " FARM " are one name. Case compares alike in every language, with no language's own rules: "Straße" and "STRASSE" are one name, as is an "é" typed as one character or two, but the Turkish "İ" is not "i". A name keeps the spelling it was given.
- A reference names the entity whose name is the same name, however the reference spells it, and follows that entity's rename and delete.
- Tags are names too, one per `/` segment: "Farm/Wheat" and "farm / wheat" are one tag, in macro and item tags, Image Search tag filters and priorities, and hotkey tag filters. A tag whose first segment is a program follows its rename and delete in any case. Where one tag is spelled several ways, it shows the spelling that sorts first, capitals before lower case: "Farm" over "farm".
- New takes the name typed in the form, or "New ‹Kind›" when it is blank, and adds a counter ("New Item 2") while that name is taken or reserved. A macro imported from the AI or YAML Macro Builder is new the same way.
- Renaming onto a reserved name is refused.
- Every rename of a kind is the same rename, wherever it starts: a macro renamed in its name field or by a YAML Apply under a new name gets the same name checks, and its references and overlay buttons follow.
- An icon variant is renamed from its row menu (Rename), and added by picking an image; an item's first variant is Original, and adding one under a name the item already uses asks to overwrite that variant's image.
- A macro that does not load keeps its name: it stays in `db.yaml` as written, and New, import and rename treat its name as taken ([app-shell.md](app-shell.md#macro-page)).
- Macros and programs are saved in `db.yaml` under their names only, as their keys, each name once: a macro entry that also writes `name:` inside does not load, and an entry whose name is another spelling of one written before it does not load, so the name stays the first one's.
- A program's entities are saved under their names only, each name once, in name order. A program that holds one name twice, spelled the same way, does not load; one that holds two spellings of one name ("Bag" and "bag") loads both, for the library to report.

### Belonging

- What belongs to an entity follows it: renaming a program renames the program part of every reference to its entities, and renaming an item renames its icon variants.
- Deleting an entity deletes what belongs to it.
- An entity named after another follows that one: an overlay button is renamed and deleted with its macro, in every program.

### References

- A reference is any stored field that names an entity: macro action fields (Move point, search areas, Image Search targets, Run Macro, Navigate Select program and atlas; its In atlas and In collection name variables, not entities), macro and program tags, atlas members, item masks, overlay button points and visibility gates, and hotkey tag filters.
- A point or search-area reference names its program and its entity, `Program~Name`, with `@cells` after a search area (a Move point may be a cell picked in a grid). Program and entity names compare by key, as names do. A reference without its program, or with a variable inside other text, is reported by validation, names nothing, and is kept as written.
- An item reference (an Image Search target, an overlay button's item) names its program and its item, `Program~Item`, with `~Variant` for one of the item's icons, or is one whole `{variable}` whose value, when the search runs, is item references, one per line. Its names compare by key. A target without its program, with an empty part, or with a variable inside other text (`Game~{x}`: set a variable to the reference and use `{that}` instead) is reported by validation, saving included, names nothing, and is kept as written.
- Rename rewrites every reference to the entity and to what belongs to it.
- Delete clears every reference to the entity and to what belongs to it. A single field is left empty and validation reports it; an entry in a list (an Image Search target, a tag) is removed.
- A change is all or nothing: when saving fails, nothing changes.

### Renaming onto a taken name

- Every kind may be renamed onto a name its kind already uses in the same owner. The entity holding that name is replaced, and the user chooses how:
  - **Overwrite**: the replaced entity and what belongs to it go. References to the replaced entity name the one taking over. A reference to something that belonged to it is kept when the one taking over has something of that name, and cleared when it does not.
  - **Clear**: the replaced entity and what belongs to it go, and every reference to them is cleared, as on delete.
- The one taking over keeps its own fields under every choice.

### Asking first

- Which changes ask first is in [surfaces.md](surfaces.md). The prompt lists every reference that will change, one line per reference as "holder — field" (the field as the editor labels it), before anything changes. Past twelve lines it says how many more there are. Deleting a macro lists the Run Macro actions it clears and the overlay buttons that go with it.
- A rename onto a taken name offers **Overwrite**, **Clear** and **Cancel**; Enter chooses Overwrite. It lists every reference to the replaced entity and what belongs to it, and marks the ones Overwrite would clear.

### Files

- An entity's files follow it: item icons and icon variants, mask and search-area images, and a program's image folders are renamed with it and removed with it. A deleted item's icons go to the program's screen-cap trash.
- When a file can't be moved or removed, the change still stands and the banner says what failed.
- An icon variant is its file: when the file can't be written, moved or removed, nothing changes.

## Examples

### Names

- the one where each kind (macro, program, each program entity, icon variant) is created, renamed onto a taken or reserved name, renamed, and deleted → new names count past taken and reserved ones; taken, reserved and fixed names are refused; a failed save changes nothing; the preview lists what the change does; references and files follow a rename, and no reference remains after a delete  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`
- the one where names that differ only in case, in spaces around them, in how an accent is typed, or as "ß" and "ss" are compared → each pair is one name; "İ" and "i" are two, and so are "my farm" and "myfarm"  
  `Test: crates/next/sqyre-next-domain/src/names.rs::name_key_table`
- the one where a Run Macro naming " inner" follows the macro "Inner" when it is renamed to "Core", then deleted as "CORE" → the reference is renamed, then cleared  
  `Test: crates/next/sqyre-next-domain/src/entity_refs.rs::run_macro_follows_its_macro_spelled_in_another_case`
- the one where a Navigate Select names program "game" and atlas "grid", and the atlas "Grid" in "Game" is renamed to "Map" → the atlas reference is renamed  
  `Test: crates/next/sqyre-next-domain/src/entity_refs.rs::navigate_select_follows_its_atlas_spelled_in_another_case`
- the one where a Run Macro names "STRASSE" and the macro "Straße" reads the screen → the caller needs screen capture too  
  `Test: crates/next/sqyre-next-domain/src/macro_model.rs::run_macro_reaches_its_macro_by_name_key`
- the one where a macro named "demo" is imported while "DEMO" exists → it is saved as "demo 2"  
  `Test: crates/next/sqyre-next-serialize/src/macro_yaml.rs::prepare_import_uniquifies`
- the one where a program holds items "bag", "Apple" and "Bag" → they load in the order Apple, Bag, bag, and Bag and bag are reported as one name twice; an item written as "Bag" twice does not load  
  `Test: crates/next/sqyre-next-domain/src/program.rs::entities_keep_name_order_and_report_twins`  
  `Test: crates/next/sqyre-next-domain/src/program.rs::a_name_is_read_once_and_written_only_as_the_key`
- the one where db.yaml holds macros "Farm", "farm" and " FARM" → Farm loads; the other two stay in db.yaml as written and do not load, and "farm" finds Farm  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_second_spelling_of_a_taken_name_does_not_load`  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::names_are_looked_up_by_key`
- the one where a macro is saved to db.yaml → it is written under its name, with no `name:` inside; an entry that writes one does not load  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_macro_is_written_under_its_name_only_and_saves_byte_stable`  
  `Test: crates/next/sqyre-next-persist/src/library/tests.rs::a_name_written_inside_a_macro_entry_does_not_load`
- the one where tags "Farm / wheat", "farm/Wheat" and "farm//wheat/" are compared → they are one tag; "Farm Wheat" is another  
  `Test: crates/next/sqyre-next-domain/src/names.rs::tag_paths_key_segment_by_segment`
- the one where one tag is spelled "farm", "Farm" and "FARM" → it shows as "FARM"; spelled "farm" and "Farm" → "Farm"  
  `Test: crates/next/sqyre-next-domain/src/names.rs::shared_spelling_is_the_first_by_code_point`
- the one where tags " game / Raid", "GAME" and "Gamer" follow program "Game" renamed to "Quest", then deleted as "QUEST" → "Quest/Raid" and "Quest", then both are dropped; "Gamer" stays  
  `Test: crates/next/sqyre-next-domain/src/entity_refs.rs::a_tag_follows_its_program_spelled_in_another_case`
- the one where Image Search includes "rare" and excludes "-HOLY" → items tagged "RARE" are searched, and one also tagged "holy" is not  
  `Test: crates/next/sqyre-next-domain/src/item_sort.rs::tag_filters_match_tags_by_key`
- the one where New is pressed twice with a blank name and once with "Elixir" → "New Item", "New Item 2", then "Elixir"  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_blank_new_name_is_the_kinds_new_name`
- the one where New Macro is pressed twice → "New Macro", then "New Macro 2"  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::a_new_macro_is_named_new_macro`
- the one where an item is renamed onto another item's name before a choice is made → nothing changes and both items stay  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`
- the one where a macro is renamed to "Quick Access Hub" → the rename is refused; an imported macro of that name is saved as "Quick Access Hub 2"  
  `Test: crates/sqyre-validate/src/lib.rs::reserved_names_are_refused_for_their_kind_only`  
  `Test: crates/sqyre-ui/src/macro_page/meta.rs::rename_rejects_empty_and_duplicate`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::added_macros_skip_the_hub_name`
- the one where General, or its Quick Access Hub button, is renamed or deleted → it is refused and both stay  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`
- the one where a program is created or renamed as "temporary" → it is refused, and the program keeps its name; recording still fills its own "temporary" program  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`  
  `Test: crates/sqyre-persist/src/programs/mod.rs::reset_recording_program_wipes_all_resolution_buckets`
- the one where YAML is applied under a new name → Run Macro refs and overlay buttons follow it, as with the name field  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::yaml_apply_renames_like_the_name_field`
- the one where a rename or YAML Apply asks for a taken or reserved name → it is rejected and nothing changes  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::rename_and_yaml_apply_reject_a_taken_or_reserved_name`
- the one where db.yaml holds a macro that does not load, "b" → saving keeps it as written; a new macro "b" is saved as "b 2" and renaming onto "b" is refused  
  `Test: crates/sqyre-persist/src/lib.rs::one_bad_macro_does_not_block_others`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::broken_entry_names_are_taken`

### Belonging

- the one where a macro with overlay buttons in two programs is renamed and then deleted → both buttons are renamed, then both are deleted  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::macro_rename_and_delete_follow_to_every_program`  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::rename_and_delete_carry_the_macros_overlay_buttons`

### References

- the one where Image Search targets are "Game~Bag", "game~bag~Gold", "{Items}", "Bag", "Game~{x}" and "Game~" → the first three are an item, a variant and a variable; the rest are kept as written and validation reports them, saving included; a variant renamed or deleted under any spelling of its program and item is followed  
  `Test: crates/next/sqyre-next-domain/src/item_ref.rs::an_item_target_is_an_item_a_variant_or_one_variable`  
  `Test: crates/next/sqyre-next-domain/src/item_ref.rs::a_target_follows_its_program_item_and_variant_by_key`  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::tests::a_malformed_item_target_is_reported_on_save`
- the one where a point, an item and a search area are renamed → each macro reference to them is rewritten, Image Search targets keep their variant, and an item in another program is left alone  
  `Test: crates/sqyre-domain/src/entity_refs.rs::renames_point_item_and_search_area_refs`
- the one where a point and an icon variant are renamed in one change and the save fails → the point, the macro reference to it, the variant's file and the lists stay as they were  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_failed_save_leaves_the_entity_its_references_and_the_list_as_they_were`  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_variant_file_that_cannot_be_written_stops_the_change`
- the one where a point is renamed and a search area has the same name → only the point's references change  
  `Test: crates/sqyre-domain/src/entity_refs.rs::a_kind_only_matches_its_own_refs`
- the one where each action's reference field names an entity that is deleted → every one of them is cleared and reported, from the field table with no per-action code  
  `Test: crates/sqyre-domain/src/entity_refs.rs::deleting_a_target_clears_every_reference_field`
- the one where an item is deleted → its Image Search targets, with and without a variant, are removed and each is reported  
  `Test: crates/sqyre-domain/src/entity_refs.rs::deleting_an_entity_clears_its_refs_and_reports_each`
- the one where a program is renamed → references to its entities and its tags follow the new name  
  `Test: crates/sqyre-domain/src/entity_refs.rs::renaming_a_program_moves_refs_and_tags`
- the one where a program is deleted → references to its entities are cleared and its tags are dropped  
  `Test: crates/sqyre-domain/src/entity_refs.rs::deleting_a_program_clears_its_refs_and_drops_its_tags`
- the one where an icon variant is renamed, then deleted → Image Search targets naming it follow the new name, then are removed; targets naming the item's other variants stay  
  `Test: crates/sqyre-domain/src/entity_refs.rs::image_search_targets_follow_their_variant`  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::deleting_a_variant_removes_the_image_search_targets_that_name_it`
- the one where a macro that another macro runs, and that has an overlay button, is deleted → the Run Macro action is left empty and the button goes  
  `Test: crates/sqyre-app/src/app/edit/editor.rs::deleting_a_macro_clears_the_run_macro_actions_that_call_it`  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::macro_rename_and_delete_follow_to_every_program`
- the one where a point a button sits on is deleted → the button's point is cleared and the change is reported  
  `Test: crates/sqyre-persist/src/programs/overlay_buttons.rs::deleting_a_point_clears_button_refs_and_reports_them`  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::on_delete_point_clears_overlay_refs_and_selection`
- the one where an item gets its first image, then "Shiny" twice, then Shiny is renamed "Glow" → Original, then Shiny; the second Shiny asks to overwrite; the file and an Image Search target naming Shiny follow to Glow  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::variants_are_added_and_renamed_through_the_library`
- the one where a reference is saved as "Spot" (no program) or "Game~{name}" → validation reports the field, saving included; "{Target}" and "Game~Grid@1,1-1,1" pass  
  `Test: crates/next/sqyre-next-validate/src/lib.rs::a_reference_must_name_its_program_or_be_one_variable`
- the one where text that is not a reference ("Spot", "Game~Grid@0,1-1,1") is read → it is kept as written and saved back unchanged  
  `Test: crates/next/sqyre-next-domain/src/coord_ref.rs::text_that_is_not_a_reference_is_kept_as_written`
- the one where "game~spot" is followed through a rename of point Spot to Mark, then of program GAME to Farm, then a delete of program farm → "game~Mark", then "Farm~Mark", then cleared; a cell of search area "grid" follows its search area, not a point of that name  
  `Test: crates/next/sqyre-next-domain/src/coord_ref.rs::a_reference_follows_its_entity_and_program_by_key`
- the one where a point is saved over another point's name → one point keeps that name, with the saved values  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::update_point_renames_over_an_existing_point_and_follows_references`

### Renaming onto a taken name

- the one where each kind is renamed onto a name its kind already uses, with Overwrite and then with Clear → with Overwrite, references to both name the one taking over; with Clear, only its own do; its file takes the name either way  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`
- the one where item "Elixir" (variant Original) overwrites "Potion" (Original and Shiny) → an Image Search target "Potion" is kept and "Potion~Shiny" is removed; Potion's icons are Elixir's  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::overwrite_keeps_references_into_what_the_taker_has`

### Asking first

- the one where a point used by a macro and an overlay button is about to be deleted → the confirm lists both, and nothing changes until Delete  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::delete_confirm_lists_what_the_delete_clears`  
  `Test: crates/sqyre-persist/src/programs/mod.rs::delete_preview_reports_what_a_delete_clears_and_changes_nothing`
- the one where a macro that two others run, and that has overlay buttons in two programs, is about to be deleted → the confirm lists both Run Macro actions and both buttons, and nothing changes until Delete  
  `Test: crates/sqyre-ui/src/macro_page/list.rs::delete_confirm_lists_what_the_delete_changes`
- the one where item Elixir is saved under the name Potion, which has an Image Search target on Potion's Original and one on its Shiny → the prompt offers Overwrite, Clear and Cancel and lists both targets, marking Shiny's as cleared by Overwrite too; Enter chooses Overwrite  
  `Test: crates/sqyre-ui/src/data_editor/persist.rs::update_onto_a_taken_name_marks_what_overwrite_clears`  
  `Test: crates/sqyre-ui/src/data_editor/dialogs.rs::draw_confirm_enter_confirms_overwrite`
- the one where a macro is renamed onto another macro's name → the same prompt opens and nothing changes until it is answered; Overwrite leaves one macro of that name  
  `Test: crates/sqyre-app/src/app/edit/mod.rs::a_macro_renamed_onto_a_taken_name_asks_then_overwrites`
- the one where the confirm is shown → it paints its reference lines  
  `Test: crates/sqyre-ui/src/data_editor/dialogs.rs::draw_confirm_paints_without_data_editor`

### Files

- the one where an item with icon variants is renamed → every variant file takes the new item name, and another item's files stay  
  `Test: crates/sqyre-persist/src/library/tests.rs::every_kind::every_kind_follows_the_same_rules`
- the one where an item is deleted → its icons move to the screen-cap trash  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_deleted_items_icons_move_to_the_trash`
- the one where an item is saved over another item with Overwrite → only the saved item's icons remain under that name, and the other's go to the screen-cap trash  
  `Test: crates/sqyre-persist/src/library/tests.rs::an_overwritten_item_leaves_only_the_takers_icons`
- the one where a search area is renamed and then deleted → its image and its atlas memberships follow, then go  
  `Test: crates/sqyre-persist/src/programs/mod.rs::rename_and_delete_search_area_cascade_png_and_atlas`
- the one where an item icon can't be moved → the item is still renamed and a warning says the icon rename failed  
  `Test: crates/sqyre-persist/src/library/tests.rs::an_icon_that_cannot_move_warns_and_the_rename_stands`

## Questions

(Keep both on a rename onto a taken name: no, decided 2026-12-09; the prompt offers Overwrite, Clear and Cancel. Program-less coordinate references: none, decided 2026-12-12; every reference names its program.)

## Out of scope

- Macro-tree actions and macro variables: they are parts of a macro, edited with undo ([action-tree.md](action-tree.md))
- Settings fields and backups: they are not named entities
- How a prompt looks and which keys answer it ([surfaces.md](surfaces.md))
