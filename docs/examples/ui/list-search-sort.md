# Growing lists are sorted, filterable, and honest when empty

## Rules

- Named lists present a stable, predictable order (usually display-name, case-insensitive).
- Lists that can grow beyond ~a screenful offer a filter; empty and no-match bodies show plain copy (not a blank void).
- Expand/collapse-all and similar bulk list actions respect the active filter.
- Every filter uses one search row: magnifier + field (+ eraser) with list actions (expand-all, refresh) trailing it, and the filtered body flush under it — no separator between them.
- Esc clears a typed query first; the next Esc does the surface's own close / back.
- Filters trim the query and match it as a case-folding subsequence everywhere (names, tags, keywords).

## Examples

- the one where display names are sorted → order is case-insensitive by name
  `Test: crates/sqyre-ui/src/pickers/tests.rs::sort_by_display_name_orders_case_insensitive`
- the one where the data-editor header search is typed → rows filter and the query is preserved
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_header_search_filters_and_preserves_query`
- the one where the data-editor program icon is clicked → model tabs stay in shell-left navigation and a searchable program dropdown opens from the icon
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_program_icon_opens_selector_dropdown`
- the one where the Programs tab is open → add-running-programs sits immediately right of the search icon
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_add_running_programs_sits_beside_search`
- the one where the data-editor list scope changes with search hidden → the funnel stays beside the search toggle and the list regroups
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_scope_all_programs_restores_group_headers`
- the one where the data-editor list is grouped → expand/collapse sits beside the funnel and is hidden for a flat list
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_all_programs_expand_collapse_all`
- the one where items sort menu hosts tag priority → the sort button stays beside the list controls while search is hidden
  `Test: crates/sqyre-app/tests/ui_interaction.rs::data_editor_items_sort_menu_hosts_tag_priority`
- the one where macro-list expand/collapse-all runs with an active search → expand trails the filter
  `Test: crates/sqyre-app/tests/ui_interaction.rs::macro_list_expand_collapse_all_trails_search`
- the one where `/` is pressed in a window whose search takes shortcuts → the search focuses, unless another field there has focus
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::search_shortcut_focuses_field_unless_another_field_has_focus`
- the one where Esc is pressed in the command palette with a typed query → the query clears; Esc again closes
  `Test: crates/sqyre-ui/src/command_palette.rs::escape_clears_query_before_closing`
- the one where the query has surrounding spaces or other case → it matches the same rows
  `Test: crates/sqyre-ui/src/text/query.rs::query_trims_and_folds_case`
- the one where the list query is empty vs non-empty → vacancy copy distinguishes “none yet” from “no match”
  `Test: crates/sqyre-ui/src/widgets/empty_state.rs::list_vacancy_copy_empty_vs_filter`
- the one where a narrow dense list host is empty → vacancy prose wraps inside the pane
  `Test: crates/sqyre-ui/src/widgets/empty_state.rs::vacancy_body_wraps_inside_narrow_extend_host`


## Out of scope

- Settings window search keywords (see [settings-preferences.md](settings-preferences.md))
- Focus search field on open (see [search-on-open.md](search-on-open.md))
- Icon-first chrome (see [icon-chrome.md](icon-chrome.md))

## Implementation note (not acceptance criteria)

Prefer `macro_meta::cmp_display_name` / `pickers::sort_by_display_name`, `widgets::search_row` / `layout::search_list` / `searchable_combo`, `text::Query`, `widgets::escape_clears`, `list_vacancy` / `empty_state`.
