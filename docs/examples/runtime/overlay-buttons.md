# Overlay buttons click, dismiss, and tip the same on every desktop

## Story

Floating overlay buttons behave the same on X11, Wayland layer-shell, and Windows: a click lands once, the hub fan closes on an outside click, and the tooltip sits on the right monitor.

## Rules

- Press arms; release over the same button performs the action decided at press; release elsewhere cancels.
- The action is decided at press: stop the run when a macro is running and press-to-stop is on; ignore a press on the busy button; otherwise fire the button's macro.
- Two hub toggle (or dismiss) clicks queue a single entry.
- Opening the fan arms outside-click dismiss on every backend; a left press outside all hub chrome collapses the fan.
- The tooltip shows on the monitor under the button's centre and refreshes when its text or UI scale changes.
- Satellites are placed against the current hub position whatever order the specs arrive in.
- Menus (hotkey chooser, button context menu) pick a row on release over the row that was pressed; Cancel, Esc (Windows), and a press outside close without a pick; a press on the title does nothing.

## Examples

- the one where the fan opens on any backend → outside-click dismiss is armed, and the click that opened it does not count; closing disarms it  
  `Test: crates/sqyre-overlay/src/host_core.rs::opening_the_fan_arms_outside_dismiss_and_closing_disarms_it`
- the one where a button is hidden mid-press → its hover and armed press are dropped  
  `Test: crates/sqyre-overlay/src/host_core.rs::hiding_a_button_clears_its_hover_and_armed_press`
- the one where satellites are listed before a hub that moved → they park on the hub's new position  
  `Test: crates/sqyre-overlay/src/host_core.rs::satellites_listed_before_the_hub_follow_its_new_position`
- the one where a shown tooltip's text or UI scale changes → it redraws; blank text hides it  
  `Test: crates/sqyre-overlay/src/host_core.rs::a_shown_tooltip_follows_its_text_and_ui_scale`
- the one where a button is being dragged when specs arrive → it keeps its live position, and removing it cancels the drag and its tooltip  
  `Test: crates/sqyre-overlay/src/host_core.rs::a_dragged_button_keeps_its_place_until_removed`
- the one where only a Windows button's border width or hover tint changes → it repaints  
  `Test: crates/sqyre-overlay/src/host_common.rs::layered_update_repaints_every_paint_change`
- the one where a button is pressed and released on it → its macro queues on release, not on press  
  `Test: crates/sqyre-overlay/src/host_core.rs::a_click_fires_on_release_over_the_same_button_only`
- the one where the pointer drags off before release → nothing queues  
  `Test: crates/sqyre-overlay/src/host_press.rs::release_elsewhere_cancels_the_press`
- the one where a macro is running → the press decides stop (press-to-stop on) or ignore-busy / fire (off)  
  `Test: crates/sqyre-overlay/src/host_core.rs::the_press_decides_stop_busy_or_fire`
- the one where the hub is clicked twice before the app drains → one toggle queues  
  `Test: crates/sqyre-overlay/src/host_core.rs::two_hub_toggles_queue_one_entry`
- the one where the fan is open and the user presses outside it → one dismiss queues; the held opening press, presses on hub chrome, and a second dismiss do not add more  
  `Test: crates/sqyre-overlay/src/host_core.rs::an_outside_press_dismisses_the_open_fan_once`
- the one where a menu is open and the user presses outside it → it closes once per press  
  `Test: crates/sqyre-overlay/src/hub_dismiss.rs::outside_press_fires_once_per_press_outside_only`
- the one where a button straddles two monitors → its tooltip goes on the monitor under the button's centre; a blank tip shows nothing  
  `Test: crates/sqyre-overlay/src/os_popup.rs::a_tip_goes_on_the_monitor_under_the_button_centre`
- the one where a menu row is pressed and released on it → that row is picked  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::press_and_release_on_a_row_picks_it`
- the one where the press slides to another row before release → nothing is picked  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::releasing_on_another_row_does_not_pick`
- the one where Cancel, the title, or outside the panel is pressed → Cancel and outside close without a pick, the title does nothing  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::the_cancel_row_and_outside_presses_dismiss`
- the one where the press that opened a menu is still held → it is not an outside press  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::a_polled_press_outside_the_panel_dismisses_once_the_opening_press_lifts`
- the one where a context-menu row is picked or Esc is pressed → Disable / Open settings queue for that button; Esc cancels  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::context_picks_map_to_actions_and_esc_cancels`

## Out of scope

- Right-click context menu on Wayland and the hotkey chooser on Windows (follow-up)
- Android overlay buttons (own host)
- Hub fan layout and travel (see [../ui/quick-access.md](../ui/quick-access.md))
