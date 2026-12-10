# Plan: one pipeline for every entity change

Status: done (2026-12-10). Phases 0 and 1 were done on 2026-12-09, Phases 2 to 7 on 2026-12-10; Merge stays a follow-up. Scope: `sqyre-domain`,
`sqyre-validate`, `sqyre-persist`, the Data Editor and macro list in
`sqyre-ui`, and the macro editor in `sqyre-app`. Behavior: the general map
[`docs/examples/ui/entities.md`](../examples/ui/entities.md).

Order: Phase 1 here, then Phases 0–2 of
[`one-field-table.md`](one-field-table.md) (the action field table and its
walk), then Phase 2 onward here. The field table needs `EntityKind::Macro`
and `EntityKind::Variant` from step 3. Phase 2 here needs the field walk, so
following references needs no per-action code.

## Why

`EntityKind` names every kind of program entity in one place, but what a
create, rename, overwrite or delete *does* is decided by each caller:

- Macros are not an entity kind. Renaming one has its own path, and deleting
  one leaves Run Macro actions naming a macro that is gone.
- Programs are an entity kind but not a `ProgramEntity`: their own create,
  rename and delete functions, error shapes (`Message`, `NotFound(String)`
  instead of `EntityExists` / `EntityNotFound`), and a New that picks unique
  names in the UI instead of in persist.
- Icon variants are files the UI writes directly, with their own rules and
  errors.
- Callers update references by hand (`follow_change` in four places). Entity
  deletes skip settings, so the delete preview walks more holders than the
  delete does.
- Both Overwrite paths delete the replaced entity without updating
  references, and swallow the delete's errors and warnings
  (`data_editor/persist.rs` `apply_update` and `save_entity`).
- The macro editor restores memory when a save fails; the Data Editor does
  not.
- Name checks are duplicated: the UI and persist each validate, and the
  "temporary" program name is refused only on New, not on rename.
- Deleting or renaming General is not refused, though it holds the Quick
  Access Hub, which is.
- `ProgramData` fields, `programs_mut` and `overlay_button_mut` are public, so
  any crate can change the catalog without validation or normalization.
- Which action fields refer to which kind is known in three places: the
  reference walk in `Macro::apply_entity_change` (ending in a catch-all arm),
  the YAML Builder's completions (by key string), and the wire schema's
  `CoordRef` (which does not say what it refers to).

## Decisions

- Every kind in the map's Kinds table is an entity, including macros, programs
  and icon variants. Out of scope: macro-tree actions, macro variables,
  settings fields and backups.
- Deleting anything clears every reference to it and to what belongs to it.
- A rename onto a taken name, for every kind, lets the user choose:
  **Overwrite** (references to the replaced entity name the one taking over;
  references into what belonged to it are kept where the one taking over has
  that name, cleared where not) or **Clear** (as delete). The one taking over
  keeps its fields. **Merge** is deferred to a follow-up plan (decided
  2026-12-09, see [`structural-duplication.md`](structural-duplication.md)):
  it adds behavior rather than removing duplication.
- Deleting a macro clears Run Macro actions that call it, and its confirm
  lists them with the overlay buttons that go with it.
- The delete prompt and the rename-onto-a-taken-name prompt list every
  reference they change, from a preview that runs the same code as the change.
- Icon variants can be renamed. Original, General and the Quick Access Hub
  can't be renamed or deleted.
- An icon variant belongs to an item. Renaming the item renames its variants
  and the Image Search targets that name them.
- General can't be renamed or deleted.
- New entities are named "New ‹Kind›", so a new macro becomes "New Macro"
  (today "new macro").
- A change is all or nothing: when the save fails, memory and disk stay as
  they were. Attached files (icons, images, folders) are best-effort and
  reported. A variant's file *is* the variant, so a failed write stops the
  change.

- No **Keep both** choice (decided 2026-12-09): the rename prompt offers
  Overwrite, Clear and Cancel only.

## End state

