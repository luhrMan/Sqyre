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
| Spacing relationship roles | [`docs/examples/ui/spacing-roles.md`](../../../docs/examples/ui/spacing-roles.md) |
| Section headers, separators, cards | [`docs/examples/ui/section-layout.md`](../../../docs/examples/ui/section-layout.md) |
| Collection cell pick | [`docs/examples/ui/collection-cell-pick.md`](../../../docs/examples/ui/collection-cell-pick.md) |
| Layout chrome persistence | [`docs/examples/ui/persisted-ui.md`](../../../docs/examples/ui/persisted-ui.md) |
| Preference settings UX | [`docs/examples/ui/settings-preferences.md`](../../../docs/examples/ui/settings-preferences.md) |

Index: [`docs/examples/README.md`](../../../docs/examples/README.md). Headless test cookbook: `egui-interaction-testing`.

## Helpers (use these; extend opts—do not bypass)

| Helper | Use |
|--------|-----|
| `show_floater` / `FloaterOpts` | Every floating window; `fill_body` for a body that must fill but stay resizable |
| `layout::fill_row` | Fill-width field with trailing buttons on the same row |
| `layout::trailing_fill` | Same trailing / fill split inside a row that is already open (list rows, headers) |
| `layout::align_right` | Rest of a left-to-right row packed against its right end (toolbar tails, header summaries) |
| `visible_size` / `visible_width` / `visible_height` | Layout budget—`UiKind`-aware |
| `visible_content_width` | Width minus floating scrollbar overlay |
| `dialog_constrain_rect` | Dialog max bounds |
| `parent_popup` / `register_nested_popup` | Parent popup that stays open over nested layers |
| `confirm_cancel_row` / `confirm_choice_row` / `dismiss_row` / `save_row` | Right-aligned dialog buttons via `right_button_row` (one row tall in a column) |
| `save_button` | The one glowing Save / Apply button; optional Enter on the top window |
| `layout::Footer` (`.ruled()`) | Content below a body (buttons, status, edit form): the body reserves what the footer painted last frame |
| `show_scroll_edge` / `show_overflow` / `show_combo_ui` / `sqyre_scroll_area` | Plain scroll; near-flush egui defaults (combos: use `show_combo_ui`, not raw `ComboBox::show_ui`) |
| `list_selectable_row` | egui-default spacing; no outer inset; symmetric button pad for framed list selections |
| `widgets::list_choice` | Every pick-from-a-list row (combo / searchable options, suggestions, tag completions): full width, optional icon inside the fill, truncated text; never `selectable_label` |
| `layout::Section` | Every section / group header; draws its own separator—see [`section-layout`](../../../docs/examples/ui/section-layout.md) |
| `layout::card` / `wrapped_card` / `card_frame` | Every framed group (tips, forms, panels)—see [`section-layout`](../../../docs/examples/ui/section-layout.md) |
| `layout::Disclosure` | Every collapsed group / Advanced bucket—see [`progressive-disclosure`](../../../docs/examples/ui/progressive-disclosure.md) |
| `section_separator` / egui default `Spacing` | Spacing roles—see [`spacing-roles`](../../../docs/examples/ui/spacing-roles.md) |
| `popup_scroll_max_height` | Cap a popup scroll without ballooning the parent |
| `focus_nav::is_top_layer` | "May this surface take keys"—immune to lingering closed Areas |
| `consume_escape` | Esc closes the topmost layer only |
| `validated_var_ref_*` / `var_name_text_edit` / `show_var_ref_autocomplete` | Variable-ref fields—see [`var-ref-fields`](../../../docs/examples/ui/var-ref-fields.md) |

`sqyre-overlay` cannot import `sqyre-app`; keep picker layout local (see `icons.rs`).
