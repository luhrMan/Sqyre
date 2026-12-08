# Layout spacing uses egui defaults

## Story

Spacing is egui's defaults. There is no app-wide spacing token scale, density preset, or shared spacing helper; spacing comes back one role at a time, named at the call site with a reason and a test.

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
- separators do not mutate `item_spacing`
  `Test: crates/sqyre-ui/src/layout/separators.rs::separators_do_not_mutate_spacing`
- floating strips use egui `window_margin` and no outer border
  `Test: crates/sqyre-ui/src/layout/shell.rs::float_bottom_right_has_no_outer_border`
- pills are one role: summary pills, tag chips, `+N` markers, filter groups and
  canvas label chips share `PILL_RADIUS` (`RADIUS_MD`) and `PILL_PAD` (4×2);
  only a variable chip nested inside a pill is smaller
  `Test: crates/sqyre-ui/src/widgets/pill.rs::every_pill_uses_the_shared_radius_and_padding`

## Out of scope

- Color / stroke tokens and `StrokeKind::Inside` (unchanged)

## Implementation note (not acceptance criteria)

Removed and not to come back as shared helpers: `SPACE_*`, `DENSE_GAP`, `NEST_INDENT`, `CHIP_PAD_*`, `LIST_ROW_HEIGHT`, `RECT_PAD`, `SCROLL_HOST_TRAILING`, `PANEL_SPLITTER_W`, `WINDOW_RESIZE_*`, `UiDensity` / `DensityGaps` / `auto_compact_density`, `apply_spacing`, `with_dense_spacing`, `with_item_spacing`, `chip_inner_margin`, `chrome_inner_margin*`, and `apply`-time `Spacing` overrides.
