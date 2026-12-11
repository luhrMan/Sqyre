# Plan 10: one CRUD surface

Status: planned. Findings: S2, S30. Invariants: I1, I14. Scope:
`sqyre-domain` (`entity_refs.rs`, `program_entity.rs`, `action/tree.rs`),
`sqyre-persist` (`library/`), `sqyre-ui` (`tree/`, `action_tooltip/`,
`variables_panel.rs`, `macro_page/`, `data_editor/`, `record/macro_record/`,
`toolbar.rs`, `layout/shell.rs`, `widgets/context_menu.rs`,
`command_palette.rs`), `sqyre-app` (`app/edit/`, `shell/`). Behavior maps:
[`entities.md`](../docs/examples/ui/entities.md),
[`app-shell.md`](../docs/examples/ui/app-shell.md),
[`action-tree.md`](../docs/examples/ui/action-tree.md),
[`data-editor-forms.md`](../docs/examples/ui/data-editor-forms.md),
[`commands.md`](../docs/examples/ui/commands.md).

Depends on plan 01 (one library door, `LibraryHandle`) and plan 03 (name
keys). Supersedes plan 01 Phase D (a stopgap for undo), and changes the `crates/AGENTS.md`
rule "Only a macro's body edits in place (`Library::macros_mut`)".

[Plan 11](11-ui-from-types.md) renders it: the whole UI is one recursion
over the app's tree, so this plan owns the model (commit, history), the
commands and their rules, and plan 11 owns how they are shown. After Phase
2 here, each surface moves once, as a node of plan 11's tree, with its
commands in their homes (Phase 3 below names the plan 11 steps each one
carries).

## Decisions (owner, 2026-12-10)

1. **Every CRUD change goes through `Library::commit`, with no exceptions.**
   That includes actions in the macro tree (add, edit, move, duplicate,
   delete, paste, record), declared variables, macro meta (name, hotkey,
   trigger, tags, delays), YAML Builder Apply and AI Builder import, as well
   as macros, programs, items, points, search areas, masks, atlases, overlay
   buttons and icon variants.
2. **One library-wide undo/redo.** Each commit is one undo step. Undo commits
   the inverse ops through the same path, so a rename is undone by a rename
   (same checks, references follow). Per-macro `TreeHistory` goes away.
   **A delete that removes files cannot be undone** (owner, 2026-12-10): a
   commit whose `Library::preview` deletes any file (an item, mask, atlas
   or icon variant, or a program that owns one) says so in its confirm,
   and committing it clears undo and redo, so no later undo reaches past
   it. Reload, import and move (Settings → Data) replace the library and
   clear the history too.
3. **Each operation has one home** (revised twice on 2026-12-10; this
   replaced "all CRUD in the right panel's bottom toolbar" and then "one CRUD
   area per panel"):
   - **Create / Add** sits in the search row of the list it adds to: the
     macro list, the Data Editor program list (New program, Add running),
     the entity lists, the Variables lists, and the macro tree, which gains
     a search row (Add Action, Add else). Every growable list has a search
     row, including lists inside a form (a `Rows` field, an item's icon
     variants, tags, string lists): its Add sits there too (plan 11
     decision 12).
   - **Update** (Save and Revert, side by side) sits in a floating panel of
     each of the left, middle and right panels, for that panel's open
     draft. Macro meta, the Variables editor, the YAML and AI Builders
     (Apply) and the Data Editor forms save from the middle floating panel.
   - **The action edit tip keeps its own Save** (with Cancel) in its
     header: it floats over the tree, so its draft saves where it is
     edited, not in the middle floating panel.
   - **Delete, Duplicate, Rename** have no buttons: they are in the row's
     context menu (and shortcuts and the palette). A row inside a form is
     removed from its row menu too.
   - **Undo and Redo** sit in the top toolbar row, immediately left of the
     right panel toggle.
4. **Per-panel selection.** Each panel's floating panel and row menus act
   on that panel's selection (the middle: an action, a declared variable,
   the open form); a widget's rows act on themselves.
5. **Shortcuts and the palette are aliases.** Each runs the same command as
   its button or menu item, on the **focused panel's** selection: same
   enablement, checks, confirms and undo step. No other surface shows its
   own CRUD control.
