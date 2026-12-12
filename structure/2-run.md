# Plan 2: one run path

**End state** (I4, I5, I8):

- **One gate.** `RunnableMacro` (validate; private field; only
  `RunnableMacro::check(&Macro)` builds it) is the only thing the executor
  runs; `MacroLookup::get` returns it (edge `ports → validate`).
- **One set of tunables.** `RunOptions` (domain, `Bounded`) stored in
  settings; `ExecDeps` becomes `RunOptions` + `RunServices` (from plan 3's
  `Services`).
- **One kit.** `RunKit::new` takes values, not `&SqyreApp`; Android
  refreshes it on change reports and settings changes, never per frame.
- **One running macro:** the run session's `running_macro`, read by the
  overlay.
- **One loop shell** for every loop, repeat and navigation.
- **One search.** `sqyre_vision::search(SearchInput) -> SearchOutput`,
  called by the executor, Match Check and the overlay gate; vision's
  primitives `pub(crate)`, `ImageBuf` in ports, only vision depends on
  match (`cargo deny`).

**Fixes:** S3, S5, S6, S8, S17, S18, S53.

## Steps

1. The loop shell (any time; before plan 1 step 8).

After plan 1 step 5:

2. `RunKit::new`; both sites call it.
3. Android kit refresh from change reports. Test: no rebuild on a frame
   without a change.
4. Overlay running mark from the run session. Test: selecting another
   macro mid-run keeps it.
5. `RunOptions` in domain and settings.
6. `RunOptions` + `RunServices` replace `ExecDeps` (after plan 3 step 3).
7. `RunnableMacro` everywhere. Table test: hotkey, toolbar, launch and Run
   Macro agree; the error names the invalid sub-macro.
8. `search` in vision; the executor calls it.
9. Match Check and the overlay gate call it; parity test on a fixture.
10. `ImageBuf` to ports, primitives `pub(crate)`, `cargo deny` rule.
11. `make bench` around 8–10; the overlay gate's tick cost does not grow.
