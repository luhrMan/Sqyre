# Spacing and sizes come from the theme scales

## Story

Every pad, gap, margin and fixed size in Sqyre is a step of one of two theme scales, one for spacing and one for sizes, so the same kind of thing is spaced and sized the same on every surface. Strokes and corner radii already work this way. Sizes that follow content or the viewport are computed by layout helpers from those scales (see [surface-sizing.md](surface-sizing.md)).

## Rules

- **One spacing scale.** Every pad, gap and margin is a step of one named spacing scale in the theme. The theme installs egui's `Spacing` (item spacing, button padding, window and menu margins, indent, scroll bar spacing) from that scale once, so plain egui widgets already follow it.
- **Roles name steps.** Spacing other than the installed default is a named role (pill padding, thumbnail gap, card padding, pointer gap) whose value is a step of the scale. A new role gets a test.
- **No spacing at the call site.** No surface writes a pad, gap or margin as a number or changes the installed spacing. Layout helpers apply roles.
- **One size scale.** Every fixed size in points (icon and thumbnail sides, control widths, dialog and floater minimums, pane widths and caps) is a step of one named size scale in the theme, beside the `STROKE_*` and `RADIUS_*` scales (`FLOATER_MIN_*` today). Two surfaces that show the same kind of thing use the same step. A new size is a new step, named by its role.
- **Computed sizes come from layout.** A size that depends on content, egui's style or the viewport (row heights, button-row reserves, a pane's share of the window) is computed by a layout helper from those inputs and the scales, never restated as a number.
- **Tuning is not on a scale.** A number that tunes behavior rather than placing things (loupe zoom, flip hysteresis, gesture thresholds) is not a size or spacing; it stays a named constant beside the behavior it tunes.
- **Pills are one role.** Summary pills, tag chips, `+N` markers, filter groups and canvas label chips share one radius and padding; only a variable chip nested inside a pill is smaller.

## Examples

- the one where a list row paints → it keeps the installed `item_spacing` / `button_padding` unchanged and fills the available width  
  `Test: crates/sqyre-ui/src/layout/list_row.rs::list_selectable_row_uses_egui_spacing_and_full_width`
- the one where a separator paints → it does not mutate `item_spacing`  
  `Test: crates/sqyre-ui/src/layout/separators.rs::separators_do_not_mutate_spacing`
- the one where a floating strip paints → it uses the installed window margin and no outer border  
  `Test: crates/sqyre-ui/src/layout/shell.rs::float_bottom_right_has_no_outer_border`
- the one where pills of every kind paint → they share `PILL_RADIUS` (`RADIUS_MD`) and `PILL_PAD` (4×2)  
  `Test: crates/sqyre-ui/src/widgets/pill.rs::every_pill_uses_the_shared_radius_and_padding`
- the one where the action tip, the Android screen-pick loupe, or the recording coords HUD defines its chrome → min width, stroke and corner come from `FLOATER_MIN_COMPACT` and the theme `STROKE_*` / `RADIUS_*` scales  
  `Test: crates/sqyre-ui/src/action_tooltip/geom.rs::tip_geometry_uses_shared_tokens`  
  `Test: crates/sqyre-ui/src/screen_pick.rs::loupe_chrome_uses_theme_scales`  
  `Test: crates/sqyre-ui/src/record/hud.rs::hud_chrome_uses_shared_tokens`

## Out of scope

- Color tokens and `StrokeKind::Inside`
