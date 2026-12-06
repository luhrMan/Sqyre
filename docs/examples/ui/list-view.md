# One list constructor builds every selectable list

> **Status: draft for review.** Rules and examples below are proposals. Examples
> marked *(proposed)* get a `Test:` citation when the behavior lands; resolve the
> **Questions** before implementation starts.

## Story

Every selectable list in Sqyre (macro list, Data Editor entities / programs /
overlay buttons, Settings sections, Data Editor tabs, picker modals, command
palette, add-action, variables, run prompt, action logs, coordinate lists) is
built from one `sqyre_ui::layout::ListView` constructor, so filtering, grouping,
selection, keyboard navigation, scroll-into-view, row chrome, context menus and
empty states look and behave the same everywhere.

## Rules (proposed)

- **One constructor.** A list is `ListView::new(id)` plus options, shown with
  `.show(ui, rows)`; it returns one `ListResponse` (clicked / activated / menu
  action / selection moved). Lists do not hand-roll `Button::selectable` rows,
  scroll-to-selected flags, or vacancy lines.
- **Rows are data.** Callers describe each row with a `ListRow`: label, optional
  leading icon or thumbnail, optional trailing text (hotkey, count), optional
  badge (error / warn), optional hover body, enabled flag. The list owns layout,
  elision, and the elided-label hover ([elided-tooltips.md](elided-tooltips.md)).
- **Filter + sort.** Optional built-in search field (panel top bar when the list
  lives in a side panel). Fuzzy, case-insensitive match on label plus caller
  keywords; default order is display-name, case-insensitive
  ([list-search-sort.md](list-search-sort.md)). Callers may supply a custom order
  (ranked command palette, chronological action logs).
- **Groups are built in.** Rows may carry a group path (`"tag/sub"`, program
  name). Groups render as collapsible headers with counts and optional icons;
  nested paths nest. Expand/collapse-all acts on groups visible under the active
  filter. A filter hides empty groups and auto-expands groups with matches.
  Collapse state persists per list id.
- **One selection model.** Single selection by key; the selected row scrolls into
  view once when selection changes from outside the list (keyboard, command,
  navigation) — never on every frame.
- **Keyboard.** ↑/↓ move selection, Enter activates, Esc clears the search, then
  leaves the list ([focus-layers.md](focus-layers.md)). Same keys in every list
  that has keyboard focus.
- **Context menu.** Optional per-row menu built from caller items; destructive
  items use the shared danger styling and confirm flow
  ([destructive-confirm.md](destructive-confirm.md)).
- **Empty states.** "None yet" vs "no match for …" copy via `list_vacancy`, with
  the caller's noun.
- **Separators** between rows are a list option, not per-caller code.

## Examples (proposed)

- the one where the macro list is filtered by "bo" → only matching macros show,
  tag folders without matches are hidden, folders with matches are open
- the one where expand-all runs while a filter is active → only the filtered
  groups expand
- the one where a long macro name is elided → hovering shows the full name and
  the hotkey
- the one where a macro fails validation → the row shows an error badge and the
  hover adds "Validation: …"
- the one where ↓ is pressed in the Data Editor entity list → the next entity is
  selected and scrolled into view
- the one where the Settings section list is filtered to nothing → it shows the
  "no match" vacancy line, not a blank panel
- the one where Delete is chosen from an entity row menu → the shared destructive
  confirm opens
- the one where the same entity appears under two groups (multi-tag macro) → each
  copy has its own row id and menu

## Questions

- **Row height / density.** One row height for all lists, or two sizes (compact
  text rows vs thumbnail rows for overlay buttons, icon variants, logs)?
- **Multi-select.** Does any list need multi-selection (bulk delete of entities or
  macros), or is single selection enough for now?
- **Drag reorder.** Should the shared list support drag-to-reorder or
  drag-into-group (e.g. dragging a macro onto a tag folder), or stays out of
  scope (the action tree keeps its own tree view)?
- **Command palette.** Is the palette a `ListView` (ranked order, no groups), or
  does it stay a separate widget because of its mixed command / macro rows?
- **Action logs.** Logs are chronological with image thumbnails and grow while a
  macro runs — in scope for `ListView`, or a separate log view?
- **Group header actions.** Do group headers get their own context menu (e.g.
  "Delete program" on a Data Editor program group, "Rename tag" on a macro tag
  folder)?
- **Search placement.** Always in the side panel's top bar, or may a list put its
  search inline (picker modals, add-action popup)?

## Out of scope

- The macro action tree (`egui_ltreeview`; see [action-row-drag.md](action-row-drag.md),
  [action-tree-drop.md](action-tree-drop.md))
- Grids (item / icon pickers, overlay icon grid)
- Page / panel layout (see [app-shell.md](app-shell.md))

## Inventory (implementation note, not acceptance criteria)

Lists to migrate and what each hand-rolls today:

| List | Search | Groups | Badge | Menu | Thumbs | Scroll-to |
|------|--------|--------|-------|------|--------|-----------|
| Macro list (`sqyre-app/src/ui_macro_list.rs`) | ✓ | tag folders | validation | Duplicate / Delete | program icons on folders | `RowNav` |
| Data Editor entities / programs / overlay buttons (`sqyre-ui/src/data_editor/lists.rs`) | ✓ (toolbar) | program groups | — | Delete | overlay faces, previews on hover | `Cell` flags |
| Settings sections (`sqyre-ui/src/settings/mod.rs`) | ✓ | — | missing permission | — | — | — |
| Data Editor tab nav (`sqyre-ui/src/data_editor/mod.rs`) | — | sections | — | — | — | — |
| Picker modals (`sqyre-ui/src/pickers/{modal,nav_list,coord_list}.rs`) | ✓ | programs | — | — | — | `maybe_scroll_to` |
| Command palette (`sqyre-app/src/command_palette.rs`) | ✓ | — | — | — | icons | ✓ |
| Add action (`sqyre-ui/src/add_action.rs`) | ✓ | — | — | — | — | — |
| Variables panel (`sqyre-ui/src/variables_panel.rs`) | ✓ | — | — | ✓ | — | — |
| Run prompt (`sqyre-ui/src/run_prompt.rs`) | ✓ | — | — | — | — | — |
| Action logs (`sqyre-ui/src/action_logs_ui/mod.rs`) | ✓ | — | — | — | images | ✓ |
| Coordinate lists (`sqyre-ui/src/data_editor/forms/coords.rs`) | — | — | — | — | previews | — |

Shared pieces that exist and would be absorbed: `layout::list_selectable_row`,
`layout::row_min_size`, `pickers::nav_list::paint_nav_rows`, `widgets::list_vacancy`,
`widgets::search_field`, `widgets::response_context_menu` /
`response_danger_menu`, `macro_meta::cmp_display_name`.
