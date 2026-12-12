# Plan 3: one way to start, configure and run a macro

**End state** (I4, I5, I8):

- **One gate.** `RunnableMacro` (in `sqyre-validate`, private field, built
  only by `RunnableMacro::check(&Macro)`) is the only thing the executor
  runs. `MacroLookup::get` (ports) returns it, so Run Macro validates
  through the same gate; greying a button is `check(m).is_ok()`. New edge
  `ports → validate` (downward). `SnapshotMacros` checks each macro once
  per run.
- **One set of tunables.** `RunOptions` (domain, `Bounded` fields:
  iteration and depth limits, log image edge, close-match distance, variant
  exit, release held inputs, restore cursor) is stored in settings
  directly; the executor and persist constants are deleted. `ExecDeps`
  becomes `RunOptions` + `RunServices`; services every run needs are not
  `Option`.
- **One kit.** `RunKit::new` is the only constructor (private fields),
  taking the values it copies, not `&SqyreApp`. Android refreshes its kit on
  change reports and settings changes, never per frame.
- **One running macro.** The run session's `running_macro` is the only
  answer to "which macro is running"; the overlay reads `&RunSession`. A
  run's outcome is a `Problem` on that macro (plan 4), cleared by its next
  successful run.
- **One loop shell.** The executor has one loop shell (stop check, pass
  log, Break and Continue) that every loop, repeat and navigation uses.
- **One search.** blur → scale → prepare → match → peaks exists once, as
  `sqyre_vision::search(SearchInput) -> SearchOutput` (region already
  resolved and clamped through `CoordinateResolver`; targets; settings;
  limits from `RunOptions`; match maps only when asked). The executor,
  Match Check and the overlay gate call it. Vision's primitives are
  `pub(crate)`, `ImageBuf` lives in ports, and `cargo deny` lets only
  `sqyre-vision` depend on `sqyre-match`. Whether to prepare the search is
  one rule in `SearchSettings`, not a caller's choice.

## Fixes

- **S3** (High) Sub-macros started by Run Macro are never validated.
- **S5** (High) Three image-search orchestrations (executor, Match Check, overlay gate).
- **S6** (High) `RunKit` built twice; the Android copy clones the library every frame (its compile failure is plan 0's).
- **S8** (Med) The overlay's running mark follows the list selection, not the run.
- **S17** (Med) Run limits defined twice; `ExecDeps` mixes tunables and services.
- **S18** (Med) No single "runnable" gate; `validate_macro` called from six places.
- **S53** (Low) Six copies of the Break / Continue loop shell (Loop, While, For each row, For each cell, Navigate Select, detection repeats).

## Steps

1. The executor's one loop shell (no behaviour change; any time after
   plan 0, before plan 1 step 4).

The rest after plan 2's one door (steps 1–5):

2. `RunKit::new`; both sites call it.
3. Android kit refresh from the change fan-out and settings sync. Test: no
   rebuild on a frame without a change.
4. Overlay running mark from the run session. Test: selecting another macro
   mid-run keeps the mark.
5. `RunOptions` in domain and settings; delete the duplicate constants.
6. `RunOptions` + `RunServices` replace `ExecDeps`.
7. `RunnableMacro`; executor entry points and `MacroLookup` take it;
   replace the six `validate_macro` call sites. Table test: hotkey binding,
   toolbar state, launch and Run Macro agree on an invalid macro, and the
   error names the invalid sub-macro.
8. `search` in vision, moved from the executor's `search/image.rs`; the
   executor calls it.
9. Match Check and then the overlay gate call it. A parity test over a
   fixture region shows all three return the same hits; any behavior
   change gets a rule in `search-detection.md` / `overlay-buttons.md`.
10. `ImageBuf` to ports, vision's primitives `pub(crate)`, `sqyre-match`
    dropped from executor and app, the `cargo deny` rule.
11. `make bench` before and after steps 8–10; the overlay gate's cost per
    tick must not grow.
