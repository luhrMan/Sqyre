# Layout spacing uses relationship roles

## Story

Product UI picks a spacing **role** (sibling, section, dense, chip, host, nest, pane) instead of inventing local pad/margin floats. Helpers and density own the numbers. Framed list rows, scrollbars, and selection strokes inherit the same tokens.

## Rules

### Roles

- Sibling controls in one band use density **`element_gap`** via global `item_spacing` — do not also `add_space` of that same size.
- Section / card / subsection breaks use **`add_section_gap`** only (total = density `section_gap`). Hairline list rules ([`list_item_separator`](../../../crates/sqyre-app/src/widgets/sections.rs)) and menu `Separator`s use a **0px** spacing slot — do not stack a `SPACE_2` band on top of widget pad; see [Framed list rows](#framed-list-rows).
- Dense clusters (icon packs, thumb strips, pill segments) use **`with_dense_spacing`** / [`SPACE_2`](../../../crates/sqyre-ui-theme/src/lib.rs) — not a local `2.0`.
- Intentional 6px dense gaps use [`DENSE_GAP`](../../../crates/sqyre-ui-theme/src/lib.rs) (`SPACE_4 + SPACE_2`).
- Chip / pill / pair inner chrome uses [`chip_inner_margin`](../../../crates/sqyre-ui-theme/src/lib.rs) ([`CHIP_PAD_X`](../../../crates/sqyre-ui-theme/src/lib.rs)×[`CHIP_PAD_Y`](../../../crates/sqyre-ui-theme/src/lib.rs)).
- Scroll / popup / dialog hosts use [`chrome_inner_margin`](../../../crates/sqyre-app/src/theme/visuals.rs) / scroll helpers (see [Scrollbars](#scrollbars)).
- Framed list selections use [`list_selectable_row`](../../../crates/sqyre-app/src/widgets/list_row.rs) (see [Framed list rows](#framed-list-rows)).
- Hierarchy indent uses [`NEST_INDENT`](../../../crates/sqyre-ui-theme/src/lib.rs) (`SPACE_12`); double nest is `NEST_INDENT * 2`.
- Screen-pick loupe chrome uses shared tokens — loupe stroke width matches `SPACE_2`.
- Product layout floats come only from `SPACE_*`, density gaps, or the roles above. Off-scale values are allowed only for paint/hit geometry (nested chip inset, panel size ranges, pan/capture pads) and stay named + commented.

### Framed list rows

- Outer inset of a framed list selection from its content lane is [`RECT_PAD`](../../../crates/sqyre-app/src/theme/visuals.rs) (2px, same as `SCROLL_HOST_TRAILING`, both `SPACE_2`) on left and right.
- The selection fill is vertically centered in its list row band; icon and text are left-justified (icon on the left), not horizontally centered in the fill.
- Inner `button_padding` is symmetric (`RECT_PAD`) so content has equal top/bottom room inside the fill.
- Top/bottom `RECT_PAD` are real layout `add_space` (not only centering in a taller `max_rect`); otherwise the unused bottom pad is skipped when the button is taller than `interact_size` and the fill sits closer to the separator below.
- Paint selectables through [`list_selectable_row`](../../../crates/sqyre-app/src/widgets/list_row.rs); do not stretch a bare `selectable_label` / `Button::selectable` to full available width in product lists.
- Between top-level list rows, [`list_item_separator`](../../../crates/sqyre-app/src/widgets/sections.rs) is a 1px hairline only (cancels layout `item_spacing` so it does not stack on row pad). Do not give the separator its own `SPACE_2` band. List hairlines add **no** pad of their own — room above and below the stroke comes from the flanking widgets' padding.

### Scrollbars

- A floating scrollbar sits on the scroll viewport edge. That edge is inset by a tiny trailing pad on the bar axis (`SCROLL_HOST_TRAILING`, `SPACE_2`, 2px) — enough for tips and hit targets — not by reclaiming into larger chrome padding.
- Scroll-host chrome (menus, popups, combo lists, side panels, window/dialog bodies that scroll) uses `inner_margin.top/right/bottom = SCROLL_HOST_TRAILING` so top and bottom stay even and bars stay near the fill edge. Left keeps density content pad.
- Every app scroll goes through a shared helper (`show_scroll_edge` / `show_scroll_edge_fit` / `scroll_vertical` / `dialog_scroll` / `show_dialog_scroll` / `show_overflow` / `show_combo_ui`). No raw `ComboBox::show_ui` and no ad-hoc `ScrollArea` for product UI.
- Do not reclaim: no stack walk, viewport expand, clip growth, or hug claim to undo padding.
- The bar never paints past the fill edge (`bar_max <= fill_edge`). Target: trailing pad + one stroke inside the outer border when the scroll owns that edge.
- Floating bars overlay the viewport; interactive chrome on the trailing edge uses `visible_content_width` (or equivalent) so controls are not under the bar.
- A narrower column inside a padded frame keeps its own edge; only the scroll host's trailing margin is the small bar-axis pad.
- Shell side panels use the same trailing pad as other scroll hosts (`SCROLL_HOST_TRAILING` on the bar axis).

### Strokes

- Selection/focus rings on grid or list cells must not paint outside the cell into gaps, margins, or padding (`StrokeKind::Inside`, not `Outside`).

## Examples

### Roles

- the one where spacing role aliases sit on the 2/4/8/12 scale → `DENSE_GAP`, `NEST_INDENT`, and `CHIP_PAD_*` match the composed tokens; `chip_inner_margin` is 4×2
  `Test: crates/sqyre-ui-theme/src/lib.rs::spacing_role_aliases_sit_on_the_scale`
- the one where overlay tip offset uses the dense gap role → `TIP_GAP_PX` equals `DENSE_GAP`
  `Test: crates/sqyre-overlay/src/os_popup.rs::tip_gap_matches_dense_gap_role`
- the one where overlay panel corner uses the dense gap role → `PANEL_CORNER` equals `DENSE_GAP`
  `Test: crates/sqyre-app/src/overlay_chrome.rs::overlay_chrome_uses_shared_tokens`
- the one where screen-pick loupe chrome is defined → loupe stroke equals shared `SPACE_2`
  `Test: crates/sqyre-app/src/screen_pick_chrome.rs::loupe_chrome_uses_shared_tokens`

### Framed list rows

- the one where a framed list row is selected → left/right gaps equal `RECT_PAD`, the fill is vertically centered in the row band, and the label sits toward the left of the fill
  `Test: crates/sqyre-app/src/widgets/list_row.rs::list_selectable_row_insets_evenly_and_centers_fill_vertically`
- the one where a framed list row sits between hairlines → gap from upper line to the fill equals gap from the fill to the lower line (`RECT_PAD` only)
  `Test: crates/sqyre-app/src/widgets/list_row.rs::list_selectable_row_pads_evenly_between_separators`
- the one where two framed rows have a hairline between them → gap from each fill to the line equals `RECT_PAD` (separator adds none)
  `Test: crates/sqyre-app/src/widgets/sections.rs::list_item_separator_defers_pad_to_flanking_rows`

### Scrollbars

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
  `Test: crates/sqyre-app/src/widgets/fields/tests.rs::combo_popup_scrollbar_stays_on_the_stroke`
- the one where a searchable program-selector popup overflows → the scrollbar stays inside the popup stroke
  `Test: crates/sqyre-app/src/widgets/fields/tests.rs::searchable_combo_popup_scrollbar_stays_on_the_stroke`
- the one where the macro-list side panel overflows → the scrollbar sits near the panel fill edge and tag hotkey chrome stays clear of it
  `Test: crates/sqyre-app/src/ui_macro_list.rs::list_scrollbar_stays_on_panel_fill_edge`

### Strokes

- the one where a grid cell is selected → selection stroke stays inside the cell
  `Test: crates/sqyre-app/src/pickers/icon_grid.rs::selected_cell_stroke_stays_inside_cell`
- the one where a collection image cell is selected → selection stroke stays inside the cell
  `Test: crates/sqyre-app/src/pickers/collection_cell.rs::selected_cell_stroke_stays_inside_cell`
- the one where an Add Action tile is selected → selection stroke stays inside the tile
  `Test: crates/sqyre-app/src/add_action.rs::selected_tile_stroke_stays_inside_cell`

## Questions

_(none)_

## Out of scope

### Roles

- Changing density semantics or Normal/Compact/Spaced gap values
- CSS-like margin collapse between arbitrary widget types (egui parent `Ui` owns spacing)
- Paint/hit geometry that is not layout rhythm (glyph pad, nested pill 1×3, splitter, capture pad)

### Scrollbars

- Hover tip width ratchet (see [tooltip-ratchet.md](tooltip-ratchet.md))
- Dialogs that grow every frame (see [dialog-layout.md](dialog-layout.md))
- View tip pin / dismiss (see [action-view-tip.md](action-view-tip.md))

### Strokes

- Dialog/window growth (see [dialog-layout.md](dialog-layout.md))
- Tip geometry (see [tooltip-ratchet.md](tooltip-ratchet.md))
