# Prompt action

## Story

During a run, Prompt opens a dialog that asks for catalog models or free text, writes answers into variables, and resumes on Confirm (Cancel / Stop ends the run).

## Rules

- Prompt is its own action (not folded into Wait). Wire key `prompt`; Wait category.
- One dialog with a section per question; each section paints that model’s picker (point, search area + cells, items, atlas list, or text field).
- Confirm writes each answer into the named variable (creates the store entry if undeclared, same as Set Variable). Cancel or Stop stops the run.
- Every answer is one string: catalog ref, cell-suffixed search-area ref, newline-separated item refs, or typed text.
- Consumers expand `{var}` before resolving coordinate refs, Image Search targets (newline splits), and OCR target. Navigate Select already expands atlas input.

## Examples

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

## Questions

_(none)_

## Out of scope

- Wait Timed / Continue key (see [wait.md](wait.md))
- Overlay-side pickers (`sqyre-overlay` cannot reuse app pickers)
- Navigate Select in-game chords
