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
| Popups, menus, press / outside-press dismissal | [`docs/examples/ui/dismissal.md`](../../../docs/examples/ui/dismissal.md) |
| Action view tip hover / stick | [`docs/examples/ui/action-view-tip.md`](../../../docs/examples/ui/action-view-tip.md) |
| Keyboard focus: top layer owns keys, search focus on open | [`docs/examples/ui/keyboard-focus.md`](../../../docs/examples/ui/keyboard-focus.md) |
| Surface sizing: hug, no runaway growth or ratchet, elided text | [`docs/examples/ui/surface-sizing.md`](../../../docs/examples/ui/surface-sizing.md) |
| Spacing relationship roles | [`docs/examples/ui/spacing-roles.md`](../../../docs/examples/ui/spacing-roles.md) |
| Section headers, separators, cards | [`docs/examples/ui/section-layout.md`](../../../docs/examples/ui/section-layout.md) |
| Prompts: one modal, confirms, verbs | [`docs/examples/ui/prompts.md`](../../../docs/examples/ui/prompts.md) |
| Collection cell pick, running-program row | [`docs/examples/ui/data-editor-forms.md`](../../../docs/examples/ui/data-editor-forms.md) |
| Preference and layout chrome persistence, Settings search | [`docs/examples/ui/settings-preferences.md`](../../../docs/examples/ui/settings-preferences.md) |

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
| `button_parent_popup` / `register_nested_popup` | Parent popup that stays open over nested layers; open state lives in temp data (`id.with("open")`), not egui's single `Memory::popups` slot. Nested menus / dropdowns register their rect every frame while open |
| `button_popup` / `suggestion_popup` / `suggestion_list_popup` | Leaf popups: button-anchored, and text-field suggestion dropdowns (which register themselves as nested) |
| `show_prompt` / `confirm_prompt` | Every blocking prompt; single-verb confirms use `confirm_cancel_row`, multi-choice `confirm_choice_row` with `enter_choice`; danger styling is `ConfirmKind::Destructive` |
| `confirm_cancel_row` / `confirm_choice_row` / `dismiss_row` / `save_row` | Right-aligned dialog buttons via `right_button_row` (one row tall in a column) |
| `save_button` | The one glowing Save / Apply button; optional Enter on the top window |
| `layout::Footer` (`.ruled()`) | Content below a body (buttons, status, edit form): the body reserves what the footer painted last frame |
| `show_scroll_edge` / `show_overflow` / `show_combo_ui` / `sqyre_scroll_area` | Plain scroll; near-flush egui defaults (combos: use `show_combo_ui`, not raw `ComboBox::show_ui`) |
| `list_selectable_row` | egui-default spacing; no outer inset; symmetric button pad for framed list selections |
| `widgets::list_choice` | Every pick-from-a-list row (combo / searchable options, suggestions, tag completions): full width, optional icon inside the fill, truncated text; never `selectable_label` |
| `layout::Section` | Every section / group header; draws its own separator—see [`section-layout`](../../../docs/examples/ui/section-layout.md) |
| `layout::card` / `wrapped_card` / `card_frame` | Every framed group (tips, forms, panels)—see [`section-layout`](../../../docs/examples/ui/section-layout.md) |
| `layout::Disclosure` | Every collapsed group / Advanced bucket—see [`section-layout`](../../../docs/examples/ui/section-layout.md) |
| `section_separator` / egui default `Spacing` | Spacing roles—see [`spacing-roles`](../../../docs/examples/ui/spacing-roles.md) |
| `popup_scroll_max_height` | Cap a popup scroll without ballooning the parent |
| `focus_nav::is_top_layer` | "May this surface take keys"—immune to lingering closed Areas; `focus_nav::lock_to_window` keeps arrow focus in the top window |
| `widgets::search_row` | Every search field; focuses when it appears (`focus_search_on_appear`); re-arm with `refocus_search` when content is replaced under an open surface |
| `layout::ListView` / `ListRow` / `text::Query` / `list_vacancy` | Every selectable list—see [`lists`](../../../docs/examples/ui/lists.md); order with `cmp_display_name` / `sort_by_display_name` |
| `layout::ShellPage` | A page of the app shell: toolbar middle, status, left, right, center, floating, `leave` (close the page's popups there); Esc back is `center` returning `PageExit::Back`. Sides are `layout::shell::sqyre_side_panel`, page tabs `icon_tabs`, bodies `page_body`, floating strips `float_bottom_right` |
| `Button::icon` / `help::label` / `VectorIcon` | Icon-only controls; names and static tips come from the `h::` / `ht::` registries |
| `consume_escape` / `escape_clears` | Esc closes the topmost layer only, or clears a query first |
| `validated_var_ref_*` / `var_name_text_edit` / `show_var_ref_autocomplete` | Variable-ref fields—see [`var-ref-fields`](../../../docs/examples/ui/var-ref-fields.md); a hand-placed TextEdit also calls `var_ref_autocomplete_keys` |
| `paint_value_pill` / `paint_summary_pill_*` / `paint_var_ref_content` | Tree / tip / summary pills that show values with refs |

Self-sizing `Area`s (`UiKind::Tooltip` / `Popup` / `Menu`) size from last frame's paint; use the `visible_*` helpers rather than tip-local `clip ∩ max_rect` math.

## Never

- Configure `egui::Popup` at a call site, or use raw `ui.collapsing` / `CollapsingHeader` for a collapsed group, or `Frame::group` / `ui.group` for a card.
- `set_min_width(available)`, an uncapped `ScrollArea`, a fill `TextEdit` with siblings laid out left-to-right, or a bare `Layout::right_to_left` in an auto-sized surface.
- Use `egui_ltreeview` directly outside `ListView` and the action tree, or hand-roll selectable rows, scroll-to-selected flags or vacancy lines.
- Gate keys with `top_layer_id(Foreground).is_none()`, or consume Escape app-wide.
- Custom controls that need keys without `request_focus()` on pointer down and a visible focus state (`ui.interact` does not opt in).
- Bring back a shared spacing scale or density preset, or store side-panel width fractions.

`sqyre-overlay` cannot import `sqyre-app`; keep picker layout local (see `icons.rs`).
