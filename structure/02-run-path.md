# Plan 02: one way to start, configure and validate a run

Status: planned. Findings: S3, S6, S8, S17, S18. Invariants: I4, I5.
Scope: `sqyre-validate` (`RunnableMacro`), `sqyre-executor` (`ctx.rs`,
`actions/submacro.rs`, `log_draw.rs`), `sqyre-ports` (`domain_ports.rs`,
`Cargo.toml`), `sqyre-persist` (`settings/runtime.rs`),
`sqyre-app` (`app/run/`, `app/edit/mod.rs`, `shell/overlay_sync.rs`,
`shell/toolbar.rs`), `sqyre-ui` (`toolbar.rs`, `macro_page/list.rs`).
Behavior maps: [`docs/examples/runtime/`](../docs/examples/runtime/).

Depends on plan 00 (Android builds) and plan 01 (one library door).

## Why

### S3 / S18 — validation is the caller's job, and Run Macro skips it

- Top-level launches validate (`app/run/mod.rs:314`, `:708`); hotkey bindings
  filter on it (`app/edit/mod.rs:156`); the toolbar, macro list and shell
  toolbar call it to grey out buttons (`ui/toolbar.rs:155`,
  `ui/macro_page/list.rs:150`, `app/shell/toolbar.rs:298`).
- `run_macro` (`executor/src/actions/submacro.rs:38-53`) looks the target up
  and runs it after checking only that its root is a Loop. A macro the run
  button refuses still runs when another macro calls it.

### S6 — `RunKit` built twice, and cloned every frame on Android

- Desktop: `launch_macro` (`app/run/mod.rs:347-378`). Android:
  `refresh_android_overlay_kit` (`:640-667`). Twenty-five fields copied by
  hand in each; the copies have already drifted (plan 00).
- `refresh_android_overlay_kit` runs from `sync_macro_overlay`
  (`shell/overlay_sync.rs:163`), which runs every frame
  (`shell/frame_state.rs:68`): it clones every macro and the whole catalog
  per frame.

### S8 — two answers to "which macro is running"

- `sync_macro_overlay` (`shell/overlay_sync.rs:141-151`) uses the list
  selection while a run is live. Selecting another macro mid-run
  (`shell/macro_page.rs:197-199`, no running guard) moves the overlay's
  running mark.
- The run itself records `running_macro_slot()` (used by
  `start_macro_by_name`, `:243-249`).

### S17 — run limits defined twice; `ExecDeps` mixes two jobs

- `DEFAULT_WHILE_MAX_ITERATIONS`, `DEFAULT_RUN_MACRO_MAX_DEPTH`,
  `DEFAULT_LOG_IMAGE_MAX_EDGE` exist in `persist/settings/runtime.rs:29-34`
  (`i32`) and `executor/src/ctx.rs:43-46` / `log_draw.rs:7` (`usize`). Each
  launch converts with `.max(1) as usize` by hand. This is what finding D of
  `structural-duplication.md` removed elsewhere.
- `ExecDeps` (`ctx.rs:346-375`) holds six tuning values and fifteen
  `Option<&dyn …>` services; a missing service shows up only when an action
  needs it (`PortError::not_configured`).

## Decisions

