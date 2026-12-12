# Overlay buttons, Quick Access hub, and hotkey chooser

## Story

Floating overlay buttons: a click lands once, the Quick Access hub fans its satellites on the monitor without overlap and closes on an outside click, the tooltip sits on the right monitor, and macros that share a chord are offered in one chooser.

## Rules

### Pressing

- Every overlay target (button, hub, menu row) follows [../ui/dismissal.md](../ui/dismissal.md), including that an outside press closes an open fan or menu. A press on a menu title does nothing.
- What a button press does: stop the run when a macro is running and press-to-stop is on; nothing on the busy button; otherwise fire the button's macro.
- Input repeated before the app drains the queue collapses to one entry (hub toggles, fan dismisses); a menu closes once per outside press.
- A button's context menu offers Disable and Open settings for that button. Cancel and Esc (Windows) close a menu without a pick.
- The running mark follows the macro that started the run; selecting another macro in the list does not move or clear it.

### Hub fan

- Satellites fan inward from a right-edge hub, stay on the monitor near corners, and do not overlap at high DPI. They are placed against the current hub position whatever order the specs arrive in.
- Hub buttons are disks. A disabled hub sends nothing; relocate mode sends the raw face only.
- The fan animates outward from the hub.

### Placement and paint

- In relocate mode a drag keeps the point the button was grabbed by under the pointer, on every host. Releasing saves the new position only when the button moved. Cancelling the drag (leaving relocate mode, or the button going away) puts it back where the drag started.
- A button being dragged keeps its live position when new specs arrive; removing it cancels the drag and its tooltip.
- Every paint change (including only a Windows border width or hover tint) repaints the button.

### Tooltip

- The tooltip shows on the monitor under the button's centre and refreshes when its text or UI scale changes; blank text hides it.

### Hotkey chooser

- Macros that share a chord and trigger are offered together in one chooser; different triggers stay separate groups and repeated pending names show once.
- Overlay macros without a hotkey start directly, not through the chooser.

## Examples

### Pressing

- the one where another macro is selected mid-run → the macro that started the run keeps its running mark  
  `Test: crates/sqyre-app/src/shell/overlay_sync.rs::selecting_another_macro_mid_run_keeps_mark`
- the one where a button is hidden mid-press → its hover and armed press are dropped  
  `Test: crates/sqyre-overlay/src/host_core.rs::hiding_a_button_clears_its_hover_and_armed_press`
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

### Hub fan

- the one where the fan opens on any backend → outside-click dismiss is armed, and the click that opened it does not count; closing disarms it  
  `Test: crates/sqyre-overlay/src/host_core.rs::opening_the_fan_arms_outside_dismiss_and_closing_disarms_it`
- the one where satellites are listed before a hub that moved → they park on the hub's new position  
  `Test: crates/sqyre-overlay/src/host_core.rs::satellites_listed_before_the_hub_follow_its_new_position`
- the one where the hub sits on the right edge, near a corner, or at high DPI → satellites fan inward, stay on the monitor, and do not overlap  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::satellites_fan_inward_from_right_edge`  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::satellites_stay_on_monitor_near_corner`  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::high_dpi_satellites_do_not_overlap`
- the one where the fan animates open → travel is outward from the hub  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::fan_animation_travels_out_from_hub`
- the one where the hub is disabled → no emissions  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::disabled_hub_emits_nothing`

### Tooltip

- the one where a shown tooltip's text or UI scale changes → it redraws; blank text hides it  
  `Test: crates/sqyre-overlay/src/host_core.rs::a_shown_tooltip_follows_its_text_and_ui_scale`
- the one where a button straddles two monitors → its tooltip goes on the monitor under the button's centre; a blank tip shows nothing  
  `Test: crates/sqyre-overlay/src/os_popup.rs::a_tip_goes_on_the_monitor_under_the_button_centre`

### Placement and paint

- the one where a relocate drag moves → the button follows with the grab point under the pointer  
  `Test: crates/sqyre-overlay/src/host_core.rs::relocate_drag_keeps_the_grab_point_under_the_pointer`
- the one where a relocate press is released without moving, then a drag is released after moving → only the moved one is saved  
  `Test: crates/sqyre-overlay/src/host_core.rs::relocate_drag_commit_queues_only_a_real_move`
- the one where a relocate drag is cancelled → the button returns to where the drag started and nothing is saved  
  `Test: crates/sqyre-overlay/src/host_core.rs::relocate_drag_cancel_restores_the_start`
- the one where a button is being dragged when specs arrive → it keeps its live position, and removing it cancels the drag and its tooltip  
  `Test: crates/sqyre-overlay/src/host_core.rs::a_dragged_button_keeps_its_place_until_removed`
- the one where only a Windows button's border width or hover tint changes → it repaints  
  `Test: crates/sqyre-overlay/src/host_common.rs::layered_update_repaints_every_paint_change`

### Hotkey chooser

- the one where two macros share a chord, two share a chord with different triggers, and a pending name repeats → the first pair is one group, the second stays two, and the name shows once  
  `Test: crates/sqyre-hotkeys/src/pending.rs::groups_same_chord_together`  
  `Test: crates/sqyre-hotkeys/src/pending.rs::different_triggers_stay_separate`  
  `Test: crates/sqyre-hotkeys/src/pending.rs::dedups_repeated_pending_names`
- the one where an overlay macro has no hotkey → it starts directly  
  `Test: crates/sqyre-hotkeys/src/pending.rs::overlay_macros_without_hotkey_start_directly`

## Out of scope

- Right-click context menu on Wayland and the hotkey chooser on Windows (follow-up)
- Android overlay buttons (own host)
- Overlay relocate editor mode (Data Editor)
- Recording suppressing the hub (see [../ui/recording-input.md](../ui/recording-input.md))
- Chord recording UI (`chord_record`)
