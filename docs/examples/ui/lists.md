# Lists: one list for every list

## Story

Every list in Sqyre, flat or grouped, is the one list, and every grouped list and the action tree are one tree view, so ordering, filtering, grouping, selection, keys, row menus and empty states behave the same everywhere.

## Rules

### Rows

- A row shows a label and, optionally, a leading icon or thumbnail, trailing text (a hotkey, a count), a problem badge and a tooltip. A label that does not fit is cut short ([surfaces.md](surfaces.md)).
- A row may have a row menu of its commands ([commands.md](commands.md)); a destructive one asks first ([surfaces.md](surfaces.md)).
- **Disable.** Wherever a row can be disabled (list rows, atlas members, actions), Disable keeps it in place, shows it disabled, and skips it wherever it would be used; its menu entry becomes **Enable**, which puts it back.
- A row may be tinted by what it is (Image Search targets: included items in the run-start tint, excluded in the run-stop tint).

### Order

- A list of named things lists them by name, A–Z by default or Z–A, chosen in its search row and saved per list. Names compare as names do ([entities.md](entities.md#names)), so two rows never tie.
- Reversing a list reverses its groups too; a trailing group (the macro list's Untagged) stays at the end, and the selected row stays selected and in view.
- A list with its own order keeps it and offers no sort: action logs (in log order), Add Action, Image Search targets (in search order), runtime variables, the window picker and the hotkey chooser.

### Filter

- A list that can grow past a screenful has one search row at its top: magnifier, field, clear, and the list's actions (sort, expand or collapse all, refresh) after it. The row is always there.
- A filter matches its query, trimmed, as a case-folding subsequence of each row's label and keywords (names, tags). The command palette is filtered the same way, and lists its matches A–Z.
- A filter opens the groups and the collapsed Advanced group that hold a match, hides groups left with nothing, and shows every row of a group whose title matches.
- An empty list says what it would hold ("No macros yet"); a filter that matches nothing says so ("No match for …").

### Groups

- Rows may sit in groups by path (`Farm/Wheat`, a program), nested as the path nests, each group header showing its count. Open and closed groups last for the session; they are not saved.
- A list may gather rows that have no group into a trailing named group (the macro list's Untagged).

### Selection and keys

- A list has one selected row. A selection made from outside the list (a command, the palette, navigation) scrolls it into view once.
- ↑ / ↓ move the selection in the order shown, wrapping from the last row to the first and back and skipping rows in closed groups; Enter opens the selected row. Every suggestion list (variable autocomplete, builder `@` completion, tag suggestions) wraps the same way.

## Out of scope

- The action tree's own rules: Else branches and where actions may go (see [action-tree.md](action-tree.md))
- Which settings a settings search finds (see [settings-preferences.md](settings-preferences.md))
