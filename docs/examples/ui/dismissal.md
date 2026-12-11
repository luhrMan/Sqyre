# Pointer gestures and dismissal

## Story

A press decides what a gesture does, a release completes it, and a press outside a surface closes it, the same way on every popup, menu, tip, picker and overlay button. Interacting inside a surface's own children never closes it.

## Rules

- **Press decides.** A pointer gesture is decided by where it was pressed: the target under the press acts, drags or picks; the release completes it. A click acts only when released over the target it was pressed on; a release anywhere else cancels it. A drag works on the state from when the pointer went down.
- **Outside press dismisses.** A press outside a surface and every child it registered closes it, once per press. A release never closes anything, and neither does the press that opened the surface.
- **Children keep their parent open.** A surface that opens nested layers (context menus, suggestion lists, pickers) stays open while the user works inside them.
- **Hover previews, click pins.** Where hovering a target previews something (an action's view tip, a log find's outline), a click on the target pins it: the pin stays when the pointer leaves. Each surface says what else ends its pin.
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
  `Test: crates/sqyre-app/src/shell/mod.rs::leaving_a_page_closes_its_popups`
- the one where Shift+F10 is pressed on a focused row → context menu opens  
  `Test: crates/sqyre-ui/src/widgets/context_menu.rs::shift_f10_opens_the_menu_for_the_focused_row`

## Out of scope

- Tray / OS-native menus
- Changing egui’s global `Memory::popups` semantics
- What each overlay button press does (see [../runtime/overlay-buttons.md](../runtime/overlay-buttons.md))