6. **Edits are drafts until Save.** Forms (Data Editor entity forms, the
   action edit tip, the variable editor, macro meta, the YAML Builder) hold a
   draft; **Save** and **Revert** in the floating panel commit or drop it,
   enabled only while the draft differs from what is saved. One Save is one
   commit and one undo step. Structural operations (Create, Duplicate,
   Delete, Rename, Move, Paste) commit at once. Adding or removing a row
   inside a draft is an edit of that draft, saved with Save.
7. **Screen caps are plain files**, written through a persist function
   (plan 01 step 12), not entities, so they are not CRUD.
8. **Pickers keep the floating panels.** When a picker takes over the
   right panel, the draft that opened it keeps its Save / Revert where it
   was: the middle floating panel, or the action edit tip's header.
9. **Settings has no CRUD.** The Settings page has no entities, so it has no
   floating Update panel.

## Why

### S30 — CRUD is spread over about a dozen surfaces, each with its own rules

| Surface | Create | Update | Delete | Undo |
|---------|--------|--------|--------|------|
| Macro list (right panel, Macro page) | top-bar `+` "New macro", row menu Duplicate | name field in macro meta | row menu Delete / Remove | none (commit) |
| Macro tree (middle) | Add Action picker (toolbar `+`, Ctrl+A, palette), tree chrome "Add else", paste | action edit tip header **Save**; drag-move in place | tree chrome Delete, Delete key | per-macro `TreeHistory` |
| Variables view | "Add variable" / "New variable" | its own **Save** | row menu Remove | per-macro `TreeHistory` (meta snapshot) |
| Macro meta | — | fields edit `macros_mut` in place | — | `TreeHistory` meta snapshot (S2) |
| YAML / AI Builders | Apply / import as new macro | Apply (update + rename) | — | one `TreeHistory` step |
| Data Editor programs (left panel) | program bar `+` "New program", "Add running" | Programs-tab form | row menu Delete, Delete key | none |
| Data Editor entities (right panel) | "New item" in coords form, collection "Add member" | form **Save** (`data_editor/mod.rs`) | list Delete, atlas Delete, collection Delete | none |
| Icon variants | "Add Icon Variant" dialog | Rename dialog | Delete | none |
| Tags | "Add tag" chip | — | chip Remove | none |
| Macro recorder | records into the temporary program, then inserts actions | — | — | `TreeHistory` |

The same verbs have different buttons, places, confirms and undo. Entity
commits cannot be undone at all; tree edits can, but bypass `commit` (S2).
In-place edits through `macros_mut` happen in 16 call sites across
`app/edit/editor.rs`, `app/edit/mod.rs`, `shell/macro_page.rs`,
`shell/macro_tree.rs`, `shell/toolbar.rs`, and the UI modules
`tree/view*`, `action_tooltip/`, `variables_panel.rs`, `macro_page/meta.rs`,
`record/macro_record/`, `toolbar.rs`.

## Design

### Model (domain, persist)

- `EntityTarget` gains macro-scoped targets:
  `Action { macro_key, id: ActionId }` and
  `Variable { macro_key, name }`. `EntityKind::ALL` gains `Action` and
  `Variable`, with their facts in `program_entity.rs` (no files, not
  renamable for actions, renamable for variables with reference follow
  through `varref`).
- `EntityOp` gains `Move { target, parent: ActionId, index }` for tree
  reorder and reparent, and `Create`/`Update`/`Delete` accept the new
  targets. `Update` of a macro carries a `MacroMeta` value (name, hotkey,
  trigger, tags, delays) that `#[derive(Fields)]`, so plan 11's walk edits
  it; its body changes by action ops.
- `Library::commit` returns the inverse ops with the report, or
  `Irreversible` when it deleted a file (decision 2), which clears the
  history.
  `Library` keeps `History { undo: Vec<Step>, redo: Vec<Step> }` with a cap;
  a `Step` is the ops and their inverse. `undo()`/`redo()` commit the stored
  ops through the same path (so saves, references, files and observers all
  run).
- `Library::macros_mut` and `macros_mut_and_catalog` are removed. Run-time
  copies (`init_runtime_variables`, monitor sizes) happen on the run's own
  clone, never on the library.

### Commands and selection (app; shown by plan 11)

- **Selection is view state** (plan 11 decision 19): one selected path per
  collection, set by a `Select` intent and cleared when its target is
  deleted (a `ChangeObserver`). The panel a selection is in follows from
  its depth (plan 11 decision 22); focus says which panel's selection the
  shortcuts and palette act on.
