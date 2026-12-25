# Plan: split `SqyreApp` into areas

Status: approved by the owner 2026-12-23; Phases 0 to 7
are done, and Phase 8 is next. Scope: `crates/sqyre-app` only. No new crate, no
change to `sqyre-ui`'s `App` trait, and no user-visible change except the fixes
in Phase 2.

## Why

`SqyreApp` holds every piece of state in the app, and `lib.rs` holds nearly
every method on it (measured 2026-12-23, uncommitted work included):

- 158 fields. `lib.rs` is about 18,000 lines: about 9,270 of code and 8,680 of
  tests (174 tests).
- `frame` is 595 lines, `edited` 423, `refresh_derived` 330, `build` 309.
- `frame`, `edited`, `refresh_derived`, `select`, `open_path`,
  `command_enabled` and `run_command` each read or write most areas.
- The draft/base/dirty logic exists four times: action, macro settings,
  variable, Data Editor. Each has its own open, dirty-check, rebase, clear and
  restore code.
- 24 places call `commit_ops` (22 in `lib.rs`, 2 in `overlay.rs`), and each must
  remember to call `refresh_derived`.
- `reload_library` resets more than 30 fields by hand. A new field that should
  reset is easy to miss, and nothing catches it.
- `edited` finds its handler by testing path segments in a fixed order, so
  each new control depends on every check above it.
- `view.rs` holds every page's view types and drawing in 3,953 lines.

Where the fields belong:

| Area | Fields |
|---|---|
| Data Editor (with its window and image pickers) | 39 |
| Shared (library, adapters, problems, caches, page) | 27 |
| Macro list and macro settings | 12 |
| Run, run Prompt, chooser | 12 |
| Logs window | 12 |
| Settings | 11 |
| Action editing (draft, tree, reference picker, key record, screen pick) | 10 |
| Overlay sync | 9 |
| Variables view | 7 |
| Command palette | 7 |
| YAML and AI Builders | 6 |
| Permissions | 6 |

## Target

```text
SqyreApp            coordinator: order of work, routing, cross-area steps
 ├─ core: Core      shared services and library data; no view state
 │   ├─ library     handle, generation, live tag filters, lookup, catalog, icons
 │   ├─ platform    adapters, shared sinks, UI services, bridges, jobs
 │   ├─ report      problems and the settings/variable problems last reported
 │   ├─ settings    SettingsStore: value, saved, attempted, blocked
 │   └─ cx          FrameCx
 ├─ macros: MacroPage
 │   ├─ list        names, query, sort, groups, rows
 │   ├─ meta        macro settings draft
 │   ├─ actions     action draft, tree rows, popup, reference picker,
 │   │              key record, screen pick
 │   ├─ variables   variable draft, declared, built-in and runtime rows
 │   └─ builders    YAML and AI text
 ├─ data: DataPage  programs, entities, draft, images, window and image pickers
 ├─ settings: SettingsPage   section, search, panic capture, permissions
 ├─ run: RunState   running macro, prompt, fired queue, chooser
 ├─ overlay: OverlaySync
 ├─ palette: Palette
 ├─ logs: LogsWindow
 └─ page, pending_delete, pending_replace, hooks, tray, shell_events
```

`MacroPage` owns the macro selection, because its five parts all read it. Key
records and screen picks sit inside it because they write its drafts. The two
pending prompts are plain values on `SqyreApp`, not an area: building and
confirming them reads both pages.

## Decisions

Agreed with the plan (owner, 2026-12-23).

1. **Areas own private state.** Each area is a struct in its own module with
   private fields, so neither another area nor `lib.rs` can reach in. This is
   what stops the god object growing back. Splitting files alone would not:
   every method could still touch all 158 fields.
2. **Areas take `Core` or one of its parts, never `&mut SqyreApp`.** `Core`'s
   parts are `pub(crate)` fields, not accessors, so `frame` can lend out
   `&mut core.settings` and `&core.cx` at the same time.
