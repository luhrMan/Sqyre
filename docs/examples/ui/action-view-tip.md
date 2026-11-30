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
- Primary **press** on another action while pinned dismisses the pinned tip (does not pin the other action).
- Esc dismisses a view tip (follow or pinned).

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
- the one where Esc dismisses a pinned view tip  
  `Test: crates/sqyre-app/src/action_tooltip/mod.rs::escape_dismisses_view_and_edit`

## Questions

_(none — confirmed: press-to-dismiss, drag while pinned, other-action press dismisses, stuck tip exclusive, freeze placement)_

## Out of scope

- Lock / multi-tip persistence
- Add Action defaults preview tip stick (separate surface)
- Edit tip pin / Save-Cancel (existing edit window)
- Hover tip width ratchet / hug (see [tooltip-ratchet.md](tooltip-ratchet.md))
