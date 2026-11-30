# Runtime Prompt dialog

## Story

While a macro waits on Prompt, the main window shows one dialog whose sections match the chosen models; Confirm stays gated until every question has a value.

## Rules

- Section UI matches the question kind (point list, search-area list + cell pick, item grid, atlas list, or text field).
- Search-first lists focus the filter on open (same one-shot focus as other pickers).
- Esc cancels (stops the run); Confirm is disabled until every question has a non-empty answer.
- Atlas picks use a searchable list grouped by program (coord-list style).

## Examples

- the one where every question draft is empty → Confirm stays gated (`is_ready` false)  
  `Test: crates/sqyre-app/src/run_prompt.rs::tests::prompt_confirm_stays_gated_until_drafts_ready`
- the one where Esc is pressed on the Prompt dialog → the worker receives cancel / stopped  
  `Test: crates/sqyre-app/src/run_prompt.rs::tests::prompt_dialog_esc_cancels`

## Questions

_(none)_

## Out of scope

- Editor form for authoring Prompt questions (domain/editor maps)
- Continue-key Wait UI (see [runtime/wait.md](../runtime/wait.md))
