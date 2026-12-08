# Hover tips stay readable, hug their content, and disclose elided text

## Rules

- Hover tips, popup bodies, and menus must not shrink their layout budget frame-to-frame in a way that collapses wrapped text toward one-character rows.
- Tips with narrow content must hug that content — they must not expand to fill the window or dialog constrain rect.
- Fixed media inside tips (previews, images) must fit the visible budget — not a hardcoded display size that ignores it.
- When a list/row name is elided in the UI, hovering it shows the full text in a tip, readable across multiple frames. Extend this to every new surface that elides a name.
- Static tip strings live in registries (`h::` / `ht::`); do not hand-write static hover prose at call sites.

## Examples

- the one where an item icon hover tip paints for many frames → tip width does not shrink frame-to-frame  
  `Test: crates/sqyre-ui/src/pickers/icon_grid.rs::item_tooltip_width_does_not_ratchet`
- the one where a preview error tip is hovered → width does not ratchet  
  `Test: crates/sqyre-ui/src/preview_tooltip/paint.rs::preview_error_tip_width_does_not_ratchet`
- the one where a collection image file hover tip is shown → width does not ratchet  
  `Test: crates/sqyre-ui/src/data_editor/preview.rs::collection_image_file_hover_tip_does_not_ratchet`
- the one where a locked name-tag tip is shown → width does not ratchet  
  `Test: crates/sqyre-ui/src/widgets/tags.rs::locked_name_tag_tooltip_width_does_not_ratchet`
- the one where the delay popup is open → width hugs the three delay rows  
  `Test: crates/sqyre-app/src/app_shell/toolbar.rs::delay_popup_opens_from_timer_icon`

## Out of scope

- Window/dialog growth (see [dialog-layout.md](dialog-layout.md))
- Icon-only controls' accessible names (see [icon-chrome.md](icon-chrome.md))
- Action view tip follow / pin (see [action-view-tip.md](action-view-tip.md))

## Implementation note (not acceptance criteria)

Self-sizing `Area`s (`UiKind::Tooltip` / `Popup` / `Menu`) size from last frame’s paint. Prefer `sqyre_ui::layout::dialogs::visible_size` / `visible_width` / `visible_height` / `visible_content_width` over tip-local `clip ∩ max_rect` math. Elided list rows get their hover from `ListView` ([lists.md](lists.md)). Cookbook: `egui-interaction-testing` Patterns 1–2.
