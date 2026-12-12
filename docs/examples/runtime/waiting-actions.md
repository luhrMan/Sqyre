# Waiting actions: Wait and Prompt

## Story

A run can pause until time passes, until a continue chord, or until the user answers a Prompt; answers land in variables, and Stop or Cancel always ends the wait.

## Rules

### Every wait

- Every blocking wait (timed Wait, continue-key Wait, Prompt, detection waits) returns promptly when the run is stopped. Cancelling a Prompt stops the run.

### Detection waits

- An Image Search, OCR or Find Pixel that waits or repeats looks for up to its **Wait seconds**; with none set it has no time limit and waits until found (or gone) or stopped, and 0 seconds looks once.
- It pauses its **Interval** between looks: a whole number of milliseconds from 1, or, unset, the platform's own (500 ms on Android).
- A repeat makes at most its **Max iterations** passes, a whole number from 1; unset, it makes up to the run's loop limit, the same limit an empty Loop count runs to (100,000 unless changed in settings).
- No time, interval or limit is a stand-in 0: a saved 0 interval or limit is refused.

### Wait

- Wait has two modes: **Timed** (sleep **Time** ms) and **Continue key** (**Message**, **Continue keys**, **Pass through**). The other mode's fields are unused ([action-tree.md](../ui/action-tree.md#unused-fields)); Continue key requires a chord.
- Blank Wait seeds Timed with the default duration.
- Continue key passes the chord through when asked and uses the Android continue path on Android.

### Prompt

- Prompt is its own action in the Wait category. It opens one dialog in the main window with a section per question; each section paints that model’s picker (point list, search-area list + cell pick, item grid, atlas list grouped by program, or text field).
- Confirm is disabled until every question has a non-empty answer.
- Confirm writes each answer into the named variable, creating it if undeclared (as Set Variable does). Cancel writes nothing.
- Every answer is one string: catalog ref, cell-suffixed search-area ref, newline-separated item refs, or typed text.
- Consumers expand `{var}` before resolving coordinate refs, Image Search targets (newlines split entries), and OCR targets.

## Examples

### Detection waits

- the one where a Wait Until Found has no seconds, then 0.5, then 0 → it waits with no time limit, then for half a second, then looks once  
  `Test: crates/next/sqyre-next-domain/src/action/model.rs::a_wait_without_seconds_has_no_time_limit_and_zero_looks_once`
- the one where a Repeat Until Found has no max iterations, then 3 → it runs to the run's loop limit of 100,000, then 3 times  
  `Test: crates/next/sqyre-next-domain/src/action/model.rs::a_repeat_without_a_cap_runs_to_the_loop_limit`
- the one where run options name a loop limit, Run Macro depth, close-match distance or log image edge of 0 → they do not load  
  `Test: crates/next/sqyre-next-domain/src/run_options.rs::zero_is_never_read_as_a_limit`

### Wait

- the one where Wait is Continue key → executor blocks on the continue waiter for that chord  
  `Test: crates/sqyre-executor/src/actions/mod.rs::continue_key_wait_uses_continue_waiter`
- the one where a timed Wait runs under stop → interruptible sleep returns stopped  
  `Test: crates/sqyre-executor/src/run.rs::interruptible_sleep_returns_stopped`

### Prompt

- the one where every question draft is empty → Confirm stays gated (`is_ready` false)  
  `Test: crates/sqyre-ui/src/run/prompt.rs::tests::prompt_confirm_stays_gated_until_drafts_ready`
- the one where Esc is pressed on the Prompt dialog → the worker receives cancel / stopped  
  `Test: crates/sqyre-ui/src/run/prompt.rs::tests::prompt_dialog_esc_cancels`
- the one where Prompt confirms → variables receive the answers  
  `Test: crates/sqyre-executor/src/actions/mod.rs::prompt_writes_answers_into_variables`
- the one where Prompt cancels → the run stops and no variable is written  
  `Test: crates/sqyre-executor/src/actions/mod.rs::prompt_cancel_stops_the_run`
- the one where Move uses `{Spot}` → the coordinate resolver sees the expanded ref  
  `Test: crates/sqyre-executor/src/run.rs::move_expands_variable_coordinate_ref`
- the one where a search-area variable carries `@cells` → expansion keeps the suffix  
  `Test: crates/sqyre-executor/src/resolve.rs::tests::resolve_coord_ref_expands_and_keeps_cell_suffix`
- the one where an Image Search target is `{Items}` with newlines → entries split before tag expansion  
  `Test: crates/sqyre-executor/src/resolve.rs::tests::expand_image_target_entries_splits_newlines`

## Out of scope

- Editor form for authoring Prompt questions
- Overlay-side pickers (`sqyre-overlay` cannot reuse app pickers)
- Navigate Select chord navigation (it expands atlas input itself)
