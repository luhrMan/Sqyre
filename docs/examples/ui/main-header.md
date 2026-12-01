# Main window header stacks in two bands

## Story

The top bar keeps brand + name on the first band and chrome + tags on the second, without absolute tag-plane packing.

## Rules

- Left column is brand over Data Editor / Settings (ordinary vertical stack).
- Brand hit matches `pair_row_height` (name/tag pair frames); glyph is inset by `SPACE_2` for hover pad.
- Mid column is macro name over tags (wraps on narrow widths).
- Right column is window chrome over the macro-list toggle.
- Top content inset is `SPACE_2` so name/tag fields are not flush with the panel edge.
- Inter-band gap in the side columns is `SPACE_2` (dense — not the default element gap).
- No one-frame height ratchet or absolute `tag_plane_y` placement.

## Examples

- the one where the header paints → Data Editor sits under the name band; the list toggle shares that second band  
  `Test: crates/sqyre-app/src/ui_toolbar.rs::header_stacks_chrome_under_brand`
- the one where the brand button paints → hit size matches `pair_row_height`  
  `Test: crates/sqyre-app/src/ui_toolbar.rs::brand_button_matches_pair_row_height`
- the one where a name/tag pair paints → `pair_row_height` matches the framed row  
  `Test: crates/sqyre-app/src/widgets/pair.rs::pair_row_height_matches_painted_pair`
- the one where the full app top bar paints → Data Editor / Settings / list toggle share the second band under the brand  
  `Test: crates/sqyre-app/tests/ui_interaction.rs::top_bar_chrome_row_under_brand`
- the one where the selected macro has no tags → the second band (and bar height) stays put  
  `Test: crates/sqyre-app/tests/ui_interaction.rs::top_bar_chrome_keeps_second_band_without_tags`
- the one where the window is narrow → the macro name stays readable and tags wrap under it  
  `Test: crates/sqyre-app/src/ui_toolbar.rs::narrow_header_shows_the_macro_name`
- the one where the macro fails validation → the error icon sits left of the Name field  
  `Test: crates/sqyre-app/src/ui_toolbar.rs::validation_icon_sits_left_of_name`

## Questions

_(none)_

## Out of scope

- Footer delay / hotkey chrome ([tooltip-ratchet.md](tooltip-ratchet.md))
- Brand / theme redesigns
