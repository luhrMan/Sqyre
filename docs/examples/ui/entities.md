# Entities: create, rename, overwrite, delete

## Story

Anything Sqyre stores under a name is an entity. Every kind is created, renamed, overwritten and deleted the same way, and everything that refers to an entity follows the change, so a reference never names something that is gone.

## Rules

### Kinds

| Kind | Belongs to | Named | Changes | Fixed |
|------|------------|-------|---------|-------|
| Macro | — | freely, except "Quick Access Hub" | New, Duplicate, Rename, Delete | — |
| Action | a macro | optionally, and two may share a name: an action is known by its place in the tree | New, Duplicate, Delete, Move | the root loop can't be moved or deleted |
| Variable | a macro | without `$`, `{`, `}` or control characters, and not as a variable Sqyre sets while a macro runs | New, Rename, Delete | — |
| Program | — | freely, except "temporary" | New, Duplicate, Rename, Delete | General can't be renamed or deleted |
| Item | a program | freely | New, Duplicate, Rename, Delete | — |
| Point | a program, per screen resolution | freely | New, Duplicate, Rename, Delete | — |
| Search Area | a program, per screen resolution | freely | New, Duplicate, Rename, Delete | — |
| Mouse Path | a program | freely | New, Duplicate, Rename, Delete | — |
| Mask | a program | freely | New, Duplicate, Rename, Delete | — |
| Atlas | a program | freely | New, Duplicate, Rename, Delete | — |
| Overlay Button | a program | after the macro it starts | New, Delete | the Quick Access Hub can't be deleted |
| Icon Variant | an item | freely; an item's first is "Original" | New, Duplicate, Rename, Delete | Original can't be renamed or deleted; an item's last variant can't be deleted |

- A kind offers only the changes its row lists, wherever a change starts: its list's New, its row menus, shortcuts and the command palette. Editing an entity's fields is not one of them; every kind's fields can be edited, an action's name included.

### Names