3. **`Core` holds services and library-derived data only.** Every area can
   reach it, so it is the easiest place for new state to pile up. Anything a
   page selects, types, filters or opens belongs to that page's area.
4. **Areas commit; only `SqyreApp` refreshes.** `Core::commit(ops, scope)`
   commits, reports a refusal, and bumps a library generation. Undo, redo and
   reload bump it too. `SqyreApp` refreshes when the generation has moved:
   after each intent, and after each poll or overlay event that can commit.
   Nobody has to remember the refresh, and a flow that commits and then selects
   what it made stays in one function. The rule that comes with it: **after a
   commit, a handler reads the library, never derived rows.**
5. **Areas do not call each other.** A handler that needs another area returns
   a request (`Select(path)`, `Run(path, command)`, `Launch(name)`,
   `ShowPage(page)`, `Reload`), and `SqyreApp` carries it out. Commits need no
   request.
6. **One `DraftSlot<E>`** replaces the four copies of draft/base/dirty. A save
   commits a clone and clears the slot only when it lands, so a refused save
   keeps the user's edits by doing nothing, and the restore code goes.
7. **Command enablement stays one table.** `SqyreApp` keeps one routing match
   and passes each area a `Gate { writable, running, undo }`, computed once per
   use; the area answers `may(path, command, library, &gate)`. `Gate` needs only
   `&self`, where `command_enabled` takes `&mut self` today just to reach the
   writer.
8. **Library-bound state is a nested struct.** Each area keeps its selection
   and drafts in one struct that a reload replaces with `Default`. Queries,
   sorts, collapsed groups and builder text sit outside it and survive, as they
   do today.
9. **Same crate.** The areas share `Core` and one frame, so separate crates
   would add public API without a boundary the module privacy lacks.
10. **The areas above are the intended size.** Split one further only when it
    has state that nothing else in it reads.

Considered instead: plain sub-structs with the methods left on `SqyreApp`. It
gives most of the readability for less work, but no enforced boundary. It is
where the work would rest if it stopped partway.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves never share a commit with logic changes.
- Outside Phase 2, no behaviour change. If a step shows another bug or drift,
  stop and ask; the fix is its own commit with its Example Map rule.
- A moved test's `Test:` citation is updated in the same commit
  (`map_citations.rs` checks it).
- No shims: no forwarding methods or re-exports left for old call sites.
- Code reached by Android also passes `make android-check`; `cfg(windows)`
  code passes `make windows`.
- `make coverage-floors` passes at the end of each phase (`sqyre-app` has a
  floor of 58.6).

## Phase 0: Prep (done)

1. Land the uncommitted `lib.rs` and `view.rs` work first. Moving code under
   it would make conflicts nearly certain.
2. ~~Link this plan from `structure/README.md`.~~ Done.

## Phase 1: Files (move-only, done)

3. Move methods into one module per area, still as `impl SqyreApp` (as
   `overlay.rs` does now), one area per commit. Free functions, private types
   and the area's tests move with them, the tests to `<area>/tests.rs`, so each
   test moves once. The Example Maps cite 127 tests in `lib.rs` (138
   citations). Shared fixtures such as `fixture_app` go to `src/test_support.rs`;
   tests that span areas go to `src/tests.rs`.
4. Move the functions that walk a field path (`ref_field_at`, `set_ref_field`,
   `key_field_at`, `set_key_field`, `coord_target_at`, `set_coord_field`) to
   `field_path.rs`. They use no app state. Merging their repeated walk is a
   separate, later commit.
