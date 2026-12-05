# Action view tip: hover follow, click to stick

## Story

Hover an action to read its view tip; click the action to pin that tip on screen until you dismiss it.

## Rules

- Hover opens a follow-cursor view tip for the hovered action.
- Primary click (release) on an action pins the current view tip at its on-screen location (frozen pointer placement).
- While pinned, that tip is the only action view tip — hover on other actions does not replace or add a tip.
- Leaving the row does not dismiss a pinned tip.
- A pinned tip can be dragged to a new screen position.
- Primary **press** outside the pinned tip dismisses it (not the release; not the opening pin frame).
- Secondary (right-click) **press** also dismisses a pinned tip, inside or outside (not the release; not the opening pin frame).
- Primary **press** on another action while pinned dismisses the pinned tip (does not pin the other action).
- Esc dismisses a view tip (follow or pinned).
- A view tip that scrolls keeps its scrollbar on the tip's edge at every UI scale. The bar does not sit in the frame padding, and it does not cross the stroke. Placement is the frame edge in [spacing-roles.md](spacing-roles.md).

## Examples

- the one where a primary click pins the follow tip at the pointer used for placement  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::primary_click_pins_view_at_pointer`
- the one where the pointer leaves all rows while pinned → tip stays  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_survives_hover_leave`
- the one where another action is hovered while pinned → tip action id unchanged  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_ignores_hover_on_other_action`
- the one where another action is primary-pressed while pinned → tip dismisses  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::click_other_action_dismisses_pinned`
- the one where the user drags a pinned tip → tip moves and stays pinned  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_drag_moves_tip`
- the one where a later press outside the pinned tip dismisses it (release alone does not)  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_click_outside_dismisses`
- the one where a later right-click press dismisses the pinned tip outside it (release alone does not; not the opening pin frame)  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_right_click_dismisses`
- the one where a right-click press inside the pinned tip dismisses it  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::pinned_view_right_click_inside_dismisses`
- the one where Esc dismisses a pinned view tip  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::escape_dismisses_view_and_edit`
- the one where the view tip scrolls at several UI scales → the scrollbar stays on the tip edge (one stroke inside the border)  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::framed_scrollbar_stays_on_the_stroke_across_ui_scales`
- the one where tip geometry constants are defined → min width and pointer gaps come from shared floater / `SPACE_*` tokens  
  `Test: crates/sqyre-app/src/action_tooltip/geom.rs::tip_geometry_uses_shared_tokens`

## Questions

_(none — confirmed: press-to-dismiss, drag while pinned, other-action press dismisses, stuck tip exclusive, freeze placement)_

## Out of scope

- Lock / multi-tip persistence
- Add Action defaults preview tip stick (separate surface)
- Edit tip pin / Save-Cancel (existing edit window)
- Hover tip width ratchet / hug (see [tooltip-ratchet.md](tooltip-ratchet.md))

## Implementation note (not acceptance criteria)

Tip geometry uses shared tokens: min width → `FLOATER_MIN_COMPACT[0]`; pointer gaps → `SPACE_*`; icon chrome → `SPACE_12 * 3`. `TIP_WRAP_W` stays a named prose cap (no matching floater). Follow/pin/drag behavior stays local to `action_tooltip`.
