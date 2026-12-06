# One list constructor builds every selectable list

> **Status: draft for review.** Rules and examples below are proposals. Examples
> marked *(proposed)* get a `Test:` citation when the behavior lands. First-round
> answers are folded into the rules; the remaining **Question** blocks
> implementation.

## Story

Every selectable list in Sqyre (macro list, Data Editor entities / programs /
overlay buttons, Settings sections, Data Editor tabs, picker modals, command
palette, add-action, variables, run prompt, action logs, coordinate lists) is
built from one `sqyre_ui::layout::ListView` constructor, so filtering, grouping,
selection, keyboard navigation, scroll-into-view, row chrome, context menus,
drag-and-drop and empty states look and behave the same everywhere. The same
constructor renders trees (the macro action tree, tag folders, program groups),
so lists and trees share one implementation.

## Rules (proposed)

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
  filter. A filter hides empty groups and auto-expands groups with matches.
  Collapse state persists per list id.
- **Group headers have menus.** A group header may carry its own context menu
  (e.g. "Rename tag" on a macro tag folder, "Delete program" on a Data Editor
  program group).
- **Shared drag-and-drop.** A list may allow dragging rows to reorder and to drop
  into a group; the list reports a move (row, target group, position) and the
  caller applies it. The action tree's drag rules
  ([action-row-drag.md](action-row-drag.md), [action-tree-drop.md](action-tree-drop.md))
  run on the same mechanism.
- **One selection model.** Single selection by key, everywhere (no
  multi-select); the selected row scrolls into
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
- **Ordered lists.** The command palette (ranked) and action logs (chronological,
  growing while a macro runs, thumbnail rows) are `ListView`s with a caller order.
- **No list popups.** Picker modals and popup lists (add-action, macro / point /
  item pickers) move into the right side panel; see [app-shell.md](app-shell.md).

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

- **Foundation (recommended: build on `egui_ltreeview`).** The action tree already
  uses `egui_ltreeview` 0.9, which provides leaves + collapsible directories,
  per-node height, custom row content (`label_ui`), directory context menus,
  drag-and-drop with drop positions, single selection, and keyboard navigation.
  Proposal: `ListView` is a thin Sqyre wrapper over it (adding filter, sort,
  vacancy, elision hover, badges, scroll-to-selected, theme tokens), and the
  action tree moves onto the same wrapper. Alternative: a hand-written list with
  our own drag code. Agree with building on `egui_ltreeview`?

### Resolved (first round)

- Row height → two sizes (compact text, thumbnail).
- Multi-select → single selection only.
- Drag → shared drag-and-drop; lists and trees share one implementation.
- Command palette → `ListView`.
- Action logs → `ListView`.
- Group header menus → yes.
- Search placement → side panel top bar; popups are deprecated into the right
  side panel.

## Out of scope

- Multi-selection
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
