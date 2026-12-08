# Variables view lists declared, runtime, and built-in vars

## Story

The Variables view of the selected macro (the macro page's middle; see [app-shell.md](app-shell.md)) edits declared macro variables and shows runtime / built-in values without leaving dead empty bands in the pane.

## Rules

- Declared list absorbs leftover height when the Runtime strip is empty or short.
- Declared, Runtime and Built-ins are `ListView`s ([list-view.md](list-view.md)). Clicking a declared variable edits it; its row menu offers Edit / Remove.
- Built-ins rows show `name — description` on one line, elided with the full text on hover; no horizontal scrollbar.
- Runtime filter uses the shared fuzzy matcher (same as other searchable lists).

## Examples

- the one where Runtime has no snapshot → declared list reaches the window bottom
  `Test: crates/sqyre-ui/src/variables_panel.rs::short_runtime_list_reaches_window_bottom`
- the one where Built-ins descriptions are long → they elide, no horizontal scrollbar
  `Test: crates/sqyre-ui/src/variables_panel.rs::builtins_list_has_no_horizontal_scrollbar`
- the one where the runtime filter is a fuzzy subsequence → matching names stay, others drop
  `Test: crates/sqyre-ui/src/variables_panel.rs::runtime_filter_uses_fuzzy_subsequence`


- the one where a declared variable is clicked → its edit form opens
  `Test: crates/sqyre-ui/src/variables_panel.rs::clicking_a_declared_variable_opens_its_edit_form`

## Out of scope

- Variable-ref autocomplete inside action editors (see [var-ref-fields.md](var-ref-fields.md))
- App shell slot ownership (see [app-shell.md](app-shell.md))
- Floater fit / fill contracts for remaining overlays (see [dialog-layout.md](dialog-layout.md))
