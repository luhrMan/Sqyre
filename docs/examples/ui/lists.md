# Lists: one constructor, sorted, filterable, honest when empty

## Story

Every selectable list in Sqyre is built from one `sqyre_ui::layout::ListView`
constructor, so filtering, grouping,
selection, keyboard navigation, scroll-into-view, row chrome, context menus and
empty states look and behave the same everywhere. The same constructor renders
grouped trees (tag folders, program groups).

## Rules

### Constructor and rows

- **Rows.** A row shows a label and, optionally, a leading icon or thumbnail,
  trailing text (hotkey, count), a badge (error / warn) and a hover body. Labels
  that do not fit elide with the full text on hover
  ([surface-sizing.md](surface-sizing.md)).
- **Two row sizes.** Compact text rows, and tall thumbnail rows (overlay buttons,
  icon variants, action-log images). A list picks one size; rows do not mix.
- **Separators** between rows paint at 25% opacity.
- **Context menu.** Optional per-row menu built from caller items; destructive
  items use the shared danger styling and confirm flow ([prompts.md](prompts.md)).
- **Disable.** Wherever a row can be disabled (list rows, atlas members, macro-tree
  actions), Disable keeps it in place, labels it disabled, and skips it wherever
  it would be used; its menu entry becomes **Enable**, which puts it back.

### Order, filter, empty

- Named lists present a stable, predictable order: display-name,
  case-insensitive. Callers may supply their own order (ranked command palette,
  chronological action logs).
- Lists that can grow beyond about a screenful offer a filter. Every filter is
  one search row in the side panel's top bar: magnifier + field (+ eraser) with
  list actions (expand-all, sort, refresh) trailing it, and the filtered body
  flush under it — no separator between them. The row is always shown; no
  button summons or hides a search field.
- Filters trim the query and match it as a case-folding subsequence everywhere
  (label plus caller keywords: names, tags, keywords).
- Empty and no-match bodies show plain copy via `list_vacancy`, with the
  caller's noun: "none yet" vs "no match for …" — never a blank void.

### Groups

- Rows may carry a group path (`"tag/sub"`, program name). Groups render as
  collapsible headers with counts and optional icons; nested paths nest.
- Expand/collapse-all and other bulk list actions act on the groups visible
  under the active filter.
- A filter reveals what it matches, in lists and in Settings alike: a group or
  collapsed disclosure (Advanced) holding a match opens without changing the
  user's own open / closed state; a match on a group, section or subsection
  title shows all its rows; groups left with nothing hide. A list may declare
  groups that show while empty (Data Editor programs with nothing yet).
- A list may make headers selectable (Data Editor program headers select the
  program); the chevron still opens / closes. Open / closed state lasts for the
  session only; it is not saved to settings.
- A list may collect rows without a group under a trailing named group (macro
  list: "Untagged").

### Selection and keys

- The caller owns a single selected key. Lists are single-select; the selected
  key anchors keys and scrolls into view once when it changes from outside the
  list (keyboard, command, navigation) — never on every frame.
- ↑/↓ move selection in painted order, wrapping from the last row to the first
  and back, skipping rows inside closed groups; Enter activates. Same keys and
  the same wrap in every list that has keyboard focus and in every suggestion
  dropdown (`{var}` / `@` token autocomplete, YAML builder, tag chips). Esc
  follows [keyboard-focus.md](keyboard-focus.md).

## Examples

### Constructor and rows

- the one where list rows are separated → every separator paints at 25% opacity  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::row_separators_paint_at_25_percent_opacity`  
  `Test: crates/sqyre-ui/src/layout/separators.rs::list_item_separator_paints_accent_at_25_percent`
- the one where Add Action opens → its actions are list rows grouped by category  
  `Test: crates/sqyre-ui/src/add_action.rs::actions_are_list_rows_grouped_by_category`
- the one where a Data Editor point row is clicked → that point is selected  
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::clicking_a_point_row_selects_it`
- the one where a point is clicked in the point picker → `program␟key` is picked  
  `Test: crates/sqyre-ui/src/pickers/coord_list.rs::clicking_a_point_picks_program_and_key`