- `app::crud::Command`: `New(kind)`, `Duplicate`, `Rename`, `Delete`, `Save`,
  `Revert`, `Undo`, `Redo` (plus `Move` for drag and keyboard reorder, which
  has no button). Each command has `enabled(&Selection, &Library, &Drafts)` (false for
  every change while the library is read-only, plan 01 step 3),
  `label`, `icon`, and `run(...) -> Vec<EntityOp>` (or a confirm first,
  using `Library::preview`).
- **Drafts are view state** by path (`model::Draft<T>`, which already
  exists); plan 11's walk edits a form's draft in place; Save turns it into an `Update`,
  Revert drops it. A draft on a target that a commit changed underneath is
  rebased or, if it conflicts, shown as stale with Revert.
- **Each node lists its commands** (label, icon, enabled, confirm), and
  plan 11's renderer places each in its home (decision 3): Add in a list's
  search row, Save / Revert in each panel's floating Update panel,
  Delete / Duplicate / Rename in the row menu, Undo / Redo in the top
  toolbar. A `Rows` widget and the icon variant list get theirs the same
  way. A button, a menu item, a shortcut and the palette all emit plan 11's
  `Run` intent, which the app's dispatcher turns into `Command::run`.

### Shell

- The shell owns the floating Update panel of each of the left, middle and
  right panels (Macro and Data Editor pages; none on Settings) and the top
  toolbar's Undo / Redo, placed immediately left of the right panel toggle.
  Lists own their search rows, and with them their Create button. Bottom
  bars carry no CRUD; the right panel's bottom toolbar holds the app-wide
  status icon (plan 05). A refused or failed command reports as a
  `Problem` on the control that ran it (plan 05).

## Steps

### Phase 0 — Behavior first

1. **Example Maps.** Write the rules above into `entities.md` (every kind,
   including actions and variables; one undo), `app-shell.md` (Create in
   list search rows; a floating Update panel per side and middle, none on
   Settings; Delete / Duplicate / Rename in row menus only; Undo / Redo left
   of the right panel toggle), `action-tree.md` (tree edits through commit;
   drafts; the tree's search row with Add Action), `data-editor-forms.md`
   (Save / Revert in the middle floating panel), `commands.md` (aliases act
   on the focused panel). Each rule cites
   a test added in the step that makes it true; until then it sits under
   **Rules** without an example.

### Phase 1 — Model

2. **Macro-scoped targets** in domain with their facts and reference rules;
   table tests over `EntityKind::ALL` extend to them.
3. **Action and variable ops** in persist (`Create`, `Update`, `Delete`,
   `Rename` for variables, `Move` for actions), each validated with
   `validate_action_tree_persist` before save. `MacroMeta` with
   `#[derive(Fields)]` (plan 11 steps 3a–3b).
4. **Inverse ops** from `commit`; property test: for random op sequences
   without file deletes, commit then commit(inverse) restores the library
   and the files; a file delete returns `Irreversible`.
5. **`History`** in `Library` with `undo`/`redo`; `LibraryHandle` exposes
   them. An `Irreversible` commit, a reload, an import and a move clear it
   (a test for each).

### Phase 2 — Commands

6. **`Command` and its dispatch**, on plan 11's intents and view state
   (plan 11 steps 3h–3j): headless-tested per kind (enablement table:
   kind × command; focus picks the panel). Drafts are typed per kind
   (`Draft<T>`), which plan 11's walk edits.
7. **Homes in the renderer** (decision 3): Add in search rows, the
   floating Update panel in each panel (shell-owned, none on Settings),
   row-menu items, Undo / Redo left of the right panel toggle; kittest
   tests for each panel's selection kinds, a picker takeover, and
   Settings. **Homes are enforced by visibility (I14):** a search row's Add
   takes a `&mut SearchRow`, which only `layout::List` constructs;
   row-menu items take a `&mut RowMenu`, which only `ListView` rows and the
   tree construct; `UpdatePanel` and `history_buttons` are
   `pub(in crate::layout::shell)`; the action edit tip's header gets its
   Save / Cancel from a `TipHeader` that only the tip builds. A CRUD
   control painted anywhere else does not compile. Command labels come
   only from `Command::label()`.

### Phase 3 — Move every surface (one commit each, buttons removed in the same commit)

Each surface becomes a node of plan 11's tree in the same commit (plan 11
steps 39–43), and a form is the walk over its draft (the plan 11 steps are
named; they do not land separately).

8. Macro list: New in its search row; Duplicate, Rename, Delete in the row
   menu.
