# One list constructor builds every selectable list

> **Status: draft for review.** Rules and examples below are proposals. Examples
> marked *(proposed)* get a `Test:` citation when the behavior lands. First-round
> answers are folded into the rules; no open questions.

## Story

Every selectable list in Sqyre (macro list, Data Editor entities / programs /
overlay buttons, Settings sections, picker lists, command
palette, add-action, variables, run prompt, action logs, coordinate lists) is
built from one `sqyre_ui::layout::ListView` constructor, so filtering, grouping,
selection, keyboard navigation, scroll-into-view, row chrome, context menus and
empty states look and behave the same everywhere. The same constructor renders
grouped trees (tag folders, program groups).

## Rules (proposed)

- **Built on `egui_ltreeview`.** `ListView` is a Sqyre wrapper over
  `egui_ltreeview` (leaves, directories, keyboard, selection);
  callers never use `egui_ltreeview` directly.
- **One constructor.** A list is `ListView::new(id)` plus options, shown with
  `.show(ui, rows)`; it returns one `ListResponse` (clicked / activated / menu
  action / selection moved). Lists do not hand-roll `Button::selectable` rows,
  scroll-to-selected flags, or vacancy lines.
- **Rows are data.** Callers describe each row with a `ListRow`: label, optional
  leading icon or thumbnail, optional trailing text (hotkey, count), optional
  badge (error / warn), optional hover body, enabled flag. The list owns layout,
  elision, and the elided-label hover ([elided-tooltips.md](elided-tooltips.md)).
- **Two row sizes.** Compact text rows, and tall thumbnail rows (overlay buttons,
  icon variants, action-log images). A list picks one size; rows do not mix.
- **Filter + sort.** Optional built-in search field, always in the side panel's
  top bar (lists live in side panels; see popups rule). Fuzzy, case-insensitive match on label plus caller
  keywords; default order is display-name, case-insensitive
  ([list-search-sort.md](list-search-sort.md)). Callers may supply a custom order
  (ranked command palette, chronological action logs).