```rust
// sqyre-domain
pub enum EntityKind { Macro, Program, Of(ProgramEntityKind), Variant }
pub enum EntityTarget {
    Macro(String),
    Program(String),
    Of { kind: ProgramEntityKind, program: String, name: String },
    Variant { program: String, item: String, name: String },
}
impl EntityKind {
    pub const ALL: [Self; 9];
    pub const fn spec(self) -> &'static KindSpec;
}
pub trait RefHolder {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit>;
}

// sqyre-persist
pub struct Library { macros: Vec<Macro>, catalog: ProgramCatalog } // private
pub enum EntityOp {
    Create { kind, owner, preferred, value: Option<EntityValue> },
    Update { target, value: EntityValue },
    Rename { target, new_name, replace: Option<Replace> }, // Overwrite | Clear
    Delete { target },
}
impl Library {
    pub fn preview(&self, ops: &[EntityOp], extra: &[&dyn RefHolder])
        -> Result<ChangeReport>;
    pub fn commit(&mut self, ops: &[EntityOp], extra: &mut [&mut dyn RefHolder],
        save: impl FnOnce(&Library) -> Result<()>) -> Result<ChangeReport>;
}
```

`commit` runs the same steps for every kind:

1. Check the ops against the spec: name rule, reserved and fixed names,
   collisions, and the kind's delete guard.
2. ~~Apply them to a clone.~~

3. ~~Call `follow` on every holder: macros, the catalog, settings, and the
   caller's extra holders (the live hotkey tag filters).~~

4. ~~Write file-backed storage (variants). A failure stops here.~~

5. ~~Save. A failure stops here.~~

6. Swap the clone in.
7. Move or remove attached files and report failures as `FsWarn`.

`preview` runs steps 1–3. Variant PNGs reach persist as encoded bytes, so
`sqyre-persist` does not depend on `image`.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behavior changes.
- Every behavior change follows a rule in `entities.md` and, where the map
  gains an Example, adds the test it cites in the same commit
  (`map_citations.rs` checks citations).
- An old API is deleted in the commit that removes its last caller. No shims.
- Each commit gets an explicit pass/issues review verdict.

## Phase 0 — Example Map

1. ~~Add `docs/examples/ui/entities.md`, link it from the README's general
   maps, move the delete-confirm and reserved-name examples into it, and trim
   `data-editor-forms.md` and `prompts.md` to links.~~ Done in `6800e98f`.

## Phase 1 — Domain kind model

Done 2026-12-09 (`6dbc0589`..`2b9fe8b8`). How it came out:

- Each `KindSpec` field is added in the step that first reads it: names,
  storage facts and owner now; the name rule and reserved names with
  step 4; fixed names with step 14; the file layout with step 13. Callers read
  `kind.spec().noun`; the per-fact accessors are gone.
- A reserved name is one only Sqyre gives. Persist creates the recording
  program itself (`ProgramCatalog::reset_recording_program`), the way it seeds
  the Quick Access Hub.
- Reserved names stay a `ValidateError::Reserved` that `PersistError::Validate`
  wraps, rather than a second persist variant. `PersistError::Fixed` exists and
  the hub delete uses it; General and Original follow in step 14.
- `apply_update` still checks the name before its Overwrite delete (now with
  `validate_name`), because dropping the check before step 26 would let an
  invalid rename delete the entity it lands on.
- The Data Editor's form checks are a typed `UpdateError` in `sqyre-ui`.

2. ~~Add `KindSpec` (noun, plural, titles, owner kind, per-resolution,
   coordinate kind, name rule, reserved and fixed names, file layout) and
   `EntityKind::spec`. `noun`, `title`, `title_plural`, `per_resolution` and
   `coord_kind` read from it.~~
3. ~~Add `EntityKind::Macro` and `EntityKind::Variant`, and
   `EntityTarget::Macro` and `EntityTarget::Variant`, plus `EntityKind::ALL`.
   Add a test in `crates/sqyre-app/tests/` that the Kinds table in
   `entities.md` lists exactly the titles in `EntityKind::ALL`, and that each
   row's owner matches the spec's owner kind.~~
4. ~~Add `sqyre_validate::validate_name(kind, name)` from the spec's rule and
   reserved names. Persist and the UI both call it, and the UI's own check in
   `apply_update` goes. Behavior: renaming a program to "temporary" is
   refused.~~
5. ~~Change the persist errors to `EntityNotFound`, `EntityExists`, `Reserved`
   and `Fixed`, each carrying `kind: EntityKind` and the name. Programs and
   macros stop using `Message` and `NotFound(String)` for these.~~

