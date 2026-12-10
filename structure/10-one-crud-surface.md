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

Depends on plan 01 (one library door, `LibraryHandle`) and plan 03 (macro
keys). Supersedes plan 01 Phase D (a stopgap for undo), and changes the `crates/AGENTS.md`
rule "Only a macro's body edits in place (`Library::macros_mut`)".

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
3. **All CRUD buttons live in the right panel's bottom toolbar** on the
   Macro and Data Editor pages, and act on the **current selection**: whatever the user selected
   last (an action in the tree, a macro in the list, a Data Editor entity, a
   declared variable, an icon variant). The buttons say which kind they act
   on.
4. **Shortcuts, the palette and row menus stay as aliases.** Each runs the
   same command as the toolbar button: same enablement, checks, confirms and
   undo step. No other surface shows its own CRUD button.
5. **Edits are drafts until Save.** Forms (Data Editor entity forms, the
   action edit tip, the variable editor, macro meta, the YAML Builder) hold a
   draft; **Save** and **Revert** in the toolbar commit or drop it. One Save
   is one commit and one undo step. Structural operations (New, Duplicate,
   Delete, Move, Paste) commit at once.
6. **Screen caps are plain files**, written through a persist function
   (plan 01 step 12), not entities, so they are not toolbar CRUD.
7. **Pickers keep the toolbar.** When a picker takes over the right panel,
   the bottom toolbar stays and keeps acting on the selection behind the
   picker, so the draft that opened it can still be saved or reverted.
8. **Settings has no toolbar.** The Settings page has no entities, so its
   right panel has no CRUD toolbar.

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
  targets. `Update` of a macro carries meta only; its body changes by action
  ops.
- `Library::commit` returns the inverse ops with the report.
  `Library` keeps `History { undo: Vec<Step>, redo: Vec<Step> }` with a cap;
  a `Step` is the ops and their inverse. `undo()`/`redo()` commit the stored
  ops through the same path (so saves, references, files and observers all
  run).
- `Library::macros_mut` and `macros_mut_and_catalog` are removed. Run-time
  copies (`init_runtime_variables`, monitor sizes) happen on the run's own
  clone, never on the library.

### Commands and selection (UI)

- `ui::crud::Selection`: the one current CRUD target, set by every list, tree
  and form when the user selects something; cleared when its target is
  deleted (a `ChangeObserver`).
- `ui::crud::Command`: `New(kind)`, `Duplicate`, `Rename`, `Delete`, `Save`,
  `Revert`, `Undo`, `Redo` (plus `Move` for drag and keyboard reorder, which
  has no button). Each command has `enabled(&Selection, &Library, &Drafts)`,
  `label`, `icon`, and `run(...) -> Vec<EntityOp>` (or a confirm first,
  using `Library::preview`).
- `ui::crud::Drafts`: the open draft per target (`model::Draft<T>`, which
  already exists); forms read and write it; Save turns it into an `Update`,
  Revert drops it. A draft on a target that a commit changed underneath is
  rebased or, if it conflicts, shown as stale with Revert.
- `ui::crud::Toolbar`: paints the commands for the current selection in the
  right panel's bottom slot on the Macro and Data Editor pages (also while a
  picker has taken over the panel). Shortcuts, the palette and row
  menus call `Command::run` through the same dispatcher.

### Shell

- The shell owns the right panel's bottom slot and paints the CRUD toolbar
  there on the Macro and Data Editor pages, including under a picker; pages
  no longer put other content in it. Settings has no toolbar. What the macro
  list's hotkey-tag footer shows today moves to the panel's top bar or the
  status line (decided in the app-shell map change, step 1).

## Steps

### Phase 0 — Behavior first

1. **Example Maps.** Write the rules above into `entities.md` (every kind,
   including actions and variables; one undo), `app-shell.md` (bottom
   toolbar on the Macro and Data Editor pages, kept under pickers, none on
   Settings; remove "New / delete program live in the left
   panel"; macro list `+`), `action-tree.md` (tree edits through commit;
   drafts), `data-editor-forms.md` (Save/Revert in the toolbar),
   `commands.md` (aliases). Each rule cites a test added in the step that
   makes it true; until then it sits under **Rules** without an example.

