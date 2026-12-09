# Plan: one pipeline for every entity change

Status: planned. Phase 0 (the Example Map) is done. Scope: `sqyre-domain`,
`sqyre-validate`, `sqyre-persist`, the Data Editor and macro list in
`sqyre-ui`, and the macro editor in `sqyre-app`. Behavior: the general map
[`docs/examples/ui/entities.md`](../examples/ui/entities.md).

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
- Overwriting points every reference to the replaced entity at the entity that
  takes its name.
- Deleting a macro clears Run Macro actions that call it, and its confirm
  lists them with the overlay buttons that go with it.
- Delete and Overwrite confirms list every reference they change, from a
  preview that runs the same code as the change.
- An icon variant belongs to an item. Renaming the item renames its variants
  and the Image Search targets that name them.
- General can't be renamed or deleted.
- New entities are named "New ‹Kind›", so a new macro becomes "New Macro"
  (today "new macro").
- A change is all or nothing: when the save fails, memory and disk stay as
  they were. Attached files (icons, images, folders) are best-effort and
  reported. A variant's file *is* the variant, so a failed write stops the
  change.

## Open questions

These block only the steps named.

- **Overwriting what holds other entities** (steps 26–27). When program B is
  overwritten by program A, what happens to references to B's entities?
  1. Kept where A has an entity of that name, cleared where it does not. The
     rule is that no reference names something that is gone. A reference can
     end up naming a different entity with the same name. The confirm lists
     it.
  2. All cleared, since everything in B is replaced. Only references to B
     itself point at A.
  3. Merged: B's entities that A lacks are kept. Then nothing is cleared, but
     that is a merge, not an overwrite.
  4. Not offered: a rename onto a taken program or item name is refused, as
     it already is for macros and overlay buttons.

  The same choices apply to an item's icon variants. Related: should
  Overwrite be offered for every kind, including macros and overlay buttons?
- **Renaming an icon variant** (step 22). A variant is named once, when it is
  added. Should a variant also be renamable, like every other kind?
- **Branch.** Stack on `refactor/sqyre-ui`, like the previous refactor, or
  start a new branch from it.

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
    Rename { target, new_name, overwrite: bool },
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
2. Apply them to a clone.
3. Call `follow` on every holder: macros, the catalog, settings, and the
   caller's extra holders (the live hotkey tag filters).
4. Write file-backed storage (variants). A failure stops here.
5. Save. A failure stops here.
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

2. Add `KindSpec` (noun, plural, titles, owner kind, per-resolution,
   coordinate kind, name rule, reserved and fixed names, file layout) and
   `EntityKind::spec`. `noun`, `title`, `title_plural`, `per_resolution` and
   `coord_kind` read from it.
3. Add `EntityKind::Macro` and `EntityKind::Variant`, and
   `EntityTarget::Macro` and `EntityTarget::Variant`, plus `EntityKind::ALL`.
   Add a test in `crates/sqyre-app/tests/` that the Kinds table in
   `entities.md` lists exactly the titles in `EntityKind::ALL`, and that each
   row's owner matches the spec's owner kind.
4. Add `sqyre_validate::validate_name(kind, name)` from the spec's rule and
   reserved names. Persist and the UI both call it, and the UI's own check in
   `apply_update` goes. Behavior: renaming a program to "temporary" is
   refused.
5. Change the persist errors to `EntityNotFound`, `EntityExists`, `Reserved`
   and `Fixed`, each carrying `kind: EntityKind` and the name. Programs and
   macros stop using `Message` and `NotFound(String)` for these.

## Phase 2 — One reference walk

6. Add the `RefHolder` trait. The `apply_entity_change` methods on `Macro`,
   `ProgramCatalog` and `UserSettings` become `follow`.
7. Macro targets. `Macro::follow` renames Run Macro actions, and clears them
   on delete. `ProgramCatalog::follow` renames and deletes the overlay buttons
   named after the macro. `UserSettings::follow` updates the last selected
   macro. Delete `rename_macro_reference`, `rename_macro_buttons` and
   `delete_macro_buttons`. Example: deleting a macro clears the Run Macro
   actions that call it.
8. Variant targets. Image Search targets naming `program~item~variant` follow
   a variant rename and are removed with the variant. Example: deleting a
   variant removes the targets that name it.
9. Move the catalog's own references (atlas members, item masks, now
   `drop_refs_to` inside `delete_entity`) into `ProgramCatalog::follow`, so
   the delete preview needs no special case.