### Order, filter, empty

- the one where display names are sorted → order is case-insensitive by name  
  `Test: crates/sqyre-ui/src/pickers/tests.rs::sort_by_display_name_orders_case_insensitive`
- the one where the query has surrounding spaces or other case → it matches the same rows  
  `Test: crates/sqyre-ui/src/text/query.rs::query_trims_and_folds_case`
- the one where the list is filtered → empty groups are hidden and rows match on label or keywords  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::filter_hides_empty_groups_and_matches_keywords`
- the one where the Data Editor program search is typed → the left program list filters  
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::program_search_filters_the_program_list`
- the one where the list query is empty vs non-empty → vacancy copy distinguishes “none yet” from “no match”  
  `Test: crates/sqyre-ui/src/widgets/empty_state.rs::list_vacancy_copy_empty_vs_filter`
- the one where the Settings section list is filtered to nothing → it reports no visible rows, so the "no match" line shows  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::filtered_to_nothing_reports_no_visible_rows`
- the one where a narrow dense list host is empty → vacancy prose wraps inside the pane  
  `Test: crates/sqyre-ui/src/widgets/empty_state.rs::vacancy_body_wraps_inside_narrow_extend_host`

### Groups

- the one where a program name is typed → that program's rows all show  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::group_name_match_reveals_all_its_rows`
- the one where All programs scope is on → points sit under an open program header, and clicking the header selects the program  
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::all_programs_scope_groups_points_under_a_selectable_program_header`
- the one where the same entity appears under two groups (multi-tag macro) → each copy has its own row id and menu, and ↓ skips the copy  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::repeated_key_paints_once_per_group_and_keys_skip_the_copy`  
  `Test: crates/sqyre-ui/src/macro_page/list.rs::multi_tag_appears_under_each_leaf`
- the one where a macro tag header's key toggle is clicked → the tag joins the hotkey filter  
  `Test: crates/sqyre-ui/src/macro_page/list.rs::tag_hotkey_toggle_reports_a_click`

### Selection and keys

- the one where ↑ / ↓ / Enter are pressed while the panel search has focus → selection moves in painted order and Enter activates  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::arrow_down_moves_selection_in_painted_order`
- the one where ↓ is pressed on the last row (or ↑ on the first) → selection wraps to the other end  
  `Test: crates/sqyre-ui/src/layout/list_nav.rs::step_index_wraps_and_enters_from_either_end`
- the one where ↓ is pressed on the last suggestion of an autocomplete popup → the first suggestion is highlighted  
  `Test: crates/sqyre-ui/src/widgets/autocomplete.rs::step_selection_wraps_and_clamps_stale_index`
- the one where ↓ walks past the last tag suggestion → the first fills the draft, and ↑ wraps back to the last  
  `Test: crates/sqyre-ui/src/widgets/tags.rs::arrow_highlight_fills_draft_without_collapsing_list`
- the one where collapse-all runs → rows inside closed groups are skipped by keys  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::collapse_all_closes_groups_and_hides_rows_from_keys`
- the one where the selection sits in a closed group and scroll is requested → the group opens  
  `Test: crates/sqyre-ui/src/layout/list_view.rs::scroll_to_selected_opens_the_rows_group`

## Out of scope

- The action tree: its own chrome, Else folders, multi-select and drag-and-drop
  (see [action-tree.md](action-tree.md))
- Multi-select, drag, and group header menus in lists, until a list needs them
- Grids (item / icon pickers, overlay icon grid, mask item previews)
- Field dropdowns that share a text field's focus (tag suggestions, var-ref
  autocomplete, searchable combos) — beyond sharing the ↑/↓ wrap
- Settings search keywords (see [settings-preferences.md](settings-preferences.md))
