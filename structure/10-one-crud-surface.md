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

Shares its form surfaces with [plan 11](11-generated-editors.md): after
Phase 2 here, each form surface moves once, to a generated form over its
draft with Save / Revert in its panel's CRUD area (Phase 3 below names the
plan 11 steps each one carries).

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
3. **CRUD buttons live with what they affect** (revised 2026-12-10; this
   replaced "all CRUD in the right panel's bottom toolbar"). Each place acts
   on its own selection and its buttons say which kind they act on:
   - **Middle panel** (macro tree, action edit tip, Variables view, YAML
     and AI Builders, Data Editor forms): the middle panel's bottom-right
     floating area.
   - **Right panel** (macro list, Data Editor entity lists): the right
     panel's bottom toolbar.
   - **Left panel** (Data Editor programs): the left panel's bottom bar.
   - **Inside a widget**: rows of a `Rows` field (condition clauses,
     assignments, prompt questions, list columns, atlas members) and an
     item's icon variants are added and removed in that widget.
4. **Per-panel selection.** The middle CRUD area acts on the middle
   panel's selection (an action, a declared variable, the open form), the
   right toolbar on the right panel's, the left bar on the left panel's. A
   widget's row buttons act on its rows.
5. **Shortcuts, the palette and row menus stay as aliases.** Each runs the
   same command as its CRUD area's button, on the **focused panel's**
   selection: same enablement, checks, confirms and undo step. No other
   surface shows its own CRUD button.
6. **Edits are drafts until Save.** Forms (Data Editor entity forms, the
   action edit tip, the variable editor, macro meta, the YAML Builder) hold a
   draft; **Save** and **Revert** sit in the CRUD area of the panel that shows
   the form (the action edit tip and Data Editor forms: the middle float).
   One Save is one commit and one undo step. Structural operations (New,
   Duplicate, Delete, Move, Paste) commit at once. Adding or removing a row
   inside a draft is an edit of that draft, saved with Save.
7. **Undo and Redo** are buttons in the app's top toolbar, with Ctrl+Z and
   Ctrl+Shift+Z as aliases: the history is library-wide, so they belong to
   no panel.
8. **Screen caps are plain files**, written through a persist function
   (plan 01 step 12), not entities, so they are not CRUD.
9. **Pickers keep the right toolbar.** When a picker takes over the right
   panel, its bottom toolbar stays and keeps acting on the right panel's
   selection behind the picker. The draft that opened the picker keeps its
   Save / Revert in its own (middle) CRUD area.
10. **Settings has no CRUD area.** The Settings page has no entities.

Macro meta (name, hotkey, trigger, tags, delays) is edited in the app's top
toolbar (`shell/toolbar.rs::show_meta_and_hotkey`), so by decision 3 its
Save / Revert sit beside those fields there.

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
- `Library::commit` returns the inverse ops with the report.
  `Library` keeps `History { undo: Vec<Step>, redo: Vec<Step> }` with a cap;
  a `Step` is the ops and their inverse. `undo()`/`redo()` commit the stored
  ops through the same path (so saves, references, files and observers all
  run).
- `Library::macros_mut` and `macros_mut_and_catalog` are removed. Run-time
  copies (`init_runtime_variables`, monitor sizes) happen on the run's own
  clone, never on the library.

### Commands and selection (UI)

- `ui::crud::Panel`: `Left`, `Middle`, `Right` (plus `Toolbar` for macro
  meta). `ui::crud::Selections`: one current CRUD target per panel, set
  when the user selects something in that panel; cleared when its target is
  deleted (a `ChangeObserver`). Focus says which panel's selection the
  shortcuts and palette act on.
- `ui::crud::Command`: `New(kind)`, `Duplicate`, `Rename`, `Delete`, `Save`,
  `Revert`, `Undo`, `Redo` (plus `Move` for drag and keyboard reorder, which
  has no button). Each command has `enabled(&Selection, &Library, &Drafts)`,
  `label`, `icon`, and `run(...) -> Vec<EntityOp>` (or a confirm first,
  using `Library::preview`).
- `ui::crud::Drafts`: the open draft per target (`model::Draft<T>`, which
  already exists); forms read and write it; Save turns it into an `Update`,
  Revert drops it. A draft on a target that a commit changed underneath is
  rebased or, if it conflicts, shown as stale with Revert.
- `ui::crud::CrudArea`: paints the commands for one panel's selection.
  The shell places one per panel (decision 3); a `Rows` widget and the icon
  variant list paint their own row commands through the same `Command`
  type. Shortcuts, the palette and row menus call `Command::run` through the
  same dispatcher.

### Shell