- **`RunnableMacro`** (in `sqyre-validate`, owner's decision 2026-12-10):
  a macro that passed `validate_macro`, built only by
  `RunnableMacro::check(&Macro)`; its field is private, so no other crate
  can build one unchecked. The executor's entry points take it.
  `MacroLookup::get` (in `sqyre-ports`) returns
  `Result<RunnableMacro, LookupError>`, so Run Macro validates through the
  same constructor. Callers that only want to grey a button call
  `RunnableMacro::check(m).is_ok()`; there is no second rule.
  - Why validate and not the executor: `MacroLookup` is a ports trait and
    the UI greys buttons with `check`. In the executor, ports → executor
    would close a cycle (executor → ports) and the UI would gain an
    executor edge. Validate depends only on domain, so the one new edge is
    `ports → validate`, which points down.
- **`RunOptions`** (in `sqyre-domain`, beside the other `Bounded` constants
  from finding D): `while_max_iterations`, `run_macro_max_depth`,
  `log_image_max_edge`, `close_matches_distance`, `variant_exit_early`,
  `release_held_inputs`, `restore_cursor`. One definition, one type, `Bounded`
  ranges. Settings store `RunOptions` directly; executor constants are deleted.
  Named for what it holds, limits and run switches (owner, 2026-12-10).
- **`ExecDeps` → `RunOptions` + `RunServices`.** Services that every run needs
  (automation, capturer, macro lookup, icons, resolver, stop flag, logger)
  are not `Option`. Optional ones (OCR, window focuser, prompt, continue
  waiter, click FX, highlighter, runtime vars) stay `Option` with a reason.
- **`RunKit::new`** is the only constructor. It takes the values it copies
  (the library's macros and catalog, `RunOptions`, the run's services), not
  `&SqyreApp` (root `AGENTS.md`: no hub when a narrower type works).
  Android refreshes its stashed kit on `ChangeReport`s and on settings
  changes, not per frame.
- **Running macro** has one owner: the run session's `running_macro` slot.
  Everything that shows "running" reads it.

## Steps

1. **Validate nested runs (behavior, small).** In `submacro.rs`, call
   `validate_macro` on the target before running it; a failure is an
   `ExecError::InvalidMacro { name, source }` (new variant, `#[source]`
   `ValidateError`). Rule + test in
   `docs/examples/runtime/` (new rule in the map that owns Run Macro).
   Adds the `sqyre-executor → sqyre-validate` edge (downward; lower crates
   have no `cargo deny` rule). Ships before the type work so the hole
   closes first.
2. **One `RunKit` constructor.** `RunKit::new`; both sites call it.
   Move-only plus the shared function.
3. **Android kit refresh on change.** Call `refresh_android_overlay_kit` from
   the `ChangeObserver` fan-out and from settings sync, not from
   `sync_macro_overlay`. Test: the kit is rebuilt after a commit, not after a
   frame with no change.
4. **Running macro from the slot.** `sync_macro_overlay` reads the run
   session's slot. Test: select another macro during a run; the overlay keeps
   the running mark on the running macro. Rule in
   `docs/examples/runtime/overlay-buttons.md`.
5. **`RunOptions` in domain.** Define it with `Bounded` fields; settings use
   it (serde shape unchanged for existing keys, or changed with a validate
   update; no aliases); delete the executor and persist duplicates.
6. **Split `ExecDeps`.** `RunOptions` + `RunServices`; make required services
   non-optional; update `executor/src/test_support.rs` builders.
7. **`RunnableMacro`.** Introduce the type in `sqyre-validate`; add the
   `sqyre-ports → sqyre-validate` edge (and to the plan 09 allowed-edge
   list); executor entry points and `MacroLookup` use it; replace the six ad-hoc `validate_macro` calls with
   `RunnableMacro::check`. `SnapshotMacros` checks each macro once, on its
   first lookup, and keeps the result for the run, so a Run Macro inside a
   loop does not re-validate (a macro edited mid-run is not affected: the
   snapshot is taken at launch).

## Tests

- Step 1: nested invalid macro fails the run with the validation message.
- Step 3/4: headless app tests with `test_scaffolding`.
- Step 5: settings round-trip with `RunOptions`; ranges come from `Bounded`.
- Step 7: hotkey binding, toolbar enable state and launch all agree for the
  same invalid macro (one table-driven test).
- `sqyre-executor` floor stays ≥ 85.

## Risks

- Step 1 can make a macro that "worked" stop. That is the point, but the
  message must say which sub-macro is invalid and why.
- Step 5 touches `settings.yaml`. Follow `crates/AGENTS.md`: change the
  schema directly and update the validate and round-trip tests.

- **Run outcomes are problems.** The run session reports each run's end
  to plan 05's `Problems` by `NameKey`: a failure is an `Error` on that
  macro (shown on its list row, play button, hotkey chip, overlay buttons
  and the Run Macro actions that call it), cleared by the macro's next
  successful run; nothing is saved across restarts. The control that
  started the run is the origin its tip pops from.

## Compile-time checks this plan lands

- `RunnableMacro` has a private field and one constructor, `check` (step
  7). `execute_macro_with` and the executor's other entry points take it,
  and `MacroLookup::get` returns it, so an unvalidated macro cannot reach
  the executor (I4). The table test in step 7 stays as the behavior check;
  no fitness test is needed.
- `RunServices` has no `Option` for a service every run needs (step 6): a
  launch that forgets one does not compile.
- `RunKit` fields are private and `RunKit::new` is its only
  constructor (step 2), so a second hand-built kit (S6) does not compile.
- The overlay's running mark takes `&RunSession` (step 4), not a macro
  name, so the list selection cannot be passed in.
- `RunOptions` is the only type for the tunables (step 5); the executor and
  persist constants are deleted, so a second definition would be a new
  item, not a silent copy.

## Done when

- Every path that starts a macro, including Run Macro, goes through
  `RunnableMacro::check` (I4).
- Each run limit is defined once (I5); `ExecDeps` is gone.
- Android builds a kit only when the library or settings change.
