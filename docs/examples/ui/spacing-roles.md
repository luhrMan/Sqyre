# Layout spacing uses egui defaults

## Story

Baseline-defaults sweep: app spacing **tokens** (`SPACE_*`, `DENSE_GAP`, `NEST_INDENT`,
`CHIP_PAD_*`, `LIST_ROW_HEIGHT`, `RECT_PAD`, `SCROLL_HOST_TRAILING`,
`PANEL_SPLITTER_W`, `WINDOW_RESIZE_*`), density (`UiDensity`, `DensityGaps`,
`set_density`, `density`, `element_gap`, `section_gap`, `add_section_gap`,
`UiDensity` settings + `auto_compact_density`, `apply_spacing`, `sync_density`),
`chip_inner_margin`, `chrome_inner_margin*`, `apply_scroll_host_spacing`,
`scroll_style`, `with_dense_spacing`, `with_item_spacing`, `list_row_button_padding`,
`PanelState` spacing overrides, and `apply`-time `Spacing` overrides
(`item_spacing`, `button_padding`, `scroll`, `menu_margin`, `window_margin`,
`interact_size`, `resize_grab_radius_corner`) are **removed**.

Defaults fall back to **egui**. Re-introduce individual spacing **explicitly per
role** when needed (not a global token scale, density preset, or shared spacing
helper); name the role + value at the call site with a concrete reason and a test.

## Rules

- **Defaults.** Use plain egui widgets + egui default `Spacing` / `Frame` /
  `Margin` / `scroll` / `Panel` / `PanelState`. Don't invent local pad/margin
  floats or shared spacing tokens.
- **Re-introduce spacing per role when needed**, individually + explicitly afterward.
- **Keep non-spacing behavior.** Color/stroke tokens, `StrokeKind::Inside`,
  `PanelState` width persistence, scroll source, combo popups unaffected.

## Examples

- egui-default list rows keep `item_spacing` / `button_padding` unchanged and fill available width
  `Test: crates/sqyre-ui/src/layout/list_row.rs::list_selectable_row_uses_egui_spacing_and_full_width`
- list choice rows span the list; an option longer than the popup truncates instead of widening it
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::rows_span_the_list_and_long_text_does_not_widen_it`
- list choice rows announce their label and whether they are the current choice
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::row_announces_selected_state_and_label`
- separators do not mutate `item_spacing`
  `Test: crates/sqyre-ui/src/layout/separators.rs::separators_do_not_mutate_spacing`
- floating strips use egui `window_margin` and no outer border
  `Test: crates/sqyre-ui/src/layout/shell.rs::float_bottom_right_has_no_outer_border`
- pills are one role: summary pills, tag chips, `+N` markers, filter groups and
  canvas label chips share `PILL_RADIUS` (`RADIUS_MD`) and `PILL_PAD` (4×2);
  only a variable chip nested inside a pill is smaller
  `Test: crates/sqyre-ui/src/widgets/pill.rs::every_pill_uses_the_shared_radius_and_padding`

## Questions

_(none)_

## Out of scope

- Re-introducing individual spacing (afterward, per role).