- The shell owns each panel's CRUD slot: the middle panel's bottom-right
  float, the right panel's bottom bar, the left panel's bottom bar (beside
  the Data Editor's editor tabs), and the top toolbar's Undo / Redo and macro
  meta Save / Revert. Pages put no other CRUD in them. Settings has none.
  What the macro list's hotkey-tag footer shows today moves to the panel's
  top bar or the status line (decided in the app-shell map change, step 1).

## Steps

### Phase 0 — Behavior first

1. **Example Maps.** Write the rules above into `entities.md` (every kind,
   including actions and variables; one undo), `app-shell.md` (the CRUD
   areas per panel; the right toolbar kept under pickers; none on Settings;
   New / delete program move to the left panel's bottom bar; Undo / Redo in
   the top toolbar), `action-tree.md` (tree edits through commit; drafts;
   the middle float), `data-editor-forms.md` (Save / Revert in the middle
   float), `commands.md` (aliases act on the focused panel). Each rule cites
   a test added in the step that makes it true; until then it sits under
   **Rules** without an example.

### Phase 1 — Model

2. **Macro-scoped targets** in domain with their facts and reference rules;
   table tests over `EntityKind::ALL` extend to them.
3. **Action and variable ops** in persist (`Create`, `Update`, `Delete`,
   `Rename` for variables, `Move` for actions), each validated with
   `validate_action_tree_persist` before save. `MacroMeta` with
   `#[derive(Fields)]` (plan 11 steps 3a–3b).
4. **Inverse ops** from `commit`; property test: for random op sequences,
   commit then commit(inverse) restores the library and the files.
5. **`History`** in `Library` with `undo`/`redo`; `LibraryHandle` exposes
   them.

### Phase 2 — Commands

6. **`Selections`, `Command`, `Drafts`, dispatcher**, headless-tested per
   kind (enablement table: kind × command; focus picks the panel).
   `Drafts` is typed per kind (`Draft<T>`), which plan 11's walk edits.
7. **`CrudArea`** in each panel's slot, shell-owned (decision 3), the right
   one kept under pickers, none on Settings; Undo / Redo in the top
   toolbar; kittest tests for each panel's selection kinds, a picker
   takeover, and Settings.

### Phase 3 — Move every surface (one commit each, buttons removed in the same commit)

Surfaces with a form move to plan 11's generated form over their draft in
the same commit (the plan 11 steps are named; they do not land separately).

8. Macro list: New, Duplicate, Delete in the right toolbar (row menu becomes
   an alias).
9. Macro meta: name, hotkey, trigger, tags, delays as a `MacroMeta` draft,
   generated (plan 11 step 18), Save / Revert beside the fields in the top
   toolbar.
10. Macro tree: Add Action (picker result → `Create`), Add else, paste,
    duplicate, delete, drag/keyboard move (`Move`), in the middle float.
11. Action edit tip: fields as a draft, generated (plan 11 steps 6–13, one
    action family per commit); its header Save removed; Save / Revert in the
    middle float.
12. Variables: add, rename (references follow), remove in the middle float;
    the variable editor generated (plan 11 step 18).
13. YAML Builder Apply and AI Builder import: produce ops (`Create` for a new
    macro; `Update` + action ops + `Rename` for Apply) and commit once;
    Apply is the middle float's Save while a builder is shown.
14. Macro recorder: recorded actions inserted with one `Create` batch.
15. Data Editor programs: New, Add running, Delete in the left panel's
    bottom bar.
16. Data Editor entities: New and Delete in the right toolbar (list and
    atlas Delete included); forms generated over their drafts (plan 11
    steps 16–17) with Save / Revert in the middle float; collection members
    are `Rows` of the atlas draft.
17. Icon variants: Add, Rename, Delete in the item's variant list, driven
    by commands.
18. Tags: add/remove on a macro or program are edits of its draft.

### Phase 4 — Remove the old paths

19. **Delete `TreeHistory`** and the per-macro histories in `TreeState`.
20. **Remove `macros_mut`** and `macros_mut_and_catalog`; the 16 call sites
    are gone by now (compile error if any remain).
21. **Rules.** Update `crates/AGENTS.md` ("Entities … change only through
    `Library::commit`"; drop "Only a macro's body edits in place") and the
    `crate-boundaries` skill.
22. **Fitness test** (plan 09): no call to `Library::commit` outside
    `LibraryHandle`. CRUD-labelled buttons (`New`, `Duplicate`, `Rename`,
    `Delete`, `Save`, `Revert`, `Apply`, `Undo`, `Redo`) appear only in a
    CRUD area, a `Rows` widget's row controls or the variant list, checked by
    the same kittest accessible-name walk as plan 11 step 21 (one walk, both
    checks).

## Tests

- Property test of inverse ops (step 4).
- Enablement table per kind × command, and focus → panel (step 6).
- Per-surface tests that the alias (shortcut, palette, row menu) produces
  the same ops as the CRUD area's button.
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
- **Scope.** Phase 3 touches most of `sqyre-ui`, and with plan 11 replaces
  each form. One surface (one action family for the tip) per commit, each
  with its buttons removed and its map rule cited, keeps it reviewable.
- **Running macros.** A run uses a snapshot (plan 02); edits during a run do
  not affect it, and no CRUD area blocks them.

## Done when

- Every CRUD change goes through `commit` (I1) and can be undone in one
  library-wide history.
- Every CRUD button is in the CRUD area of the panel it affects (or inside
  the widget whose rows it edits); every other entry point is an alias that
  runs the same command on the focused panel's selection (I14).
- `TreeHistory`, `macros_mut` and per-surface Save buttons are gone.