## Phase 2 — One reference walk

Done 2026-12-10 (`990dd6cc`..`9deed657`). How it came out:

- `RefHolder::follow` is implemented by `Macro`, `ProgramCatalog` and
  `UserSettings`; the action-level walk is `ActionKind::follow_fields`.
- Settings do not follow macro renames: `last_selected_macro` is written
  from the selection each frame, so a second writer would duplicate it.
- The macro editor's delete and rename hand an `EntityChange` to every
  macro and the catalog (`follow` in `app/edit/editor.rs`), so deleting a
  macro now clears the Run Macro actions that call it.
- The Data Editor's variant delete follows a `Variant` change and saves.
  Its confirm does not list references yet (step 18's preview).
- With atlas members and item masks in `ProgramCatalog::follow`, a Data
  Editor Overwrite now points them at the one taking over (the map's
  Overwrite rule) and folds duplicate atlas members.

This phase starts after `one-field-table.md` Phase 2. By then every action
reference is a `FieldKind::Ref(EntityKind)` field in the field table, and
`Macro`'s reference walk visits those fields with no per-kind arms
(`one-field-table.md` steps 7, 10 and 14). The YAML Builder's completions
already read the kind from the table.

6. Add the `RefHolder` trait. The `apply_entity_change` methods on `Macro`,
   `ProgramCatalog` and `UserSettings` become `follow`. `Macro::follow` is
   the field walk over `Ref` fields.
7. Macro targets. Run Macro's macro name is a `Ref(EntityKind::Macro)`
   field, so `Macro::follow` renames and clears it with no Run Macro code.
   `ProgramCatalog::follow` renames and deletes the overlay buttons named
   after the macro. `UserSettings::follow` updates the last selected macro.
   Delete `rename_macro_reference`, `rename_macro_buttons` and
   `delete_macro_buttons`. Example: deleting a macro clears the Run Macro
   actions that call it.
8. Variant targets. Image Search targets are `Ref` fields that accept an
   item or a `program~item~variant`. Teach the walk's `Ref` follow the
   variant form, so the targets follow a variant rename and are removed with
   the variant. No per-action code. Example: deleting a variant removes the
   targets that name it.
9. Move the catalog's own references (atlas members, item masks, now
   `drop_refs_to` inside `delete_entity`) into `ProgramCatalog::follow`, so
   the delete preview needs no special case.
10. Add a test that builds a macro from the field table, sets every `Ref`
    field of every action to a target, deletes the target, and checks that
    each field was cleared. A new reference field is followed without code,
    and the test covers it as soon as it is in the table.

## Phase 3 — The `Library` store

Done 2026-12-10 (`069a2f4d`..`50a7627c`). How it came out:

- `Library` also holds the macro entries that did not load (`broken`),
  since their names are taken; `Database::broken` is the saved mirror, and
  Settings' reload replaces the whole library. Writers not yet on `commit`
  use `macros_mut` / `catalog_mut` / `broken_mut` / `parts_mut` until
  Phase 7. Display-name order (`cmp_display_name`) moved to the domain and
  the library keeps its macros in it.
- Step 12 has no commit of its own: the `Entity` trait (with
  `with_entity!` over the nine kinds) landed with `commit` in step 15,
  since an unused internal trait does not build under the lint rules.
- Step 13: `KindSpec::files` (`FileLayout`) drives every file move and
  removal (`programs/files.rs`); icon variants have no layout because the
  file is the variant, staged by `commit` (`library/staged.rs`).
- Step 14: `KindSpec::fixed` (General, the Quick Access Hub, Original);
  the item's-last-variant check is `PersistError::OnlyVariant` in
  `commit`, and the UI keeps its own until step 22.
- `RefHolder::preview` reports without changing (`delete_preview` went).
- `ChangeReport` has `created`, `updated`, `changes`, `edits`, `fs_warn`.
- The catalog's rename and delete split into a record change (what
  `commit` applies) and its files (what follows after the swap).

11. Add `Library { macros, catalog }` with private fields and read
    accessors. `Workspace` holds one `library` in place of its `macros` and
    `catalog`, and `Database::save_working_copy` takes `&Library`. Moves
    only.
12. Generalize `ProgramEntity` into one internal `Entity` trait implemented
    for macros, programs, the six program kinds and file-backed variants.
    `with_entity_type!` covers all nine kinds.
