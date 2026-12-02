---
name: egui-layout-gotchas
description: >-
  Route egui layout, popup, focus, scroll, stroke, spacing, and persisted-chrome
  work to Sqyre Example Maps and shared helpers. Use when changing sizing,
  tooltips, dialogs, nested menus, keyboard layers, scrollbars, list padding,
  splitters, preference persistence, or overlay picker layout.
---

# egui layout gotchas

Behavioral contracts live in Example Maps—do not restate scenarios here. Before changing sizing, popups, focus, scroll, strokes, or persisted chrome, open the relevant map and keep its greens green.

| Concern | Map |
|---------|-----|
| Nested parent popups / menus | [`docs/examples/ui/nested-popups.md`](../../../docs/examples/ui/nested-popups.md) |
| Hover tip ratchet + hug content | [`docs/examples/ui/tooltip-ratchet.md`](../../../docs/examples/ui/tooltip-ratchet.md) |
| Action view tip hover / stick | [`docs/examples/ui/action-view-tip.md`](../../../docs/examples/ui/action-view-tip.md) |
| Elided labels disclose on hover | [`docs/examples/ui/elided-tooltips.md`](../../../docs/examples/ui/elided-tooltips.md) |
| Live top surface owns keys | [`docs/examples/ui/focus-layers.md`](../../../docs/examples/ui/focus-layers.md) |
| Search-first focus on open | [`docs/examples/ui/search-on-open.md`](../../../docs/examples/ui/search-on-open.md) |
| Dialogs do not runaway-grow | [`docs/examples/ui/dialog-layout.md`](../../../docs/examples/ui/dialog-layout.md) |
| Scrollbar on a declared edge | [`docs/examples/ui/scroll-edge.md`](../../../docs/examples/ui/scroll-edge.md) |
| Cell selection strokes | [`docs/examples/ui/cell-strokes.md`](../../../docs/examples/ui/cell-strokes.md) |
| Framed list row even pad | [`docs/examples/ui/rect-padding.md`](../../../docs/examples/ui/rect-padding.md) |
| Spacing relationship roles | [`docs/examples/ui/spacing-roles.md`](../../../docs/examples/ui/spacing-roles.md) |
| Collection cell pick | [`docs/examples/ui/collection-cell-pick.md`](../../../docs/examples/ui/collection-cell-pick.md) |
| Layout chrome persistence | [`docs/examples/ui/persisted-ui.md`](../../../docs/examples/ui/persisted-ui.md) |
| Preference settings UX | [`docs/examples/ui/settings-preferences.md`](../../../docs/examples/ui/settings-preferences.md) |

Index: [`docs/examples/README.md`](../../../docs/examples/README.md). Headless test cookbook: `egui-interaction-testing`.

## Helpers (use these; extend opts—do not bypass)

| Helper | Use |
|--------|-----|
| `fill_resize_body` | Window body that must fill but stay resizable |
| `fill_row` | Fill-width field with trailing buttons on the same row |
| `visible_size` / `visible_width` / `visible_height` | Layout budget—`UiKind`-aware |
| `visible_content_width` | Width minus floating scrollbar overlay |
| `fit_dialog_popup` / `dialog_constrain_rect` | Dialog max bounds |
| `parent_popup` / `register_nested_popup` | Parent popup that stays open over nested layers |
| `confirm_cancel_row` / `confirm_choice_row` / `dismiss_row` / `save_row` | Right-aligned dialog buttons via `right_button_row` |
| `show_scroll_edge` / `show_dialog_scroll` / `show_overflow` / `show_combo_ui` | Plain scroll; near-flush via `SCROLL_HOST_TRAILING` (combos: use `show_combo_ui`, not raw `ComboBox::show_ui`) |
| `list_selectable_row` | Even `RECT_PAD` outer inset + symmetric button pad for framed list selections |
| `chip_inner_margin` / `with_dense_spacing` / `add_section_gap` | Spacing roles—see [`spacing-roles`](../../../docs/examples/ui/spacing-roles.md) |
| `popup_scroll_max_height` | Cap a popup scroll without ballooning the parent |
| `focus_nav::is_top_layer` | "May this surface take keys"—immune to lingering closed Areas |
| `consume_escape` | Esc closes the topmost layer only |
| `validated_var_ref_*` / `var_name_text_edit` / `show_var_ref_autocomplete` | Variable-ref fields—see [`var-ref-fields`](../../../docs/examples/ui/var-ref-fields.md) |

`sqyre-overlay` cannot import `sqyre-app`; keep picker layout local (see `icons.rs`).