- A name is unique within its kind and owner. An action is the one kind known by its place rather than its name, so its name is a label two actions may share. Different kinds may share a name: a point and a search area can both be "Bag".
- Two names are the same name when they differ only in letter case or in spaces around them: "Farm", "farm" and " FARM " are one name. Case compares alike in every language, with no language's own rules: "Straße" and "STRASSE" are one name, as is an "é" typed as one character or two, but the Turkish "İ" is not "i". A name keeps the spelling it was given, and renaming to another spelling of the same name changes the spelling.
- A reference names the entity whose name is the same name, however the reference spells it, and follows that entity's rename and delete.
- Tags are names too, one per `/` segment: "Farm/Wheat" and "farm / wheat" are one tag, in macro and item tags, Image Search tag filters and priorities, and hotkey tag filters. A tag whose first segment is a program follows its rename and delete in any case; an Image Search tag filter follows the rename alone, as without it the search would let more through. Where one tag is spelled several ways, it shows the spelling that sorts first, capitals before lower case: "Farm" over "farm".
- A tag is renamed at its group's header in the left bar's submenu ([lists.md](lists.md#selection-and-keys)), its last segment alone. The new name is everywhere at once, as one step to undo: on macros, items and programs, in Image Search tag filters and priorities and in the chosen hotkey tags, and the tags under it go with it. The group of a program's name renames the program. Onto a tag already in use, a prompt asks first: **Merge** makes the two one, and Cancel leaves the name in its field. An empty name is refused.
- New takes the name typed in the form, or "New ‹Kind›" when it is blank, and adds a counter ("New Item 2") while that name is taken or reserved. A macro imported from the AI or YAML Macro Builder is new the same way.
- New in the macro list makes the macro as "New Macro", with a counter while that is taken, selects it and opens its row for its name to be typed: Enter saves it, as an undo step of its own, and Esc keeps the name it got. A search or a closed group that would hide the row gives way. Duplicate, an import and a recording open no name.
- Every rename of a kind is the same rename, wherever it starts: a macro renamed in its list row, in the window's title ([shell.md](shell.md#panels)) or by saving its YAML under a new name gets the same name checks, and its references and overlay buttons follow.
- Enter in a name field renames; there is no Rename button beside it. Leaving the field renames nothing and keeps what was typed, which New may take; going elsewhere asks about it ([fields.md](fields.md#saving)). The field icon's tooltip says that Enter renames, or that renaming is unavailable, and then Enter does nothing.
- Rename, wherever it starts (a double click in a list, the row menu, or the command palette), selects what it names and puts the keyboard in its name field, all of the name selected. A macro is renamed in its row of the macro list, whose panel opens if it is closed ([lists.md](lists.md#selection-and-keys)). A program is renamed in its form in the middle. Any other program entity is renamed in its form on the right, on the tab that has that form. An icon variant is renamed in the name field under the item's variants, which names the selected one. Asking for Rename again keeps what is already typed and selects all of it. Screen Cap and Match Check list without changing what they list, so Rename does nothing there ([data-editor-forms.md](data-editor-forms.md)). A variant is added by picking an image; an item's first variant is Original, and adding one under a name the item already uses asks to overwrite that variant's image.
- A macro that does not load keeps its name: it stays in `db.yaml` as written, and New, import and rename treat its name as taken ([shell.md](shell.md)).
- Macros and programs are saved in `db.yaml` under their names only, as their keys, each name once: a macro entry that also writes `name:` inside does not load, and an entry whose name is another spelling of one written before it does not load, so the name stays the first one's.
- Entries that do not load are told apart by their spelling. Deleting, repairing or renaming onto one touches that entry alone; while another entry holds the same name, its references, overlay buttons and files stay. A rename to the very spelling of one asks as for any taken name, and its YAML is not saved back under a name another macro holds.
- A program's entities are saved under their names only, each name once, in name order. A program that holds one name twice, spelled the same way, does not load; one that holds two spellings of one name ("Bag" and "bag") loads both, for the library to report.

### Belonging

- What belongs to an entity follows it: renaming a program renames the program part of every reference to its entities, and renaming an item renames its icon variants.
- Deleting an entity deletes what belongs to it.
- An entity named after another follows that one: an overlay button is renamed and deleted with its macro, in every program, and is made only for a macro that exists, once per program.
- A point or search area is one entity at every screen resolution its program records it at, each resolution holding its own position: a rename, duplicate or delete changes it at every resolution, and New adds it at one, where a name taken at that resolution gets a counter.

### References

- A reference is any stored field that names an entity: macro action fields (Move point, Follow Path path and start point, search areas, Image Search targets, Run Macro, Navigate Select program and atlas; its In atlas and In collection name variables, not entities), macro and program tags, atlas members, item masks, overlay button points and visibility gates, and hotkey tag filters.
- A point or search-area reference names its program and its entity, `Program~Name`, with `@cells` after a search area (a Move point may be a cell picked in a grid). Program and entity names compare by key, as names do. A reference without its program, or with a variable inside other text, is reported by validation, names nothing, and is kept as written.
- An item reference (an Image Search target, an overlay button's item) names its program and its item, `Program~Item`, with `~Variant` for one of the item's icons, or is one whole `{variable}` whose value, when the search runs, is item references, one per line. Its names compare by key. A target without its program, with an empty part, or with a variable inside other text (`Game~{x}`: set a variable to the reference and use `{that}` instead) is reported by validation, saving included, names nothing, and is kept as written.
- Rename rewrites every reference to the entity and to what belongs to it.
- Delete clears every reference to the entity and to what belongs to it. A single field is left empty and validation reports it; an entry in a list (an Image Search target, a tag) is removed.
- The library keeps each macro checked: every change and every undo checks again each macro it saves differently. A macro that loads but fails its check is unrunnable; it stays in the library and is listed with why, beside the entries that did not load.
- A change is all or nothing: when saving fails, nothing changes.

### Renaming onto a taken name

- Every kind may be renamed onto a name its kind already uses in the same owner. The entity holding that name is replaced, and the user chooses how:
  - **Overwrite**: the replaced entity and what belongs to it go. References to the replaced entity name the one taking over. A reference to something that belonged to it is kept when the one taking over has something of that name, and cleared when it does not.
  - **Clear**: the replaced entity and what belongs to it go, and every reference to them is cleared, as on delete.
- The one taking over keeps its own fields under every choice.

### Asking first

- Which changes ask first is in [surfaces.md](surfaces.md). The prompt lists every reference that will change, one line per reference as "holder — field" (the field as the editor labels it), before anything changes. Past twelve lines it says how many more there are. Deleting a macro lists the Run Macro actions it clears and the overlay buttons that go with it.
- A rename onto a taken name offers **Overwrite**, **Clear** and **Cancel**; Enter chooses Overwrite. The answer renames to the name the prompt asked about, whatever is saved while it waits. It lists every reference to the replaced entity and what belongs to it, and marks the ones Overwrite would clear.

### Files

- An entity's files follow it: item icons and icon variants, search-area images, and a program's image folders are renamed with it and removed with it. A deleted entity's files go to the trash, and undo brings them back.
- A program's process icon is one of its files: setting it, replacing it and removing it are each one change, and undo restores the file it replaced.
- A Mouse Path's positions are one file of its own, which follows it like any entity's. A path whose file is missing or can't be read says so in its form, and a run that may follow it does not begin ([playback-input.md](../runtime/playback-input.md)); the file is left as it is.
- Every file an Overwrite replaces goes to the trash too. Startup empties trash older than 30 days.
- A change and its files are all or nothing: when a file can't be written, moved or removed, or the save fails, every move is undone and nothing changes.
- An item's icon files are read at load as its variants: `Item~Variant.png` is variant "Variant" of the item whose key "Item" is, whatever its spelling. When two files name one variant in two spellings ("Gold" and "gold"), the first in sorted order is kept and the other is left on disk. A file whose item or variant part could not be such a name is left on disk too.
- An icon variant is its file: when the file can't be written, moved or removed, nothing changes.
- A file is never moved onto another. A rename that changes only capitals is refused where the file system holds a second file under the new spelling.

## Examples

### Kinds

- the one where each kind's changes are read from the Kinds table → they are the changes the kind allows: an action can be moved and not renamed, an overlay button only made and deleted  
  `Test: crates/sqyre-domain/tests/kinds_table.rs::the_kinds_table_lists_the_changes_each_kind_allows`
- the one where the root loop is deleted, duplicated or moved, and where the seeded Quick Access Hub is deleted → each is refused
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::actions_are_made_duplicated_moved_and_deleted_but_never_the_root`
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::the_hub_seeds_through_the_door_and_creation_still_refuses_its_name`

### Names

- the one where names that differ only in case, in spaces around them, in how an accent is typed, or as "ß" and "ss" are compared → each pair is one name; "İ" and "i" are two, and so are "my farm" and "myfarm"  
  `Test: crates/sqyre-domain/src/names.rs::name_key_table`
- the one where a Run Macro naming " inner" follows the macro "Inner" when it is renamed to "Core", then deleted as "CORE" → the reference is renamed, then cleared  
  `Test: crates/sqyre-domain/src/entity_refs.rs::run_macro_follows_its_macro_spelled_in_another_case`
- the one where a Navigate Select names program "game" and atlas "grid", and the atlas "Grid" in "Game" is renamed to "Map" → the atlas reference is renamed  
  `Test: crates/sqyre-domain/src/entity_refs.rs::navigate_select_follows_its_atlas_spelled_in_another_case`
- the one where a Run Macro names "STRASSE" and the macro is named "Straße" → the caller runs Straße's actions  
  `Test: crates/sqyre-executor/src/run/tests.rs::run_macro_finds_its_macro_by_name_key`
- the one where a macro named "demo" is imported while "DEMO" exists → it is saved as "demo 2"  
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::an_import_gets_a_free_name_in_both_builders`
- the one where a program holds items "bag", "Apple" and "Bag" → they load in the order Apple, Bag, bag, and Bag and bag are reported as one name twice; an item written as "Bag" twice does not load  
  `Test: crates/sqyre-domain/src/program.rs::entities_keep_name_order_and_report_twins`  
  `Test: crates/sqyre-domain/src/program.rs::a_name_is_read_once_and_written_only_as_the_key`
- the one where db.yaml holds macros "Farm", "farm" and " FARM" → Farm loads; the other two stay in db.yaml as written and do not load, and "farm" finds Farm  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_second_spelling_of_a_taken_name_does_not_load`  
  `Test: crates/sqyre-persist/src/library/tests.rs::names_are_looked_up_by_key`
- the one where Farm loads, "farm" and "FARM" do not, and Caller runs Farm: "FARM" is deleted, then Farm → Caller still runs Farm and "farm" stays; then Caller's reference is cleared and "farm" still stays  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_twin_that_does_not_load_goes_alone_and_stays_when_the_other_goes`
- the one where program Game loads, "game" does not, and "game" is deleted → Game and its icons stay  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_program_twin_that_does_not_load_goes_without_the_others_files`
- the one where Farm is renamed "farm" while an entry written "farm" does not load → it asks; Overwrite replaces that entry alone  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_rename_onto_a_twins_spelling_asks_first`
- the one where the YAML of "farm" is saved while Farm loads → refused as "farm", saved as "Barn", and Farm is unchanged either way  
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::yaml_builder_refuses_a_twin_under_the_name_another_macro_has`  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_document_replaces_only_the_entry_it_was_read_from`
- the one where a macro is saved to db.yaml → it is written under its name, with no `name:` inside; an entry that writes one does not load  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_macro_is_written_under_its_name_only_and_saves_byte_stable`  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_name_written_inside_a_macro_entry_does_not_load`
- the one where New is given a blank name twice, "FARM" while "Farm" exists, and "quick access hub" → "New Macro", "New Macro 2", "FARM 2" and "quick access hub 2"; the library is unchanged until the change is made
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::new_takes_the_typed_name_or_new_kind_with_a_counter_while_taken_or_reserved`
- the one where a point and a search area are both made "Bag" in one program → both exist side by side, each under its own kind
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_point_and_a_search_area_may_share_a_name`
- the one where db.yaml holds a macro that does not load named Bad → New "bad" lands as "bad 2", and renaming Good onto "bad" is refused
  `Test: crates/sqyre-persist/src/library/tests.rs::a_macro_that_does_not_load_holds_its_name`
- the one where a variant's row menu Rename is picked, the new name typed and Enter pressed → the variant is renamed and its file follows; Enter in the item's own name field then renames the item
  `Test: crates/sqyre-app/src/data/entities/tests.rs::a_variants_menu_rename_goes_to_its_name_field`
- the one where Rename is picked in the menu of a program, an item, a point, a search area, a mask, an atlas and an icon variant → each shows its form, with the keyboard in its name and all of the name selected; typing replaces it, and Enter saves it
  `Test: crates/sqyre-app/src/data/entities/tests.rs::rename_in_any_menu_goes_to_the_name_field`
- the one where Original is selected and another name is typed for it, then Enter pressed → it keeps its name, and its row menu offers no Rename
  `Test: crates/sqyre-app/src/data/entities/tests.rs::an_original_icon_keeps_its_name`
- the one where New is pressed and "Silo" typed, then New again and "Silo" typed and Esc pressed → the macros are Silo and New Macro, and undoing takes back the second macro, the name, then the first macro
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_new_macro_is_named_in_its_row`
- the one where New is pressed with the list searched for "Farm", with its group closed, then searched for "new" → the search is cleared, the group opens, and the last search stays, as it matches
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_new_macros_row_shows_whatever_hides_it`
- the one where a new name is typed in a macro's row, then Enter is pressed → typing renames nothing, Enter renames the macro, and it stays selected
  `Test: crates/sqyre-app/src/confirms/tests.rs::rename_keeps_selection`
- the one where a macro, a program, an item and an icon variant are each renamed to their own name in capitals → each is saved with the new spelling
  `Test: crates/sqyre-app/src/confirms/tests.rs::a_name_typed_in_other_capitals_is_saved_with_them`
- the one where program Game's name is typed as "GAME", Macros is picked, and the question is answered with Save → the program is "GAME" and Macros shows
  `Test: crates/sqyre-app/src/unsaved/tests.rs::saving_a_program_name_in_other_capitals_goes_on`
- the one where General is renamed, deleted, or another program is renamed onto "general" → each is refused
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::general_can_not_be_renamed_deleted_or_replaced`
- the one where tags "Farm / wheat", "farm/Wheat" and "farm//wheat/" are compared → they are one tag; "Farm Wheat" is another  
  `Test: crates/sqyre-domain/src/names.rs::tag_paths_key_segment_by_segment`
- the one where one tag is spelled "farm", "Farm" and "FARM" → it shows as "FARM"; spelled "farm" and "Farm" → "Farm"  
  `Test: crates/sqyre-domain/src/names.rs::shared_spelling_is_the_first_by_code_point`  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_group_shows_its_tags_first_spelling`
- the one where "Farm" is renamed "Crops" among tags "farm / Wheat", "Farm", "Farmer" and "Crops" → "Crops/Wheat", "Crops" once, and "Farmer"  
  `Test: crates/sqyre-domain/src/entity_refs.rs::a_renamed_tag_takes_those_under_it_along`
- the one where a macro and a program have the tag Game/raid, renamed Boss → both have Game/Boss, as one change  
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_renamed_tag_is_renamed_on_macros_and_programs`
- the one where tag Loot is renamed onto GAME, then to its own name in capitals, then to nothing → the first is refused until told to merge, the second goes through, the last is refused  
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_tag_is_joined_with_another_only_when_told_to`
- the one where Farm is renamed "crops" while Crops is a tag, and Cancel, then Merge, is clicked → the name stays in its field, then both are one tag, once on a macro that had both  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_tag_renamed_onto_another_asks_before_it_merges`
- the one where the group of program Game is renamed Quest → the program is Quest, with its macros' tags; General has no Rename  
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_programs_tag_renames_the_program`
- the one where an Image Search has the tag filters +Game/rare and -game, and Game is renamed Quest, then deleted → they read +Quest/rare and -Quest, and stay when it is deleted  
  `Test: crates/sqyre-domain/src/entity_refs.rs::image_search_tags_follow_a_rename_and_outlive_a_delete`
- the one where tags " game / Raid", "GAME" and "Gamer" follow program "Game" renamed to "Quest", then deleted as "QUEST" → "Quest/Raid" and "Quest", then both are dropped; "Gamer" stays  
  `Test: crates/sqyre-domain/src/entity_refs.rs::a_tag_follows_its_program_spelled_in_another_case`
- the one where Image Search includes "rare" and excludes "-HOLY" → items tagged "RARE" are searched, and one also tagged "holy" is not  
  `Test: crates/sqyre-domain/src/item_sort.rs::tag_filters_match_tags_by_key`

### References

- the one where Image Search targets are "Game~Bag", "game~bag~Gold", "{Items}", "Bag", "Game~{x}" and "Game~" → the first three are an item, a variant and a variable; the rest are kept as written and validation reports them, saving included; a variant renamed or deleted under any spelling of its program and item is followed  
  `Test: crates/sqyre-domain/src/item_ref.rs::an_item_target_is_an_item_a_variant_or_one_variable`  
  `Test: crates/sqyre-domain/src/item_ref.rs::a_target_follows_its_program_item_and_variant_by_key`  
  `Test: crates/sqyre-validate/src/lib.rs::tests::a_malformed_item_target_is_reported_on_save`
- the one where a reference is saved as "Spot" (no program) or "Game~{name}" → validation reports the field, saving included; "{Target}" and "Game~Grid@1,1-1,1" pass  
  `Test: crates/sqyre-validate/src/lib.rs::a_reference_must_name_its_program_or_be_one_variable`
- the one where text that is not a reference ("Spot", "Game~Grid@0,1-1,1") is read → it is kept as written and saved back unchanged  
  `Test: crates/sqyre-domain/src/coord_ref.rs::text_that_is_not_a_reference_is_kept_as_written`
- the one where a new macro is made while db.yaml can't be written → the change says it was not saved and nothing changes; the next change that saves clears the failure  
  `Test: crates/sqyre-persist/src/handle/tests.rs::when_the_save_fails_nothing_changes_and_the_failure_is_kept_until_a_save_succeeds`
- the one where New is followed by a rename onto the name it just took → both are refused and nothing changes  
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_refused_op_commits_nothing`
- the one where program Game is renamed "Quest" while the hotkey tag filters hold "game/raid" → the prompt lists the filter, and the filter becomes "Quest/raid"  
  `Test: crates/sqyre-persist/src/handle/tests.rs::live_tag_filters_follow_a_program_rename_and_show_in_its_preview`
- the one where "game~spot" is followed through a rename of point Spot to Mark, then of program GAME to Farm, then a delete of program farm → "game~Mark", then "Farm~Mark", then cleared; a cell of search area "grid" follows its search area, not a point of that name  
  `Test: crates/sqyre-domain/src/coord_ref.rs::a_reference_follows_its_entity_and_program_by_key`
- the one where point Close is deleted while Farm's Move names "Game~Close" → the Move's point is cleared and Farm is listed as unrunnable; undo gives Close back and Farm runs again  
  `Test: crates/sqyre-persist/src/history/tests.rs::clearing_a_reference_a_macro_needs_makes_it_unrunnable_until_undone`
- the one where db.yaml holds a macro whose Move has no point → it loads and is listed as unrunnable with "Mouse Move: set Point"  
  `Test: crates/sqyre-persist/src/library/tests.rs::a_macro_that_loads_invalid_is_listed_as_unrunnable`
- the one where Farm, with an overlay button in Game and a Caller running it, is deleted → the confirm lists Caller's Run Macro reference and Farm's overlay button among what goes
  `Test: crates/sqyre-app/src/confirms/tests.rs::deleting_a_macro_lists_its_overlay_buttons`

### Belonging

- the one where macro Inner is renamed "Core" and Farm "Harvest" → Farm's Run Macro names "Core", Farm's overlay button is Harvest's, and the prompt lists "macro “Farm” — Run macro: Macro"
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_rename_follows_every_reference_and_the_overlay_buttons_named_after_it`
- the one where Inner, then Farm, is deleted → the Run Macro naming Inner is emptied, and Farm's overlay button goes
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_deleted_macro_clears_its_references_and_takes_its_buttons`
- the one where an overlay button is made for "INNER", for "Bake" (no such macro) and for "farm" (Game has one) → the first is named "Inner"; the others are refused
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::an_overlay_button_is_named_after_a_macro_once_per_program`
- the one where point Close, recorded at two resolutions, is renamed "Exit" and then deleted → it is renamed at both and the Move and atlas member follow; then it goes from both, the Move is emptied and the member leaves its atlas; program Other's Close is untouched
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_point_is_renamed_and_deleted_at_every_resolution`
- the one where point "Close", then "close", is made at a resolution Game has not recorded → "Close" joins the point at the other resolutions; the second is "close 2"
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_point_is_made_at_one_resolution_beside_its_other_positions`
- the one where point Close, recorded at two resolutions, is duplicated → a "Close 2" copy lands at both resolutions beside the original, and the other program's Close is untouched
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_point_is_duplicated_at_every_resolution`
- the one where search area Inv is recorded at a second resolution, renamed Zone, then deleted → it is renamed at both resolutions with its atlas member following, then gone from both
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_search_area_is_renamed_and_deleted_at_every_resolution`
- the one where a program holds an item masked by Round, an atlas of point Close and an overlay button on "Game~Close", and Close, Round and the program are renamed → the member, the button's point, the mask and the tag follow; a deleted point leaves the atlas and empties the button's point
  `Test: crates/sqyre-domain/src/entity_refs.rs::a_program_follows_changes_to_its_own_entities_and_its_name`
  `Test: crates/sqyre-domain/src/entity_refs.rs::a_deleted_atlas_member_leaves_its_atlas_and_a_single_field_is_emptied`
- the one where an overlay button's gate names item Bag and search area Inv, and both are renamed, then the item is deleted → the gate follows both renames, and its item list empties
  `Test: crates/sqyre-domain/src/entity_refs.rs::an_overlay_gate_follows_the_item_and_area_it_names`

### Files

- the one where mouse path Open is made, re-recorded, duplicated, renamed Shut and deleted → `Open.csv` follows it each time, and five undos leave the folder as it was
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_mouse_paths_file_follows_it_and_undo_restores_it`
- the one where line 2 of `Bad.csv` has two numbers and `Gone.csv` is missing → the rest of the library loads, each path says why it has no steps, and saving Bad leaves its file as it is
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_mouse_path_without_a_readable_file_says_why_and_keeps_the_file`
- the one where item Bag's icon files are `Bag~Original.png`, `bag~Gold.png`, `Bag~Gold~2.png`, `Other.png` and `Sword~Original.png` → Bag holds Gold and Original, Sword holds Original, and the other two stay on disk
  `Test: crates/sqyre-persist/src/library/tests.rs::loading_reads_each_items_icon_variants`
- the one where item Bag's icon files are `Bag~Gold.png` and `Bag~gold.png` → Bag holds Gold, and `Bag~gold.png` stays on disk
  `Test: crates/sqyre-persist/src/library/tests.rs::two_spellings_of_one_variant_load_the_first_in_sorted_order`
- the one where a new image is added under an item's existing "Original" with overwrite → Original's image is the new one, the old bytes wait in the trash, and undo restores them
  `Test: crates/sqyre-persist/src/handle/tests.rs::overwriting_a_variants_image_puts_the_old_bytes_in_the_trash_and_undo_restores_them`
- the one where an item loaded from disk holds only "Gold" and it is deleted → it is refused, as Original is: an item keeps its last variant
  `Test: crates/sqyre-persist/src/handle/tests.rs::original_is_fixed_and_an_items_last_variant_is_kept`
- the one where a variant is added, renamed, duplicated and deleted, then each undone → every file is back where it was
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_variants_file_is_written_renamed_duplicated_and_deleted_and_undo_restores_it`
- the one where program Game is renamed Quest → its icon folder and process icon move, and undo moves them back
  `Test: crates/sqyre-persist/src/handle/tests.rs::renaming_a_program_moves_its_icons_and_process_icon_and_undo_moves_them_back`
- the one where a program is renamed while its icon folder cannot take the new name → nothing moved, db.yaml and the library are unchanged
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_failed_file_step_moves_every_file_back_and_saves_nothing`
- the one where an edited form is saved while db.yaml cannot be written → its edits stay and it still counts as unsaved, the problem shows on it, and saving again once it can be written lands them (every kind of form)
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::a_refused_save_keeps_the_macro_settings_edits`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::a_refused_save_keeps_the_action_edits`
  `Test: crates/sqyre-app/src/macros/variables/tests.rs::a_refused_save_keeps_the_variable_edits`
  `Test: crates/sqyre-app/src/data/draft/tests.rs::a_refused_save_keeps_every_data_editor_edit`
- the one where db.yaml cannot be saved after the icons moved → the icons move back and the library is unchanged
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_failed_save_after_the_files_moved_puts_them_back`
- the one where item Bag is renamed Sack → its variant files move with it, and undo moves them back
  `Test: crates/sqyre-persist/src/handle/tests.rs::renaming_an_item_moves_its_variant_files_and_undo_moves_them_back`
- the one where search area Inv is renamed and then deleted → its image moves with the rename, then goes to the trash, and undoing both restores it; an image an older version kept for mask Round stays where it is throughout
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_search_areas_image_follows_rename_delete_and_undo_and_a_masks_stays`
- the one where program Game is deleted → its icon folder and process icon go to the trash, and undo brings them back
  `Test: crates/sqyre-persist/src/handle/tests.rs::deleting_a_program_trashes_its_files_and_undo_restores_them`
- the one where Game's process icon is set, replaced and removed → each step is one undo step, the replaced bytes wait in the trash, and undoing walks every step back
  `Test: crates/sqyre-persist/src/handle/tests.rs::a_programs_icon_is_set_replaced_and_removed_and_undo_restores_it`
- the one where the trash holds an entry older and one younger than thirty days at startup → the old entry is emptied and the recent one stays
  `Test: crates/sqyre-app/src/tests.rs::load_prunes_old_trash_and_keeps_recent`

### Renaming onto a taken name

- the one where Inner is renamed "farm" while Farm exists → it is refused until Overwrite or Clear is chosen; Overwrite keeps Inner's fields under "farm"; Clear also clears every reference to Farm and its overlay buttons
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_rename_onto_a_taken_name_asks_and_then_overwrites_or_clears`
- the one where program Other (with a point Close) overwrites Game (with Close, search area Inv and atlas Grid) → the Move to "Game~Close" is kept, the references to Inv and Grid are cleared, and Game's own entities go
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::overwriting_a_program_keeps_references_the_survivor_can_answer`
- the one where variable "count" is renamed "TOTAL" while "total" exists → it is refused until a choice is made, then "total" goes
  `Test: crates/sqyre-persist/src/op/apply/tests.rs::a_variable_is_renamed_within_its_macro`
- the one where Farm is renamed "bake" while Bake exists and Caller runs Bake, and Enter is pressed at the prompt → the prompt lists Caller's Run Macro reference unmarked, Enter chooses Overwrite, and "bake" is Farm under its taken-over name with the reference kept
  `Test: crates/sqyre-app/src/confirms/tests.rs::renaming_a_macro_onto_a_taken_name_asks_and_enter_overwrites`
- the one where Other is renamed "game" while Game exists, Farm moves to Game~Close and searches Game~Inv, and Other also has Close → the prompt says in bullets under each answer what it does, marks the Image Search reference "(Overwrite clears it too)" and leaves the Mouse Move reference unmarked; Cancel changes nothing
  `Test: crates/sqyre-app/src/confirms/tests.rs::renaming_a_program_onto_a_taken_name_marks_what_overwrite_clears`
- the one where Sword is renamed "Gem" while Gem exists, and an overlay button's Disable saves while the prompt waits → Overwrite and Clear still make Sword the one Gem, and Cancel keeps both
  `Test: crates/sqyre-app/src/confirms/tests.rs::an_entity_rename_lands_after_a_commit_under_its_prompt`
- the one where a YAML document for Farm is renamed "barn" while Barn exists and Save is clicked → the prompt asks first, and Overwrite lands the document under Barn in Farm's place
  `Test: crates/sqyre-app/src/confirms/tests.rs::yaml_save_onto_a_taken_name_asks_before_landing`

## Questions

(Keep both on a rename onto a taken name: no, decided 2026-12-09; the prompt offers Overwrite, Clear and Cancel. Program-less coordinate references: none, decided 2026-12-12; every reference names its program.)
- the one where variant "Gold" is renamed "gold" and the disk also holds a file "Bag~gold.png" → refused, and both files stay as they were  
  `Test: crates/sqyre-persist/src/files/tests.rs::a_case_only_rename_onto_another_file_is_refused`

## Out of scope

- Settings fields and backups: they are not named entities
- How a prompt looks and which keys answer it ([surfaces.md](surfaces.md))