13. File side effects on rename and delete come from the spec's file layout;
    the folder list for a program rename or delete is built from the
    per-kind layouts. The hand-written matches in `rename_entity`,
    `delete_entity` and `rename_program_asset_dirs` go.
14. One `check_delete` / `check_rename` hook per kind: the Quick Access Hub,
    General, Original, and an item's last variant. Example: renaming or
    deleting General is refused.
15. Add `EntityOp`, `EntityValue`, `ChangeReport`, `Library::preview` and
    `Library::commit` with clone-and-swap, including several ops in one
    commit. `generation` stays correct across the swap and the reload in
    `save_and_reload_catalog`. Example: a failed save leaves the entity,
    its references and the list as they were.
16. Add a test that loops over `EntityKind::ALL` and checks, for each kind,
    that:
    - New names count past taken and reserved names.
    - A rename onto a taken name with no choice returns `EntityExists`;
      Overwrite and Clear each leave the references the map describes.
    - Reserved and fixed names are refused.
    - `preview` reports exactly the edits `commit` makes.
    - After a delete, no reference names the entity or what belongs to it.
    - After a rename, every reference names the new name.
    - A failed save changes nothing.
    - Files follow a rename.

    The map's Examples cite this test, so a new kind is covered as soon as it
    is added to `ALL`.

## Phase 4 — Every caller through `commit`

Step 17 done 2026-12-10 (`4a7bb40d`, `f5053a6d`): an Update on a broken
macro entry repairs it, so the YAML Builder's repair is Update + Rename and
Run Macro actions calling the entry follow its new name. The repair still
picks its free name in the app, since that name skips the entry itself.

17. ~~Macro editor: create, duplicate, AI and YAML import, rename, YAML Apply
    and delete. `save_or_restore` and `rename_in` go. A new macro is "New
    Macro".~~
18. ~~Macro list: the delete confirm renders the preview, replacing
    `delete_confirm_lines`. Example: deleting a macro that two others run
    lists both Run Macro actions and its overlay buttons.~~ Done 2026-12-10
    (`fdb834f4`, `fc44b98d`): both delete confirms list references through
    one `layout::paint_ref_lines`; the macro list reads the `Library`.
Steps 19–23 done 2026-12-10. 19–20 (`f364dcf4`, `d70b14f9`): the Data
Editor reads and writes through the `Library`; New, Update and Delete of
programs and their entities are one commit each, with the live hotkey tag
filters as the extra holder. 21 (`8368af13`): overlay button edits, the
enabled toggle and drag relocation are ops the caller commits;
`overlay_button_mut` goes. 22 (`d7f04b59`): icon variants are added,
overwritten, renamed (new row-menu entry) and deleted through commit, and a
Screen Cap item is one commit of the item and its Original. 23 (`4c10f477`,
`ab6b0455`, `889c10be`): `EntityOp::SetImage` writes or removes a mask's or
search area's image; Add running programs is one commit; the monitor layout,
General seeding and the recorder's temporary points are `Library` methods
outside commit (`library/runtime.rs`), since they are not entity changes.
`DataEditor::persist` and `Database::save_and_reload_catalog` are gone.

19. ~~Programs in the Data Editor: New, Update and Delete. The live hotkey tag
    filters are passed as an extra holder; the hand-written tag sync goes.~~
20. ~~Program entities in the Data Editor: `create_named`, `save_entity` and
    `on_delete`.~~
21. ~~Overlay buttons: `apply_overlay_update` becomes one Update op, with
    picking another macro as a rename inside it. The enabled toggle and drag
    relocation stop using `overlay_button_mut`.~~
22. ~~Icon variants: add, overwrite the image, rename and delete. The file
    code moves from `sqyre-ui` into persist. Creating an item from a screen
    capture is one commit of two ops (item, then its Original variant),
    replacing the hand-written rollback.~~
23. ~~Other writers: process binding, program tags, clearing the temporary
    program's points, saving a search-area image from Screen Cap, removing a
    mask image, and seeding General all go through ops, or through the same
    internal function inside persist.~~

## Phase 5 — Generic UI

