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

_(none — spacing is egui defaults; re-introduce individually when needed)_

## Questions

_(none)_

## Out of scope

- Re-introducing individual spacing (afterward, per role).