### Phase 1 — Model

2. **Macro-scoped targets** in domain with their facts and reference rules;
   table tests over `EntityKind::ALL` extend to them.
3. **Action and variable ops** in persist (`Create`, `Update`, `Delete`,
   `Rename` for variables, `Move` for actions), each validated with
   `validate_action_tree_persist` before save.
4. **Inverse ops** from `commit`; property test: for random op sequences,
   commit then commit(inverse) restores the library and the files.
5. **`History`** in `Library` with `undo`/`redo`; `LibraryHandle` exposes
   them.

### Phase 2 — Commands

6. **`Selection`, `Command`, `Drafts`, dispatcher**, headless-tested per
   kind (enablement table: kind × command).
7. **`Toolbar` widget** in the right panel's bottom slot, shell-owned, on the
   Macro and Data Editor pages and under pickers, absent on Settings;
   kittest tests for each selection kind, a picker takeover, and Settings.

### Phase 3 — Move every surface (one commit each, buttons removed in the same commit)

8. Macro list: New, Duplicate, Delete (row menu becomes an alias).
9. Macro meta: name, hotkey, trigger, tags, delays as a draft → Save.
10. Macro tree: Add Action (picker result → `Create`), Add else, paste,
    duplicate, delete, drag/keyboard move (`Move`).
11. Action edit tip: fields as a draft; its header Save removed.
12. Variables: add, edit, rename (references follow), remove.
13. YAML Builder Apply and AI Builder import: produce ops (`Create` for a new
    macro; `Update` + action ops + `Rename` for Apply) and commit once.
14. Macro recorder: recorded actions inserted with one `Create` batch.
15. Data Editor programs: New, Add running, Delete move to the toolbar.
16. Data Editor entities: New, form Save/Revert, list and atlas Delete,
    collection members.
17. Icon variants: Add, Rename, Delete dialogs driven by commands.
18. Tags: add/remove on a macro or program are `Update` drafts.

### Phase 4 — Remove the old paths

19. **Delete `TreeHistory`** and the per-macro histories in `TreeState`.
20. **Remove `macros_mut`** and `macros_mut_and_catalog`; the 16 call sites
    are gone by now (compile error if any remain).
21. **Rules.** Update `crates/AGENTS.md` ("Entities … change only through
    `Library::commit`"; drop "Only a macro's body edits in place") and the
    `crate-boundaries` skill.
22. **Fitness test** (plan 09): no call to `Library::commit` outside
    `LibraryHandle`; no CRUD-labelled button (`New`, `Duplicate`, `Rename`,
    `Delete`, `Save`, `Revert`, `Apply`) outside the toolbar, checked by a
    kittest walk of each page's accessible names.

## Tests

- Property test of inverse ops (step 4).
- Enablement table per kind × command (step 6).
- Per-surface tests that the alias (shortcut, palette, row menu) produces
  the same ops as the toolbar button.
- Undo/redo across kinds: rename a macro, edit an action, delete an item,
  undo three times, library and files equal the start.
- `sqyre-persist` coverage floor rises; add floors for `ui::crud`.

## Risks

- **Commit cost.** `commit` clones the library and writes all of `db.yaml`
  (`library/ops.rs:202`). Tree edits now commit too (a drag drop, a paste,
  a Save). Measure with a large library before Phase 3; if needed, make the
  working copy copy-on-write per macro and keep the atomic whole-file save.
- **Draft conflicts.** An overlay relocate or a recorder commit can change a
  target that has an open draft. Step 6 defines rebase-or-stale; test it.
- **Scope.** Phase 3 touches most of `sqyre-ui`. One surface per commit,
  each with its buttons removed and its map rule cited, keeps it reviewable.
- **Running macros.** A run uses a snapshot (plan 02); edits during a run do
  not affect it, and the toolbar does not block them.

## Done when

- Every CRUD change goes through `commit` (I1) and can be undone in one
  library-wide history.
- Every CRUD button is in the right panel's bottom toolbar; every other entry
  point is an alias that runs the same command (I14).
- `TreeHistory`, `macros_mut` and per-surface Save buttons are gone.