9. Macro meta: name, hotkey, trigger, tags, delays as a `MacroMeta` draft,
   generated (plan 11 step 18), Save / Revert in the middle floating panel.
10. Macro tree: a search row (filter, with Add Action and Add else in it);
    paste, duplicate, delete in the row menu; drag/keyboard move (`Move`).
    The search row is new behavior: its rule and test go in
    `action-tree.md` in this commit.
11. Action edit tip: fields as a draft, generated (plan 11 steps 6–13, one
    action family per commit); its header Save and Cancel stay and run the
    `Save` / `Revert` commands (one commit, one undo step).
12. Variables: add in each Variables list's search row; rename and remove
    in the row menu; the variable editor generated (plan 11 step 18), saved
    from the middle floating panel.
13. YAML Builder Apply: produce ops (`Create` for a new macro; `Update` +
    action ops + `Rename` for Apply) and commit once; Apply is the middle
    floating panel's Save while a builder is shown. The AI builder has no
    import of its own: its reply opens in the YAML builder (plan 11 step
    18c), and this step carries plan 11 step 18d.
14. Macro recorder: recorded actions inserted with one `Create` batch.
15. Data Editor programs: New program and Add running in the program
    search row; Delete in the row menu.
16. Data Editor entities: New in each entity list's search row; Delete
    (list and atlas) in the row menu; forms generated over their drafts
    (plan 11 steps 16–17) with Save / Revert in the middle floating panel;
    collection members are `Rows` of the atlas draft.
17. Icon variants: Add in the variant list's search row; Rename and Delete
    in each variant's row menu; driven by commands.
18. Tags: add/remove on a macro or program are edits of its draft.

### Phase 4 — Remove the old paths

19. **Delete `TreeHistory`** and the per-macro histories in `TreeState`.
20. **Remove `macros_mut`** and `macros_mut_and_catalog`; the 16 call sites
    are gone by now (compile error if any remain).
21. **Rules.** Update `crates/AGENTS.md` ("Entities … change only through
    `Library::commit`"; drop "Only a macro's body edits in place") and the
    `crate-boundaries` skill.
22. **Backstop test.** `Library::commit` outside `LibraryHandle` is
    already a compile error (plan 01 step 7), and the homes are enforced by
    visibility (step 7). The remaining check is behavioral: each CRUD label
    appears only in its home: `New` /
    `Add` in a search row, `Save` / `Revert` / `Apply` in a floating Update
    panel (and `Save` / `Cancel` in the action edit tip's header), `Duplicate` / `Rename` / `Delete` /
    `Remove` as menu items, `Undo` / `Redo` beside the right panel toggle;
    checked by the same kittest accessible-name walk as plan 11 step 21 (one
    walk, both checks).

## Tests

- Property test of inverse ops (step 4).
- Enablement table per kind × command, and focus → panel (step 6).
- Per-surface tests that the alias (shortcut, palette) produces the same
  ops as the button or menu item.
- Undo/redo across kinds: rename a macro, edit an action, delete a macro,
  undo three times, library and files equal the start.
- Deleting an item with icon files: the confirm says it cannot be undone;
  after it, Undo and Redo are disabled.
- `sqyre-persist` coverage floor rises; add floors for `app::crud`.

## Risks

- **Commit cost.** `commit` clones the library and writes all of `db.yaml`
  (`library/ops.rs:202`). Tree edits now commit too (a drag drop, a paste,
  a Save). Measure with a large library before Phase 3; if needed, make the
  working copy copy-on-write per macro and keep the atomic whole-file save.
- **Draft conflicts.** An overlay relocate or a recorder commit can change a
  target that has an open draft. Step 6 defines rebase-or-stale; test it.
- **Scope.** Phase 3 touches most of `sqyre-ui`, and with plan 11 replaces
  each form. One surface (one action family for the tip) per commit, each
  with its buttons removed and its map rule cited, keeps it reviewable.
- **Running macros.** A run uses a snapshot (plan 02); edits during a run do
  not affect it, and no CRUD control blocks them.

## Done when

- Every CRUD change goes through `commit` (I1) and can be undone in one
  library-wide history, except a delete that removes files, which clears
  it.
- Every CRUD operation has one home: Create in the list's search row,
  Update in the panel's floating panel (the action edit tip: its header), Delete / Duplicate / Rename in row
  menus, Undo / Redo beside the right panel toggle; shortcuts and the
  palette are aliases on the focused panel's selection (I14).
- `TreeHistory`, `macros_mut` and per-surface Save buttons are gone.
