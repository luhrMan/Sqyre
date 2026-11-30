# Scrollbars sit near the fill edge

## Story

A floating scrollbar sits on the scroll viewport edge. That edge is inset by a tiny trailing pad on the bar axis — enough for tips and hit targets — not by reclaiming into larger chrome padding.

## Rules

- Scroll-host chrome (menus, popups, combo lists, side panels, window/dialog bodies that scroll) uses `inner_margin.top/right/bottom = SCROLL_HOST_TRAILING` (`SPACE_2`, 2px) so top and bottom stay even and bars stay near the fill edge. Left keeps density content pad.
- Every app scroll goes through a shared helper (`scroll_vertical` / `dialog_scroll` / `show_dialog_scroll` / `show_overflow` / `show_combo_ui` / searchable combo). No raw `ComboBox::show_ui` and no ad-hoc `ScrollArea` for product UI.
- Do not reclaim: no stack walk, viewport expand, clip growth, or hug claim to undo padding.
- The bar never paints past the fill edge (`bar_max <= fill_edge`). Target: trailing pad + one stroke inside the outer border when the scroll owns that edge.
- Floating bars overlay the viewport; interactive chrome on the trailing edge uses `visible_content_width` (or equivalent) so controls are not under the bar.
- A narrower column inside a padded frame keeps its own edge; only the scroll host’s trailing margin is the small bar-axis pad.
- Split panes: the left (list) pane stops `SCROLL_HOST_TRAILING` before the separator stroke; `PANE_PAD` remains a leading inset on the right pane (non-bar side).

## Examples

- the one where scroll-host chrome pads a framed host at any density → top and bottom both equal `SCROLL_HOST_TRAILING` (even vertical pad)  
  `Test: crates/sqyre-app/src/theme/visuals.rs::chrome_inner_margin_tracks_density_with_trailing_pad`
- the one where a framed scroll is the frame body at several UI scales → the scrollbar stays trailing-pad + one stroke inside the border  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::framed_scrollbar_stays_on_the_stroke_across_ui_scales`
- the one where a column inside a frame is narrower than the frame → the scrollbar stays on the column, not the frame edge  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::column_bound_scroll_does_not_expand_past_a_gap`
- the one where an overflow strip shares a short frame with other content at several UI scales → its buttons are not painted outside the window  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::overflow_strip_stays_inside_the_frame_across_ui_scales`
- the one where an overflow strip fills the frame width at several UI scales → its scrollbar sits trailing-pad + one stroke inside the border  
  `Test: crates/sqyre-app/src/widgets/scroll.rs::overflow_scrollbar_sits_on_the_frame_edge`
- the one where a combo popup list overflows → the scrollbar sits near the stroke and never past it  
  `Test: crates/sqyre-app/src/widgets/fields.rs::combo_popup_scrollbar_stays_on_the_stroke`
- the one where a searchable program-selector popup overflows → the scrollbar stays inside the popup stroke  
  `Test: crates/sqyre-app/src/widgets/fields.rs::searchable_combo_popup_scrollbar_stays_on_the_stroke`
- the one where the macro-list side panel overflows → the scrollbar sits near the panel fill edge and tag hotkey chrome stays clear of it  
  `Test: crates/sqyre-app/src/ui_macro_list.rs::list_scrollbar_stays_on_panel_fill_edge`
- the one where a split left list scrolls → the scrollbar sits `SCROLL_HOST_TRAILING` before the separator stroke  
  `Test: crates/sqyre-app/src/widgets/sections.rs::split_left_pane_reaches_separator_stroke`

## Questions

_(none)_

## Out of scope

- Hover tip width ratchet (see [tooltip-ratchet.md](tooltip-ratchet.md))
- Dialogs that grow every frame (see [dialog-layout.md](dialog-layout.md))
- View tip pin / dismiss (see [action-view-tip.md](action-view-tip.md))