Steps 24–25 done 2026-12-10. 24 (`13c9d68f`): `EntityForm` extends
`FormState` rather than replacing it, since the Screen Cap and Match Check
tools load and dirty-check like a form but have no entity; the entity tabs'
New, Update and Delete are one generic path each. 25 (`b7b0a3b0`): each
commit's report is journaled in the `Library`; the app hands every report to
the `ChangeObserver`s (search templates, icon cache, preview tooltips, YAML
Builder, Data Editor) once a frame, so `after_macro_renamed` and the
scattered invalidations are gone.

24. Add an `EntityForm` trait (`load`, `is_dirty`, `is_valid`, `to_value`,
    `reset`, `after_create`) that replaces `FormState`, the five `update_*`
    functions and the per-kind reset arms. `on_new`, `on_update` and
    `on_delete` lose their per-kind matches.
25. Add a `ChangeObserver` trait for the preview cache, icon cache, YAML
    Builder, overlay form and icon picker, Data Editor selection and hotkey
    refresh. The app hands each `ChangeReport` to all of them in one place,
    replacing `after_macro_renamed`, `forget_overlay_macro` and the scattered
    invalidation calls.

## Phase 6 — Renaming onto a taken name

26. ~~`Rename { replace: Some(Overwrite | Clear) }` for every kind, in one
    commit with the follow-up references. Example per choice.~~ Done
    2026-12-10 (`2f58d437`).
27. *(Deferred.)* `Replace::Merge` moved to the follow-up below.
28. ~~The prompt: `would_overwrite` becomes a preview; the prompt offers
    Overwrite / Clear / Cancel, Enter =
    Overwrite, and marks the references Overwrite would clear. Macros and
    overlay buttons stop refusing a taken name and open the same prompt.~~
    Done 2026-12-10 (`050e54d9`, `6c0ac2e1`): `ChangeReport::cleared` lists
    the references a delete clears; one `layout::ReplaceConfirm` is built
    from both answers' previews and used by the Data Editor (overlay buttons
    included) and the macro name field.

## Phase 7 — Lock down

Steps 29–30 done 2026-12-10. 29 (`fd4c5b27`): `ProgramCatalog`'s map was
already private and lends only `&ProgramData`, so removing `programs_mut`,
`catalog_mut`, `broken_mut` and `parts_mut` locks it; the catalog-level
create, rename and delete the `Library` no longer used were removed with
their tests, whose rules `every_kind_follows_the_same_rules` and four new
library tests cover. Other crates build catalogs with
`ProgramCatalog::with` / `apply` over `EntityOp::create_program`,
`create_in` and `update_program`, or from YAML. `macros_mut` stays, as a
slice, for body edits (tree, undo, hotkeys, variables). 30 (`0cc489aa`).

29. Make the `ProgramData` and `ProgramCatalog` maps `pub(crate)` with read
    accessors. Remove `programs_mut` and `overlay_button_mut`, and make the
    old per-kind create, rename and delete functions `pub(crate)`. Tests in
    other crates build data through `Library::commit` or YAML fixtures. No
    test-support feature, since features are unified across the workspace.
30. Add the rule to `crates/AGENTS.md`: entity changes go through
    `Library::commit`. Point to it from the `crate-boundaries` skill.

## Risks

- Each commit clones the macros and catalog; the macro editor already does
  this on every save. Measure drag-relocate saves in step 21.
- List caches key off the catalog's `generation`, which must survive the
  swap and the save-and-reload (test in step 15).
- Phases 4 and 5 are large in `sqyre-ui/src/data_editor`, and many tests
  there build catalogs with `programs_mut`. Step 29 rewrites those tests,
  which is why the lock-down comes last.

## Done when

- Every step is committed, and tests and Example Map citations pass at every
  commit.
- Nothing outside `sqyre-persist` can change a catalog map or the macro list
  except through `Library::commit`.
- The tests in steps 3, 10 and 16 cover every kind in `EntityKind::ALL`.
- Each commit has a pass/issues review verdict.

## Follow-up (out of scope)

- **Merge** on rename onto a taken name (programs, items and macros):
  belongings the one taking over lacks move to it (per resolution bucket for
  points and search areas; overlay buttons per program for macros). Example:
  merging a program keeps the replaced program's points the new one lacks.
  Deferred 2026-12-09; it adds a third resolution path to every kind.