5. Split `view.rs` into `view/` by the same pages: `macros`, `data`,
   `settings`, `overlays` (logs, palette, chooser, prompts) and `summary` (the
   action tree's rows and summaries), with the root, toolbar and status in
   `view/mod.rs`. Update its 2 `Test:` citations.

Result: `lib.rs` holds the struct, startup and the cross-area methods. Ownership
has not changed yet. **This is a legitimate place to stop.**

## Phase 2: Settle the drift (done)

The same thing is done in different ways in several places, so one shared path
would change behaviour by accident. These are fixed before the split (owner,
2026-12-23), each in its own commit with its Example Map rule and test. All were
found by reading; confirm each with a failing test first.

6. **One `select_macro(id)`** for every way a macro becomes selected: the list,
   New, Duplicate, AI import and YAML apply. It does what `select` does today:
   clears the broken selection, action, draft and tree popup, and rebuilds the
   rename text, tree, target tips and program icons. Today the others each do
   part of it; after an AI import or a YAML apply the tree and rename text still
   belong to the previous macro until the next refresh. The rule: a new,
   duplicated, imported or applied macro shows at once.
7. **Every page change goes through `show_page`.** The overlay hub's New Point
   and New Search Area, and a button's Open Settings, set the page directly, so
   surfaces stay open against `surfaces.md`. The hub actions also rebuild the
   Data Editor rows for the tab they switch to.
8. **Opening a surface closes every open surface it is not nested in** (nested:
   opened from inside the other). `surfaces.md` has this only for page changes,
   so add the rule there. Use one function that every opening goes through
   (`open_path`, the pickers, the prompts, the recorder), in place of separate
   checks. Closing a prompt this way is Cancel, as `surfaces.md` already says.
   The example that opens the palette, chooser, Add Action, a delete confirm and
   a row menu together (`leaving_a_page_closes_its_surfaces_and_coming_back_reopens_none`)
   can no longer happen as written, so rewrite it.
   The rule has no exceptions (owner, 2026-12-23): surfaces the app opens by
   itself, the run Prompt and the hotkey chooser, close the others too. So a run
   Prompt closes the Logs window following that run, and cancels a delete or
   rename prompt that was waiting. Add an example for each of the two.
9. **`PendingRename::Entity` carries the new name**, as the other variants do.
   Today confirming re-reads the name field, and any refresh resets that field
   to the saved name. The prompt blocks the window, but not commits from outside
   it: Disable in an overlay button's desktop menu, or a screen pick armed
   earlier. After one of those, Overwrite or Clear closes the prompt and
   renames nothing.

Found while doing these: `select` itself kept the previous macro's variables,
so `select_macro` rebuilds them too, and leaving a page left a key recorder
open. The surfaces and their one opening function are in `surfaces.rs`. Row
menus and choice lists are egui's to hold, so `sqyre-ui` reports one opened
from the page and closes them when asked.

## Phase 3: Foundations (done)

10. Extract `Core` and its parts, one part per commit. Saving settings also
    pushes the detection setting and marks the overlay for sync, so
    `SettingsStore::save` returns whether it saved and `SqyreApp` reacts.
11. Make post-commit code read the library: finding the new macro after New,
    Duplicate and AI import, `insert_action`, `select_new_program`, and
    `select_new_data_entity`, which reads the refreshed `data_bucket` (compute
    it with `active_bucket`).
12. Add the generation and `Core::commit`, convert the 24 callers, and move the
    refresh to `SqyreApp`. Keep the `recomputes` test: a frame without a commit
    still computes nothing (I15).
13. Add tests for a refused save of each draft kind: the edits stay and the form
    stays dirty. The review found none today.
14. Add `DraftSlot<E>`: `open`, `clear`, `measure` and `rebase`, with unit tests.
    Rebase compares values and dirty compares wire bytes, as now. Convert
    macro settings, then action, one commit each; the variable draft converts
    in Phase 4.
15. Convert the Data Editor: `DataDraft` becomes an enum of `DraftSlot`s.
    `DataBase` and `restore_data_draft` go. Seven kinds still need a match for
    each operation, so use one local dispatch macro rather than seven-arm
    matches throughout.
16. Add `Gate` and convert `command_enabled` to it, still on `SqyreApp`.

As built: `Core` is in `core.rs`, `Gate` in `gate.rs`, and `draft_slot.rs` holds
`OpenDraft<E>` (a draft, its base and whether they differ) with `DraftSlot<E>`
over it for a form that may have none open. `DataDraft` is an enum of
`OpenDraft`s, so an open Data Editor draft is never an empty one.

Two things to know when moving code: a selection made after a commit must drop
the draft it leaves, or the refresh takes the new entity for the old one changed
elsewhere; and an action gets a new id when it is committed, so find it by
comparing the tree before and after.

Phase 3 also stands on its own: one commit path and one draft implementation.
**This is the second legitimate place to stop.**

## Phase 4: Pilot, then decide

17. Convert the Variables view into an area, in place on `SqyreApp` until
    `MacroPage` exists. It has 7 fields but uses everything the large pages
    need: a selection from elsewhere, a draft, commits, refusals, problems,
    command enablement and a view.

As built: `Variables` in `macros/variables.rs`, with its library-bound state in
`Open`. What the later areas can copy:

- `view()` returns the area's view types, and tests outside the area read and
  edit through it as the page does.
- `Place` is the area's part of `unsaved::Place`: private fields, so the
  coordinator can only compare it and hand it back.
- `reload`, `refresh` and `sync_form` are the area's one line each in
  `reload_library`, `refresh_derived` and `sync_forms`. The selected macro is
  passed in, never kept.
- A form with a draft also answers for its unsaved edits (`is_dirty`,
  `form_is_selected`, `edits_gone_in`, `describe_edits`, `save`, `close_form`).

It needed no request type. The variable names offered in fields and the
unknown-variable warnings read the action draft, so they are in
`macros/actions.rs` and become the actions part's.

**Go or no-go.** Continue only if the area reads more simply than the code it
replaced, needed no accessor that exposes its fields, and changed no test's
asserted behaviour. Otherwise revise the plan. The logs, permissions and palette
areas cannot answer this: they have no drafts or commits.

**Go (2026-12-24).** What five files did to the view is behind one struct, and
`lib.rs` keeps one call for each step; the cost is about 110 more lines. No
method hands out a field, and no test asserts anything else. One change for the
areas with drafts: whether a draft's entity is gone, and whether it is a given
one, are questions for `DraftSlot`, not for each area to answer again.

## Phase 5: Small areas

One commit each. Each takes its fields, its part of `frame`, `edited`, `Close`
and `reload_library`, and its commands.

18. `LogsWindow`. The overlay outlines its hovered or pinned find, so it offers
    that find as a value.
19. `Permissions`, later held by `SettingsPage`
20. `Palette` (first user of requests)
21. `OverlaySync`
22. `RunState`. Launching also needs the overlay's detection counter and
    running mark, the prompt service, the Android kit and a palette rebuild.
    `SqyreApp::launch` keeps those steps together; `RunState` owns only what is
    running and what is waiting.

As built: `logs.rs`, `permissions.rs`, `palette.rs`, `overlay.rs` and `run.rs`
each hold their area, and none names `SqyreApp`. What the later areas can use:

- `Request` in `request.rs` is what an area asks to have done outside itself;
  `SqyreApp::carry_out` does it, in order. Besides decision 5's `ShowPage`,
  `Select`, `Run` and `Launch` it has `Open` (a surface), `NewEntity` and
  `ToggleWindow`. `Reload` had no user yet.
- Steps that span areas sit outside them: `launch.rs` starts and ends runs, and
  `sync_overlay` in `lib.rs` gathers what the overlay shows and carries out
  what was done to its buttons.
- `placement.rs` resolves places on the desktop from `Core` alone.
- The run's Prompt service is in `Platform`, beside the bridges: runs and the
  window share it. `RunState` holds only the answers being given.
- An area with a commit of its own takes `&mut Core` in a free function
  (`overlay::save_move`), so the app can refresh after each one.

## Phase 6: Pages

23. `SettingsPage`. Its view takes `&mut SettingsStore`.
24. `MacroPage`: create it around the pilot, then builders, list and meta, one
    commit each. Actions take several: draft and tree, then reference picker,
    then key record and screen pick.
25. `DataPage`: selection and lists; draft; each group of forms; images; the
    window picker; the image picker. One commit each.

As built: `settings.rs` holds `SettingsPage`, `macros/mod.rs` `MacroPage` and
`data/mod.rs` `DataPage`, each with its parts in files beside it. The backups,
updates, login item and first-start prompt stay on `SqyreApp`: they have modules
of their own and no page in the target. So do the monitor looks, which show on
both pages and in a run's Prompt. How the pages are made:

- The page owns the selection and passes it to its parts as a plain value. A
  part's methods are `pub(super)`, so the rest of the app sees only the page.
- State that two parts need belongs to the page. So the open popup, the
  reference picker, the key recorder, the screen pick and the finished recording
  are the page's own parts, not inside `actions` as the target shows: a key
  record writes the macro's settings or an action, and a pick or a reference
  goes into an action, an action default or a run's Prompt.
- Selecting goes through one method of the page, which shows the new macro in
  every part at once. Creating, copying and importing end with it. The Data
  Editor's forms follow its selection when the frame syncs them (`sync_form`).
- `MacroEdits` and `DataEdits` list what on a page can be unsaved, and
  `unsaved.rs` routes to them through `Edits`. `Saving` is what a save leaves
  for the app to finish: a rename or the YAML may ask first.
- The page's `Place` nests its parts' and is compared and handed back whole.
- `view` returns one struct (`Shown`) with every part's view, because the parts
  are lent out together and `frame` places them. The Data Editor places its own,
  in `data/page_view.rs`.
- A list or tree keeps the problems generation its own marks are from, and
  rebuilding its rows clears that.
- A form both pages have (an action's, an action default's) is not asked of the
  other page: the app passes the open default in, and what was picked for the
  form comes back as a `FieldEdit`, which `edit_form_action` puts into the
  right one.
- Steps that span areas are in `capture.rs` (recorder, picks, recordings),
  `forms.rs`, `unsaved.rs` and `confirms.rs`. Picks come back one at a time,
  because each drag builds on the one before. Screen Cap's pick is the macros'
  screen pick, so the tool asks for it with a `Request`.
- The primary resolution is `LibraryData`'s: it says which of a program's
  recordings count, for both pages, the palette and the lookup.
- `Core::commit_new` commits something new and finds it, for every kind made.
- Screen Cap and Match Check are the Data Editor's, for they show only on its
  tabs, of what it selects. A reload does not clear them.

## Phase 7: Coordinator (done)

26. `edited` becomes one routing match. The path alone does not decide: the
    page, the macro view and an open reference picker do too, and `search`
    means a different list on each page. Route on all four. Before the change,
    add a test over those four that records which area each known edit reaches.
27. `select`, `open_path`, `Close`, `close_page_surfaces` and `run_command`
    become routing the same way.
28. `refresh_derived` becomes an ordered list of area `refresh` calls. The order
    carries meaning (saved program icons load before the macro and tree rows
    that show them), so state each dependency beside its call.
29. `frame` becomes polls, then refresh, then drafts, then one view per area.

As built, first the small areas that Phase 6 left on `SqyreApp`: `BackupState`,
`UpdateState`, `Startup` (first-start prompt, login item), `RunFeedback` (click
marker), `HotkeyTags` (followed window), `MonitorLooks` and `Hooks` (the record
shortcut), each in its module. Then the routing:

- `control.rs` turns an edited path into one `Control`, in one pass over its
  segments. `edited` is one match over the control and the page, with a guard
  for an open reference picker. A control that means the same everywhere has a
  name there; the rest are `OnPage`, for the page on show to find in its own
  `edited`. The macro view is routed there, inside `MacroPage`, which owns it.
- `UpdatePress`, `BackupPress` and `RowChange` name an area's own buttons beside
  what they do, so each name in a path is read in one place.
- `tests/edits.rs` is the record of step 26: each known edit, on each page and
  view, with and without a picker, and the areas it changes. It was written
  against the old chain. It leaves out the Permissions buttons that act on the
  desktop, and Screen Cap's Save.
- `Surface::at` says which surface a path is of, and opening, closing and
  confirming all route on it. A delete's prompt is at the path of what it
  deletes, and the unsaved question is no surface, so both are asked for apart.
- `refresh_derived` keeps its old order. `LibraryData::read_icons` and
  `Core::offer_library` hold the steps that rebuild what `Core` has.
- `poll` is the polls and the refresh. `frame` starts with `sync_frame`: forms
  first, then the problem marks, as the forms can report problems. Then it reads
  what spans areas, and then takes one view from each.
- The Macros page is put together in `macros/page_view.rs`, like the Data
  Editor's, but from `Shown`, because the overlays take two of its parts.

`SqyreApp` also keeps `shown` and `leaving` (the unsaved question, a third
pending prompt), `hovered_option` (a list of either page writes it, the desktop
outline reads it), `status_seen` (the status line's own mark) and two counters,
`refreshed` and `recomputes`. The files that implement it are the coordinators:
`lib.rs`, `launch.rs`, `capture.rs`, `forms.rs`, `unsaved.rs`, `confirms.rs`,
`surfaces.rs` and `preview_outline.rs`.

## Phase 8: Lock it in

30. Add an invariant to `structure/README.md`: view state belongs to one area,
    `Core` holds none, and areas meet only in `SqyreApp`. Enforced by type
    (private fields) and by an architecture test that no area module names
    `SqyreApp`, its `tests.rs` excluded because area tests drive the whole app.
    What `Core` may hold stays a review rule: no type can check it.
31. Remove this plan and its link.

## Follow-up: typed edit targets

Not part of this plan; it needs its own, because it changes `sqyre-ui`.

After step 26 an area still recognises its controls by text, such as
`Segment::Field("mask-pick")`. `sqyre-app` and `sqyre-ui` use 78 such names. A
misspelled or renamed one compiles and the control silently does nothing.
Typed targets would make that a compile error. Doing it after the split lets
it land one area at a time.

## Done when

- `SqyreApp` holds only `Core`, the areas, the current page, the pending
  prompts, the platform handles that belong to no area, and the few values
  that Phase 7 names.
- No area can read another's fields, and no area module names `SqyreApp`.
- `Core` holds no selection, query, draft or open/closed state.
- There is one draft/base/dirty implementation, one commit path and one place
  that decides to refresh.
- `frame`, `edited`, `refresh_derived`, `select`, `open_path`,
  `command_enabled` and `run_command` only order and route work.
- Every existing test still asserts the same behaviour, apart from the Phase 2
  fixes. Its setup may change.

## Risks

- **Changed order.** Polls, refresh steps and `edited` checks depend on their
  order. Move them without reordering; steps 12, 26 and 28 are the ones to
  review most closely.
- **Stale rows after a commit.** Decision 4 leaves derived rows stale until the
  handler returns. Step 11 converts the known readers; look for others when
  converting each caller in step 12.
- **Test churn.** At least 96 of the 174 tests read `SqyreApp` fields directly,
  and the `lib.rs` tests call `commit_ops` 56 times and `refresh_derived` 60
  times. Budget for it in steps 12 to 25.
- **Conflicts with feature work.** `lib.rs` changes often. Phase 1 is the most
  exposed, so land it quickly; after that, work in different areas touches
  different files.
- **A second god object.** `DataPage` starts with 39 fields; step 25 splits it
  into parts as `MacroPage` is, not one flat struct. `Core` is the other
  candidate; decision 3 is the guard.
- **More indirection.** A feature that spans areas needs a request through
  `SqyreApp`. That is the price of the boundary; decision 10 keeps it from
  growing.
