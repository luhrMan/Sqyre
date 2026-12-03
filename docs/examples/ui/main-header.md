# Main window header keeps macro identity separate from shell navigation

## Story

The shared top bar holds brand, macro name/tags, and window chrome. Primary navigation and entity-panel controls live in the app shell slots instead of adding more header bands.

## Rules

- Left content is the brand; Data Editor and Settings navigation belongs to the shell left panel.
- Brand hit matches `pair_row_height` (name/tag pair frames); glyph is inset by `SPACE_2` for hover pad.
- Middle content is macro name over tags (wraps on narrow widths).
- Right content is window chrome; the Macro list toggle belongs on the macro-tree toolbar.
- Top content inset is `SPACE_2` so name/tag fields are not flush with the panel edge.
- No one-frame height ratchet or absolute `tag_plane_y` placement.

## Examples

- the one where the top bar paints → macro identity remains and shell navigation glyphs stay out
  `Test: crates/sqyre-app/src/ui_toolbar.rs::header_excludes_shell_navigation`
- the one where the brand button paints → hit size matches `pair_row_height`
  `Test: crates/sqyre-app/src/ui_toolbar.rs::brand_button_matches_pair_row_height`
- the one where a name/tag pair paints → `pair_row_height` matches the framed row
  `Test: crates/sqyre-app/src/widgets/pair.rs::pair_row_height_matches_painted_pair`
- the one where Main shell controls are used → left navigation opens Data Editor / Settings and the tree-toolbar Macro control toggles the right panel
  `Test: crates/sqyre-app/tests/ui_interaction.rs::shell_navigation_and_macro_list_controls`
- the one where the window is narrow → the macro name stays readable and tags wrap under it
  `Test: crates/sqyre-app/src/ui_toolbar.rs::narrow_header_shows_the_macro_name`
- the one where the macro fails validation → the error icon sits left of the Name field
  `Test: crates/sqyre-app/src/ui_toolbar.rs::validation_icon_sits_left_of_name`

## Questions

_(none)_

## Out of scope

- Footer delay / hotkey chrome ([tooltip-ratchet.md](tooltip-ratchet.md))
- Shell slot ownership ([app-shell.md](app-shell.md))
- Brand / theme redesigns
