# Plan: a Name sort on every named list

Status: planned. Scope: `ListView` in `sqyre-ui/src/layout`, the lists that
show named things, and one UI setting in `sqyre-persist`. Behavior: the
general map [`docs/examples/ui/lists.md`](../examples/ui/lists.md).

## Why

- Every named list is fixed to A–Z (`lists.md`, Order). Only the Data
  Editor's Items and Match Check tabs have a sort menu
  (`settings.ui.data_editor_items_sort`, `CatalogItemSort`), so the user can
  reverse one list and not the others.
- Lists sort in two places: `ListView` sorts `ListOrder::ByLabel` lists, and
  callers sort `ListOrder::Given` lists themselves (the Data Editor's
  `compute_entity_names`, the program panel's `editor_program_names`). The
  same rule is written more than once.
- `lists.md` already puts "sort" among the search row's trailing list
  actions, but only the items list has one.

## Decisions

- Start with Name: **A–Z** (the default) and **Z–A**, case-insensitive, with
  ties broken by key so the order is stable. More sort keys (created,
  modified, kind-specific fields) come later and are not in this plan.
- The Data Editor's item sort keeps its extra choices (footprint, tags). Its
  Name A–Z / Z–A become the shared choices, and the footprint and tag choices
  are added to them.
- Lists with their own order keep it and get no sort control: the command
  palette (ranked), action logs (chronological), Add Action (by category),
  Image Search targets (their own sort, including Manual), runtime variables,
  the window picker and the hotkey chooser.
- The choice is saved per list and restored on the next session
  ([settings-preferences.md](../examples/ui/settings-preferences.md), Saved).
- Groups follow the list's direction: tag folders and program headers reverse
  with Z–A. Rows pinned to an end stay there (the macro list's trailing
  "Untagged", and program rows the editor pins).
- Keyboard ↑/↓ follows the painted order, as today, and the selected row stays
  selected and in view when the order changes.

## Open questions

- **Command palette.** "The command palette should be simplified": what
  should go? For example: the score penalty for Create commands and the
  priority by kind, a shorter list of commands, or plain filtering in name
  order instead of ranking. This does not block steps 1–6. The palette keeps
  its ranked order until it is answered, and the answer gets its own plan or
  a step here.

## End state

```rust
// sqyre-domain
pub enum NameSort { #[default] Asc, Desc }

// sqyre-persist, settings.ui
pub list_sorts: BTreeMap<SortedList, NameSort>, // a missing entry means Asc
pub enum SortedList { Macros, Programs, Entity(ProgramEntityKind), Atlases, … }

// sqyre-ui, layout
pub(crate) enum ListOrder { ByName(NameSort), Given }
ListView::sort(list: SortedList, settings: &mut UiLayout) // adds the control and applies it
```

`ListView` does all name sorting. Callers that sort by name today hand over
unsorted rows with `ByName`, and `Given` means "the caller's own order" and
nothing else.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behavior changes.
- Every behavior change follows a rule in `lists.md` and adds the test that the
  map's Example cites, in the same commit.
- No shims: the old setting and the callers' own sorting go in the commit
  that replaces them.
- Each commit gets an explicit pass/issues review verdict.

## Phase 0 — Example Map

1. Change `lists.md`, Order: named lists show a Name sort (A–Z / Z–A) in the
   search row; the choice is saved per list; groups follow it and pinned rows
   stay pinned; lists with their own order list them by name. Add Examples
   for reversing a list, a grouped list, a pinned row, the choice surviving a
   restart, and selection staying in view. Point `app-shell.md`'s Data Editor
   sort menu at it.

## Phase 1 — One sort in `ListView`

2. Rename `ListOrder::ByLabel` to `ByName(NameSort::Asc)`. Moves only.
3. `ByName(Desc)` reverses rows and groups, keeps pinned rows at their end,
   and breaks ties by key. Tests in `list_view.rs`.
4. Lists that sort names themselves move to `ByName`: the Data Editor entity
   lists (`compute_entity_names`) and the program panel. Their own sorting
   goes. No behavior change.

## Phase 2 — The control and the saved choice

5. Add `NameSort`, `SortedList` and `settings.ui.list_sorts`, and
   `ListView::sort`, which draws the sort button in the search row's trailing
   actions (the same button and accent as the item sort today: accented when
   not A–Z) and applies the saved choice. Saving follows the Saved rule,
   including the error on the status line.
6. Roll it out, one commit per list, each with its Example:
   - macro list (tag groups; "Untagged" stays last),
   - Data Editor programs,
   - Data Editor entity tabs other than Items (points, search areas, masks,
     atlases, overlay buttons),
   - Data Editor Items and Match Check: `CatalogItemSort`'s `NameAsc` /
     `NameDesc` become `NameSort`, the extra choices stay in the same menu,
     and `data_editor_items_sort` moves into `list_sorts`,
   - the point and search-area picker (`pickers/coord_list.rs`),
   - the Run prompt's atlas list (`run/prompt.rs`).

## Relation to other plans

- [`entity-crud.md`](entity-crud.md): `Library` keys macros by name and the
  selection becomes a name, since order is now only a view setting. This plan
  does not depend on that change. The macro list sorts its rows whether they
  come from a `Vec` or a map.
- Sorting by created or modified time needs timestamps on entities. If it
  comes, they belong in `entity-crud.md`'s `Entity` record, stamped by
  `Library::commit`.

## Risks

- The macro list keys rows by `usize` index. Reversing the order must not
  change which macro is selected (a test in step 6).
- `ListView` is used for grouped and flat lists. Step 3 covers both, and the
  existing `visible_order` / keyboard tests must keep passing unchanged.

## Done when

- Every named list in the Decisions has the Name sort, saved per list.
- No caller sorts names itself; `ListOrder::Given` is used only by lists with
  their own order.
- `lists.md` Examples cite tests for reversing a list, groups, pinned rows,
  persistence and selection.
- Each commit has a pass/issues review verdict.
