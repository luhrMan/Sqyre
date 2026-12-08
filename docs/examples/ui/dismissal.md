# Pointer gestures and dismissal

## Story

A press decides what a gesture does, a release completes it, and a press outside a surface closes it, the same way on every popup, menu, tip, picker and overlay button. Interacting inside a surface's own children never closes it.

## Rules

- **Press decides.** A pointer gesture is decided by where it was pressed: the target under the press acts, drags or picks; the release completes it. A drag works on the state from when the pointer went down.
- **Outside press dismisses.** A press outside a surface and every child it registered closes it, once per press. A release never closes anything, and neither does the press that opened the surface.
- **Children keep their parent open.** A surface that opens nested layers (context menus, suggestion lists, pickers) stays open while the user works inside them.
- **Children close with their parent.** When a surface closes, every popup, menu or picker it opened closes too, and showing it again does not bring them back.
- Esc and explicit close follow [keyboard-focus.md](keyboard-focus.md).

## Examples

- the one where a chip context menu Remove runs inside a parent popup → parent stays open and the tag is removed  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::chip_menu_inside_parent_popup_stays_open_and_removes`
- the one where a suggestion row is clicked inside a parent popup → parent stays open and the value is applied  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::suggestion_click_inside_parent_popup_stays_open`
- the one where the user clicks outside the parent and all nested rects → parent closes  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::outside_click_closes_parent_popup`
- the one where an edit tip sits above a foreground popup click → tip stays open  
  `Test: crates/sqyre-ui/src/action_tooltip/mod.rs::edit_tip_click_on_foreground_popup_stays_open`
- the one where a picker is open from the edit tip and the user clicks in the picker panel → the tip stays open  
  `Test: crates/sqyre-ui/src/action_tooltip/mod.rs::edit_tip_click_outside_ignored_while_a_picker_is_open`
- the one where another page shows while a page's confirm or picker is open → it closes, and returning does not bring it back  
  `Test: crates/sqyre-app/src/app_shell/mod.rs::leaving_a_page_closes_its_popups`
- the one where Shift+F10 is pressed on a focused row → context menu opens  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::shift_f10_opens_the_menu_for_the_focused_row`

## Out of scope

- Tray / OS-native menus
- Changing egui’s global `Memory::popups` semantics
- Layer-safe Esc/Enter after foreground dialogs (see [keyboard-focus.md](keyboard-focus.md))
- What each overlay button press does (see [../runtime/overlay-buttons.md](../runtime/overlay-buttons.md))

## Implementation note (not acceptance criteria)

Parents with children use `sqyre_ui::widgets::button_parent_popup` (built on the module-private `parent_popup`) with open state in temp data (`id.with("open")`), not egui’s single `Memory::popups` slot. Nested menus/dropdowns register their rect each frame while open (`register_nested_popup`; the context-menu and suggestion helpers do this). Leaf popups with no children do not use `parent_popup`: button-anchored leaves use `button_popup`; text-field suggestion dropdowns use `suggestion_popup` / `suggestion_list_popup`, which register themselves as nested. Call sites do not configure `egui::Popup` directly. Page popups close in `ShellPage::leave`.
