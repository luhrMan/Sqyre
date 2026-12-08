# Nested parent popups stay open over child menus

## Rules

- A parent popup that opens nested layers (context menus, suggestion lists) must stay open while the user interacts inside those children.
- Close the parent only on a click outside the parent **and** every registered nested rect, or via Esc / explicit close.
- Parents that need this behavior use `sqyre_ui::widgets::button_parent_popup` (built on the module-private `parent_popup`) with open state in temp data (`id.with("open")`), not egui’s single `Memory::popups` slot.
- Nested menus/dropdowns register their rect each frame while open (`register_nested_popup`; the context-menu and suggestion helpers do this).
- Leaf popups with **no** children do not use `parent_popup`. Button-anchored leaves use `sqyre_ui::widgets::button_popup`; text-field suggestion dropdowns use `suggestion_popup` / `suggestion_list_popup`, which register themselves as nested so they work inside a parent. Call sites do not configure `egui::Popup` directly.

## Examples

- the one where a chip context menu Remove runs inside a parent popup → parent stays open and the tag is removed  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::chip_menu_inside_parent_popup_stays_open_and_removes`
- the one where a suggestion row is clicked inside a parent popup → parent stays open and the value is applied  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::suggestion_click_inside_parent_popup_stays_open`
- the one where the user clicks outside the parent and all nested rects → parent closes  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::outside_click_closes_parent_popup`
- the one where an edit tip sits above a foreground popup click → tip stays open  
  `Test: crates/sqyre-ui/src/action_tooltip/mod.rs::edit_tip_click_on_foreground_popup_stays_open`
- the one where Shift+F10 is pressed on a focused row → context menu opens  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::shift_f10_opens_the_menu_for_the_focused_row`

## Questions

_(none — confirmed: keep `parent_popup` / `register_nested_popup` for parents with children; leaves are not wrapped in `parent_popup`. 2026-12-06: leaves moved onto shared leaf helpers.)_

## Out of scope

- Tray / OS-native menus
- Changing egui’s global `Memory::popups` semantics
- Layer-safe Esc/Enter after foreground dialogs (see [keyboard-focus.md](keyboard-focus.md))