- **Groups are built in.** Rows may carry a group path (`"tag/sub"`, program
  name). Groups render as collapsible headers with counts and optional icons;
  nested paths nest. Expand/collapse-all acts on groups visible under the active
  filter. A filter hides empty groups and auto-expands groups with matches
  (without changing the user's own open / closed state). A group whose path
  matches the filter shows all its rows. A list may declare groups that show
  while empty (Data Editor programs with nothing yet).
- **Selectable group headers.** A list may make headers selectable (Data Editor
  program headers select the program); the chevron still opens / closes. Open / closed state
  lasts for the session only; it is not saved to settings.
- **Catch-all group.** A list may collect rows without a group under a trailing
  named group (macro list: "Untagged").
- **One selection model.** The caller owns a single selected key. Lists are
  single-select; the selected key anchors keys and scrolls into view once when
  it changes from outside the list (keyboard, command, navigation) — never on
  every frame.
- **Keyboard.** ↑/↓ move selection, wrapping from the last row to the first and
  back; Enter activates, Esc clears the search, then leaves the list
  ([keyboard-focus.md](keyboard-focus.md)). Same keys and the same wrap in every list
  that has keyboard focus and in every suggestion dropdown (`{var}` / `@` token
  autocomplete, YAML builder, tag chips).
- **Context menu.** Optional per-row menu built from caller items; destructive
  items use the shared danger styling and confirm flow
  ([destructive-confirm.md](destructive-confirm.md)).
- **Empty states.** "None yet" vs "no match for …" copy via `list_vacancy`, with
  the caller's noun.
- **Separators** between rows are a list option, not per-caller code. Every
  separator between list rows paints at 25% opacity (`LIST_SEPARATOR_ALPHA`).
  `Test: crates/sqyre-ui/src/layout/list_view.rs::row_separators_paint_at_25_percent_opacity`
  `Test: crates/sqyre-ui/src/layout/separators.rs::list_item_separator_paints_accent_at_25_percent`
- **Ordered lists.** The command palette (ranked) and action logs (chronological,
  growing while a macro runs, thumbnail rows) are `ListView`s with a caller order.
  Log entries are rows (thumbnail, click opens the zoom view, sections are
  groups); the item-card gallery stays a responsive grid.
- **The action tree stays on `egui_ltreeview`** with its own chrome (pills, run
  highlight, swipe), Else folders, multi-select, drag-and-drop and drop rules
  (`sqyre_ui::tree`). `ListView` has no multi-select, drag or group header
  menus until a list needs them.
- **No list popups.** Pickers (macro / window / point / search area / items /
  cells) paint in the visible page's right panel; see [app-shell.md](app-shell.md).
  Add Action is one of them: a `ListView` of actions grouped by category in
  picker order.
  `Test: crates/sqyre-ui/src/add_action.rs::actions_are_list_rows_grouped_by_category`

## Examples (proposed)

- the one where the list is filtered → empty groups are hidden and rows match on
  label or keywords
  `Test: crates/sqyre-ui/src/layout/list_view.rs::filter_hides_empty_groups_and_matches_keywords`
- the one where ↑ / ↓ / Enter are pressed while the panel search has focus →
  selection moves in painted order and Enter activates
  `Test: crates/sqyre-ui/src/layout/list_view.rs::arrow_down_moves_selection_in_painted_order`
- the one where ↓ is pressed on the last row (or ↑ on the first) → selection
  wraps to the other end
  `Test: crates/sqyre-ui/src/layout/list_nav.rs::step_index_wraps_and_enters_from_either_end`
- the one where ↓ is pressed on the last suggestion of an autocomplete popup →
  the first suggestion is highlighted
  `Test: crates/sqyre-ui/src/widgets/autocomplete.rs::step_selection_wraps_and_clamps_stale_index`
- the one where ↓ walks past the last tag suggestion → the first fills the draft,
  and ↑ wraps back to the last
  `Test: crates/sqyre-ui/src/widgets/tags.rs::arrow_highlight_fills_draft_without_collapsing_list`
- the one where collapse-all runs → rows inside closed groups are skipped by keys
  `Test: crates/sqyre-ui/src/layout/list_view.rs::collapse_all_closes_groups_and_hides_rows_from_keys`

- the one where the macro list is filtered by "bo" → only matching macros show,
  tag folders without matches are hidden, folders with matches are open
- the one where expand-all runs while a filter is active → only the filtered
  groups expand
- the one where a long macro name is elided → hovering shows the full name and
  the hotkey
- the one where a macro fails validation → the row shows an error badge and the
  hover adds "Validation: …"
- the one where a Data Editor point row is clicked → that point is selected
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::clicking_a_point_row_selects_it`
- the one where All programs scope is on → points sit under an open program
  header, and clicking the header selects the program
  `Test: crates/sqyre-ui/src/data_editor/lists.rs::all_programs_scope_groups_points_under_a_selectable_program_header`
- the one where a program name is typed → that program's rows all show
  `Test: crates/sqyre-ui/src/layout/list_view.rs::group_name_match_reveals_all_its_rows`
- the one where the selection sits in a closed group and scroll is requested →
  the group opens
  `Test: crates/sqyre-ui/src/layout/list_view.rs::scroll_to_selected_opens_the_rows_group`
- the one where ↓ is pressed in the Data Editor entity list → the next entity is
  selected and scrolled into view
- the one where the Settings section list is filtered to nothing → it shows the
  "no match" vacancy line, not a blank panel
  `Test: crates/sqyre-ui/src/layout/list_view.rs::filtered_to_nothing_reports_no_visible_rows`
- the one where a point is clicked in the point picker → `program␟key` is picked
  `Test: crates/sqyre-ui/src/pickers/coord_list.rs::clicking_a_point_picks_program_and_key`
- the one where a Data Editor program row is clicked → that program is selected
  and the entity selection clears
  `Test: crates/sqyre-ui/src/data_editor/programs_panel.rs::clicking_a_program_selects_it_and_clears_the_entity`
- the one where Delete is chosen from an entity row menu → the shared destructive
  confirm opens
- the one where the same entity appears under two groups (multi-tag macro) → each
  copy has its own row id and menu, and ↓ skips the copy
  `Test: crates/sqyre-ui/src/layout/list_view.rs::repeated_key_paints_once_per_group_and_keys_skip_the_copy`
  `Test: crates/sqyre-ui/src/macro_page/list.rs::multi_tag_appears_under_each_leaf`
- the one where a macro tag header's key toggle is clicked → the tag joins the
  hotkey filter
  `Test: crates/sqyre-ui/src/macro_page/list.rs::tag_hotkey_toggle_reports_a_click`

## Questions

### Resolved (first round)

- Row height → two sizes (compact text, thumbnail).
- Multi-select → single only; the action tree keeps its own multi-select.
- Group open / closed persistence → session only.
- Drag → not in `ListView`; the action tree keeps its own drag-and-drop.
- Command palette → `ListView`.
- Action logs → `ListView`.
- Group header menus → removed while no list used them (2026-12-06); add back with the first caller.
- Search placement → side panel top bar; popups are deprecated into the right
  side panel.
- Foundation → `ListView` wraps `egui_ltreeview`; the action tree stays on
  `egui_ltreeview` directly.

## Out of scope

- Grids (item / icon pickers, overlay icon grid, mask item previews)
- Field dropdowns that share a text field's focus (tag suggestions, var-ref
  autocomplete, searchable combos)
- Page / panel layout (see [app-shell.md](app-shell.md))

## Inventory (implementation note, not acceptance criteria)

Lists to migrate and what each hand-rolls today:

| List | Search | Groups | Badge | Menu | Thumbs | Scroll-to |
|------|--------|--------|-------|------|--------|-----------|
| ~~Macro list~~ — on `ListView` | | | | | | |
| ~~Data Editor entities / programs / overlay buttons~~ — on `ListView` (Items / Match Check stay grids) | | | | | | |
| ~~Settings sections~~ — on `ListView` | | | | | | |
| ~~Data Editor tab nav~~ — now icon tabs in the left bottom bar ([app-shell.md](app-shell.md)) | | | | | | |
| ~~Picker lists (macro, window, point / search area)~~ — on `ListView` (Items picker stays a grid) | | | | | | |
| ~~Command palette~~ — on `ListView` | | | | | | |
| ~~Add action~~ — on `ListView` (category groups) | | | | | | |
| ~~Variables panel~~ — on `ListView` | | | | | | |
| ~~Run prompt~~ — on `ListView` | | | | | | |
| ~~Hotkey chooser~~ — on `ListView` | | | | | | |
| ~~Action logs entries~~ — on `ListView` (item cards stay a grid) | | | | | | |
| Mask item previews (`data_editor/forms/coords.rs`) — icon grid (out of scope) | | | | | | |

Shared pieces that exist and would be absorbed: `layout::list_selectable_row`,
`layout::row_min_size`, `pickers::nav_list::paint_nav_rows`, `widgets::list_vacancy`,
`widgets::search_field`, `widgets::response_context_menu` /
`rect_danger_menu`, `macro_page::meta::cmp_display_name`.
