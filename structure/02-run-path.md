# Plan 02: one way to start, configure and validate a run

**End state** (I4, I5):

- `RunnableMacro` (in `sqyre-validate`, private field, built only by
  `RunnableMacro::check(&Macro)`) is the only thing the executor runs.
  `MacroLookup::get` (ports) returns it, so Run Macro validates through the
  same gate; greying a button is `check(m).is_ok()`. New edge
  `ports → validate` (downward). `SnapshotMacros` checks each macro once per
  run.
- `RunOptions` (domain, `Bounded` fields: iteration and depth limits, log
  image edge, close-match distance, variant exit, release held inputs,
  restore cursor) is stored in settings directly; the executor and persist
  constants are deleted.
- `ExecDeps` becomes `RunOptions` + `RunServices`; services every run needs
  are not `Option`.
- `RunKit::new` is the only constructor (private fields), taking the values
  it copies, not `&SqyreApp`. Android refreshes its kit on change reports
  and settings changes, never per frame.
- The run session's `running_macro` is the only answer to "which macro is
  running"; the overlay reads `&RunSession`.
- A run's outcome is a `Problem` on that macro (plan 05), cleared by its
  next successful run.

## Steps

1. `RunKit::new`; both sites call it.
2. Android kit refresh from the change fan-out and settings sync. Test: no
   rebuild on a frame without a change.
3. Overlay running mark from the run session. Test: selecting another macro
   mid-run keeps the mark.
4. `RunOptions` in domain and settings; delete the duplicate constants.
5. `RunOptions` + `RunServices` replace `ExecDeps`.
6. `RunnableMacro`; executor entry points and `MacroLookup` take it; replace
   the six `validate_macro` call sites. Table test: hotkey binding, toolbar
   state, launch and Run Macro agree on an invalid macro, and the error
   names the invalid sub-macro.
