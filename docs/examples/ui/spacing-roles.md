# Spacing is egui's; chrome sizes come from the theme

## Story

Spacing is egui's defaults. There is no app-wide spacing token scale, density preset, or shared spacing helper; spacing comes back one role at a time, named at the call site with a reason and a test. Chrome sizes that are not spacing (minimum widths, strokes, radii) come from the shared theme scales.

## Rules

- **Defaults.** Use plain egui widgets and egui's default `Spacing` / `Frame` / `Margin` / `scroll` / `Panel` / `PanelState`. Don't invent local pad / margin floats or shared spacing tokens.
- **One role at a time.** Spacing comes back per role, individually and explicitly, when a surface needs it.
- **Chrome from the theme.** Surface chrome (minimum widths, strokes, corner radii) comes from the shared theme scales (`FLOATER_MIN_*`, `STROKE_*`, `RADIUS_*`). Only a named constant that encodes one surface's own policy (a pointer gap, loupe zoom, flip hysteresis) stays local.
- **Pills are one role.** Summary pills, tag chips, `+N` markers, filter groups and canvas label chips share one radius and padding; only a variable chip nested inside a pill is smaller.

## Examples

- the one where an egui-default list row paints → it keeps `item_spacing` / `button_padding` unchanged and fills the available width  
  `Test: crates/sqyre-ui/src/layout/list_row.rs::list_selectable_row_uses_egui_spacing_and_full_width`
- the one where a separator paints → it does not mutate `item_spacing`  
  `Test: crates/sqyre-ui/src/layout/separators.rs::separators_do_not_mutate_spacing`
- the one where a floating strip paints → it uses egui `window_margin` and no outer border  
  `Test: crates/sqyre-ui/src/layout/shell.rs::float_bottom_right_has_no_outer_border`
- the one where pills of every kind paint → they share `PILL_RADIUS` (`RADIUS_MD`) and `PILL_PAD` (4×2)  
  `Test: crates/sqyre-ui/src/widgets/pill.rs::every_pill_uses_the_shared_radius_and_padding`
- the one where the action tip, the Android screen-pick loupe, or the recording coords HUD defines its chrome → min width, stroke and corner come from `FLOATER_MIN_COMPACT` and the theme `STROKE_*` / `RADIUS_*` scales; pointer gaps, loupe side / zoom and HUD flip hysteresis stay named local policy  
  `Test: crates/sqyre-ui/src/action_tooltip/geom.rs::tip_geometry_uses_shared_tokens`  
  `Test: crates/sqyre-ui/src/screen_pick.rs::loupe_chrome_uses_theme_scales`  
  `Test: crates/sqyre-ui/src/record/hud.rs::hud_chrome_uses_shared_tokens`

## Out of scope

- Color tokens and `StrokeKind::Inside`