10. Replace `WireFieldKind::CoordRef` with `Ref(EntityKind)`, and add macro
    name and item target forms. The YAML Builder's entity completions read
    the kind from the schema instead of matching key strings. Remove the
    catch-all arm in the macro walk, so every action names its references.
    Add a test that builds a macro from the schema, sets every reference field
    of every action to a target, deletes the target, and checks that each
    field was cleared. A new reference field the walk misses fails the test.

## Phase 3 — The `Library` store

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
    - A rename onto a taken name without overwrite returns `EntityExists`.
    - Reserved and fixed names are refused.
    - `preview` reports exactly the edits `commit` makes.
    - After a delete, no reference names the entity or what belongs to it.
    - After a rename, every reference names the new name.
    - A failed save changes nothing.
    - Files follow a rename.

    The map's Examples cite this test, so a new kind is covered as soon as it
    is added to `ALL`.

## Phase 4 — Every caller through `commit`

17. Macro editor: create, duplicate, AI and YAML import, rename, YAML Apply
    and delete. `save_or_restore` and `rename_in` go. A new macro is "New
    Macro".
18. Macro list: the delete confirm renders the preview, replacing
    `delete_confirm_lines`. Example: deleting a macro that two others run
    lists both Run Macro actions and its overlay buttons.
19. Programs in the Data Editor: New, Update and Delete. The live hotkey tag
    filters are passed as an extra holder; the hand-written tag sync goes.
20. Program entities in the Data Editor: `create_named`, `save_entity` and
    `on_delete`.
21. Overlay buttons: `apply_overlay_update` becomes one Update op, with
    picking another macro as a rename inside it. The enabled toggle and drag
    relocation stop using `overlay_button_mut`.
22. Icon variants: add, overwrite the image, and delete. The file code moves
    from `sqyre-ui` (`icons/variants.rs`, `data_editor/variants.rs`) into
    persist. Creating an item from a screen capture is one commit of two ops
    (item, then its Original variant), replacing the hand-written rollback.
    Variant rename waits on its open question.
23. Other writers: process binding, program tags, clearing the temporary
    program's points, saving a search-area image from Screen Cap, removing a
    mask image, and seeding General all go through ops, or through the same
    internal function inside persist.

## Phase 5 — Generic UI

24. Add an `EntityForm` trait (`load`, `is_dirty`, `is_valid`, `to_value`,
    `reset`, `after_create`) that replaces `FormState`, the five `update_*`
    functions and the per-kind reset arms. `on_new`, `on_update` and
    `on_delete` lose their per-kind matches.
25. Add a `ChangeObserver` trait for the preview cache, icon cache, YAML
    Builder, overlay form and icon picker, Data Editor selection and hotkey
    refresh. The app hands each `ChangeReport` to all of them in one place,
    replacing `after_macro_renamed`, `forget_overlay_macro` and the scattered
    invalidation calls.

## Phase 6 — Overwrite

26. `Rename { overwrite: true }` replaces the entity holding the name and
    points its references at the survivor, in one commit. What happens to the
    replaced entity's own entities follows the answer to the open question.
27. `would_overwrite` becomes a preview, and the Overwrite confirm lists the
    references it changes in the same widget as Delete. Example: overwriting
    a point that a macro uses lists that macro's field.

## Phase 7 — Lock down

28. Make the `ProgramData` and `ProgramCatalog` maps `pub(crate)` with read
    accessors. Remove `programs_mut` and `overlay_button_mut`, and make the
    old per-kind create, rename and delete functions `pub(crate)`. Tests in
    other crates build data through `Library::commit` or YAML fixtures. No
    test-support feature, since features are unified across the workspace.
29. Add the rule to `crates/AGENTS.md`: entity changes go through
    `Library::commit`. Point to it from the `crate-boundaries` skill.

## Risks

- Each commit clones the macros and catalog; the macro editor already does
  this on every save. Measure drag-relocate saves in step 21.
- List caches key off the catalog's `generation`, which must survive the
  swap and the save-and-reload (test in step 15).
- Phases 4 and 5 are large in `sqyre-ui/src/data_editor`, and many tests
  there build catalogs with `programs_mut`. Step 28 rewrites those tests,
  which is why the lock-down comes last.

## Done when

- Every step is committed, and tests and Example Map citations pass at every
  commit.
- Nothing outside `sqyre-persist` can change a catalog map or the macro list
  except through `Library::commit`.
- The tests in steps 3, 10 and 16 cover every kind in `EntityKind::ALL`.
- Each commit has a pass/issues review verdict.
