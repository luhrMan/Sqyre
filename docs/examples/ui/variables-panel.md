# Variables panel lists declared, runtime, and built-in vars

## Story

The Variables right-panel host edits declared macro variables and shows runtime / built-in values without leaving dead empty bands in the pane.

## Rules

- Declared list absorbs leftover height when the Runtime strip is empty or short.
- Built-ins list does not grow a horizontal scrollbar for wrapped descriptions.
- Runtime filter uses the shared fuzzy matcher (same as other searchable lists).

## Examples

- the one where Runtime has no snapshot → declared list reaches the window bottom
  `Test: crates/sqyre-app/src/variables_panel.rs::short_runtime_list_reaches_window_bottom`
- the one where Built-ins descriptions wrap → no horizontal scrollbar
  `Test: crates/sqyre-app/src/variables_panel.rs::builtins_list_has_no_horizontal_scrollbar`
- the one where the runtime filter is a fuzzy subsequence → matching names stay, others drop
  `Test: crates/sqyre-app/src/variables_panel.rs::runtime_filter_uses_fuzzy_subsequence`

## Questions

_(none)_

## Out of scope

- Variable-ref autocomplete inside action editors (see [var-ref-fields.md](var-ref-fields.md))
- App shell slot ownership (see [app-shell.md](app-shell.md))
- Floater fit / fill contracts for remaining overlays (see [dialog-layout.md](dialog-layout.md))
