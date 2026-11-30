# Wait (timed delay and continue key)

## Story

Authors wait until time passes or until a continue chord — both live on one Wait action with an explicit mode.

## Rules

- Wait has two modes: **Timed** (sleep `time` ms) and **Continue key** (`message`, `continue_key`, `pass_through`).
- Timed hides continue-key fields; Continue key hides `time` and requires a continue chord.
- Blank Wait seeds Timed with the default duration.
- Continue-key Wait uses `ContinueKeyWaiter` (same pass-through / Android continue path as before). There is no separate Pause action.
- Documents with wire `type: pause` fail to load (no serde alias).

## Examples

- the one where Wait is Continue key → executor blocks on the continue waiter for that chord  
  `Test: crates/sqyre-executor/src/actions/mod.rs::continue_key_wait_uses_continue_waiter`
- the one where a timed Wait runs under stop → interruptible sleep returns stopped  
  `Test: crates/sqyre-executor/src/run.rs::interruptible_sleep_returns_stopped`

## Questions

_(none)_

## Out of scope

- Prompt dialog / catalog picks (see [prompt.md](prompt.md))
- Navigate Select chord navigation
