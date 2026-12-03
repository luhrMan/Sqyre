# Layout spacing uses relationship roles

## Story

Product UI picks a spacing **role** (sibling, section, dense, chip, host, nest, pane) instead of inventing local pad/margin floats. Helpers and density own the numbers.

## Rules

- Sibling controls in one band use density **`element_gap`** via global `item_spacing` — do not also `add_space` of that same size.
- Section / card / subsection breaks use **`add_section_gap`** only (total = density `section_gap`). Hairline list rules ([`list_item_separator`](../../../crates/sqyre-app/src/widgets/sections.rs)) and menu `Separator`s use a **0px** spacing slot — do not stack a `SPACE_2` band on top of widget pad; see [rect-padding.md](rect-padding.md).
- Dense clusters (icon packs, thumb strips, pill segments) use **`with_dense_spacing`** / [`SPACE_2`](../../../crates/sqyre-ui-theme/src/lib.rs) — not a local `2.0`.
- Intentional 6px dense gaps use [`DENSE_GAP`](../../../crates/sqyre-ui-theme/src/lib.rs) (`SPACE_4 + SPACE_2`).
- Chip / pill / pair inner chrome uses [`chip_inner_margin`](../../../crates/sqyre-ui-theme/src/lib.rs) ([`CHIP_PAD_X`](../../../crates/sqyre-ui-theme/src/lib.rs)×[`CHIP_PAD_Y`](../../../crates/sqyre-ui-theme/src/lib.rs)).
- Scroll / popup / dialog hosts use [`chrome_inner_margin`](../../../crates/sqyre-app/src/theme/visuals.rs) / scroll helpers (see [scroll-edge.md](scroll-edge.md)).
- Framed list selections use [`list_selectable_row`](../../../crates/sqyre-app/src/widgets/list_row.rs) (see [rect-padding.md](rect-padding.md)).
- Hierarchy indent uses [`NEST_INDENT`](../../../crates/sqyre-ui-theme/src/lib.rs) (`SPACE_12`); double nest is `NEST_INDENT * 2`.
- Screen-pick loupe chrome uses shared tokens — loupe stroke width matches `SPACE_2`.
- Product layout floats come only from `SPACE_*`, density gaps, or the roles above. Off-scale values are allowed only for paint/hit geometry (nested chip inset, panel size ranges, pan/capture pads) and stay named + commented.

## Examples

- the one where spacing role aliases sit on the 2/4/8/12 scale → `DENSE_GAP`, `NEST_INDENT`, and `CHIP_PAD_*` match the composed tokens; `chip_inner_margin` is 4×2
  `Test: crates/sqyre-ui-theme/src/lib.rs::spacing_role_aliases_sit_on_the_scale`
- the one where overlay tip offset uses the dense gap role → `TIP_GAP_PX` equals `DENSE_GAP`
  `Test: crates/sqyre-overlay/src/os_popup.rs::tip_gap_matches_dense_gap_role`
- the one where overlay panel corner uses the dense gap role → `PANEL_CORNER` equals `DENSE_GAP`
  `Test: crates/sqyre-app/src/overlay_chrome.rs::overlay_chrome_uses_shared_tokens`
- the one where screen-pick loupe chrome is defined → loupe stroke equals shared `SPACE_2`
  `Test: crates/sqyre-app/src/screen_pick_chrome.rs::loupe_chrome_uses_shared_tokens`

## Out of scope

- Changing density semantics or Normal/Compact/Spaced gap values
- CSS-like margin collapse between arbitrary widget types (egui parent `Ui` owns spacing)
- Paint/hit geometry that is not layout rhythm (glyph pad, nested pill 1×3, splitter, capture pad)
