# Growing lists are sorted, filterable, and honest when empty

## Rules

- Named lists present a stable, predictable order (usually display-name, case-insensitive).
- Lists that can grow beyond ~a screenful offer a filter; empty and no-match bodies show plain copy (not a blank void).
- Expand/collapse-all and similar bulk list actions respect the active filter.

## Examples

- the one where display names are sorted → order is case-insensitive by name
  `Test: crates/sqyre-app/src/pickers/tests.rs::sort_by_display_name_orders_case_insensitive`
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
- the one where the list query is empty vs non-empty → vacancy copy distinguishes “none yet” from “no match”
  `Test: crates/sqyre-app/src/widgets/empty_state.rs::list_vacancy_copy_empty_vs_filter`
- the one where a narrow dense list host is empty → vacancy prose wraps inside the pane
  `Test: crates/sqyre-app/src/widgets/empty_state.rs::vacancy_body_wraps_inside_narrow_extend_host`

## Questions

_(none)_

## Out of scope

- Settings window search keywords (see [settings-preferences.md](settings-preferences.md))
- Focus search field on open (see [search-on-open.md](search-on-open.md))
- Icon-first chrome (see [icon-chrome.md](icon-chrome.md))

## Implementation note (not acceptance criteria)

Prefer `macro_meta::cmp_display_name` / `pickers::sort_by_display_name`, `widgets::search_field` / `searchable_combo`, `list_vacancy` / `empty_state`.
