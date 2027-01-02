# Overlay buttons, Quick Access hub, and hotkey chooser

## Story

Floating overlay buttons: a click lands once, the Quick Access hub fans its satellites on the monitor without overlap and closes on an outside click, the tooltip sits on the right monitor, and macros that share a chord are offered in one chooser.

## Rules

### Pressing

- Every overlay target (button, hub, menu row) follows [../ui/surfaces.md](../ui/surfaces.md), including that an outside press closes an open fan or menu, whichever window it lands on. A press on a menu title does nothing.
- What a button press does: stop the run when a macro is running and press-to-stop is on; nothing on the busy button; otherwise fire the button's macro.
- Input repeated before the app drains the queue collapses to one entry (hub toggles, fan dismisses); a menu closes once per outside press.
- A button's context menu offers Disable and Open settings for that button. Cancel and Esc (Windows) close a menu without a pick.
- The button of the running macro shows the moving Sqyre S, the app's loading spinner, in place of its icon, on every desktop.
- The running mark follows the macro that started the run; selecting another macro in the list does not move or clear it.
- On Android a run ends, for its button and for the next press, when its macro does, also behind another app where Sqyre draws no frame. What each such run reports shows when Sqyre is next in front; only the last one's end is heard.

### Stop and Continue on Android

- While a macro runs on Android, a round Stop button is over every app, Sqyre included. While the macro waits for its continue key, a Continue button is beside it, on the side with more room. Settings → Overlay turns both off; on a desktop that setting does not show.
- Only the user can press them. A macro's tap or swipe over them goes through to the app below.
- Stop starts in the middle of the right edge. A drag moves it, and Continue with it; it stays on the screen, is there again at the next run, and keeps its share of the way across when the screen turns. A drag does not stop the run or make its action fail.
- They stay up during a run's looks at the screen, also with **Buttons in detection** off: that hides the other buttons for the whole run.

### Hub fan

- Satellites fan inward from a right-edge hub, stay on the monitor near corners, and do not overlap at high DPI. They are placed against the current hub position whatever order the specs arrive in.
- Hub buttons are disks. The hub's shield and its satellites are in the accent colour, or the hub's own ([../ui/settings-preferences.md](../ui/settings-preferences.md)). A disabled hub sends nothing; relocate mode sends the raw face only.
- The fan animates outward from the hub.

### Following the program in front

- A program's button shows only while that program's window is in front; a General button shows whatever is in front. While Sqyre itself is in front every button hides, unless buttons are set to show over Sqyre.
- Sqyre looks for a change of the window in front twice a second, and only while something depends on it: a shown button that hides or shows by it, a button being placed, or hotkeys set to follow the focused program. The hub alone needs no looking.
- On Wayland the window in front is known where the desktop tells it (COSMIC, wlroots desktops, and any app running through X11). Elsewhere, as on GNOME, Sqyre asks the running apps through the accessibility service.
- Looking costs next to nothing while nothing changes: the app of a window is worked out once, when that window first comes to the front, and never for windows behind it.

### Placement and paint

- A show-when-found button is looked for on its interval only while no macro is running and its program's window is in front (General buttons always); a look whose frame is unchanged reuses its last result, and found/not-found applies at once.
- In relocate mode a drag keeps the point the button was grabbed by under the pointer, on every host. Releasing saves the new position only when the button moved. Cancelling the drag (leaving relocate mode, or the button going away) puts it back where the drag started.
- A button being dragged keeps its live position when new specs arrive; removing it cancels the drag and its tooltip.
- The button being edited in the Data Editor shows on the desktop as its form has it, unsaved edits included.
- A button placed on a point is at its own saved position while the point is a variable or on a monitor that is not connected ([../ui/data-editor-forms.md](../ui/data-editor-forms.md)).
- On Android the buttons, Stop and Continue go when the accessibility service is turned off, and are back when it is on again.
- On Android a button's size is in points, so it grows with the screen's density. Its X and Y are pixels of the screen, which density does not change.
- Every paint change (including only a Windows border width or hover tint) repaints the button.

### Tooltip

- The tooltip shows on the monitor under the button's centre and refreshes when its text or UI scale changes; blank text hides it.

### Hotkey chooser

- Macros that share a chord and trigger are offered together in one chooser; different triggers stay separate groups and repeated pending names show once. Picking one starts it, closes the chooser and drops the rest.
- Overlay macros without a hotkey start directly, not through the chooser.

## Examples

### Pressing

- the one where a macro is running and press-to-stop is on → a press on any button stops the run on release; with press-to-stop off the busy button ignores the press while others fire; with nothing running a press fires  
  `Test: crates/sqyre-overlay/src/host_core.rs::the_press_decides_stop_busy_or_fire`
- the one where Farm is running while Idle is selected in the list → Farm stays marked and Idle does not; resyncing with the same selection changes nothing, and only the run session itself moving the mark moves it  
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::the_running_mark_follows_the_run_session_not_a_selection`
- the one where a button's macro runs on Wayland → the S on it moves
  `Test: crates/sqyre-overlay/src/linux/wayland/mod.rs::a_busy_buttons_spinner_moves`
- the one where a macro runs on Android, then waits for its continue key, then ends → Stop, then Stop and Continue, then neither; with the setting off none show  
  `Test: crates/sqyre-overlay/src/run_controls.rs::stop_shows_during_a_run_and_continue_while_it_waits`
- the one where a run on Android ends while another app is in front → its controls go, though Sqyre draws no frame  
  `Test: crates/sqyre-app/src/android/mod.rs::the_run_controls_follow_the_run_without_a_frame`
- the one where Farm is started from its button over another app and ends there, then Mine's is pressed → Mine starts, and its button is the busy one  
  `Test: crates/sqyre-app/src/android/mod.rs::a_run_that_ended_without_a_frame_makes_way_for_the_next`
- the one where Farm and then Mine fail over another app → Sqyre shows both errors when it is next in front  
  `Test: crates/sqyre-app/src/run/tests.rs::overlay_runs_that_ended_over_another_app_all_report_on_the_next_frame`
- the one where Stop shows for the first time → it is in the middle of the right edge, Continue to its left  
  `Test: crates/sqyre-overlay/src/run_controls.rs::stop_starts_in_the_middle_of_the_right_edge_with_continue_inward`
- the one where Stop is dropped at a place, then past the corner → it is there, then in the corner  
  `Test: crates/sqyre-overlay/src/run_controls.rs::stop_stays_where_it_is_dropped_and_on_the_screen`
- the one where Continue is dragged → Stop moves as far  
  `Test: crates/sqyre-overlay/src/run_controls.rs::dragging_continue_takes_stop_along`
- the one where Stop was dropped somewhere → the settings hold that place  
  `Test: crates/sqyre-app/src/startup/tests.rs::the_stop_button_is_saved_where_it_was_dropped`
- the one where a press lands outside an open fan or menu → it dismisses once, and a press on the menu title does nothing
  `Test: crates/sqyre-overlay/src/host_core.rs::an_outside_press_dismisses_the_open_fan_once`  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::the_cancel_row_and_outside_presses_dismiss`
- the one where the fan is open and the press lands on another program's window → the fan closes
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::a_press_the_app_hook_sees_outside_the_open_fan_dismisses_it`
- the one where the hub, the other buttons and one button each have a colour → the hub and its satellites take the hub's, a button with none the buttons', and the one with its own keeps it  
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::faces_take_the_themes_colours_and_keep_their_own`
- the one where hub toggles arrive twice before the queue drains → they coalesce to one entry
  `Test: crates/sqyre-overlay/src/host_core.rs::two_hub_toggles_queue_one_entry`  
  `Test: crates/sqyre-overlay/src/host_press.rs::hub_click_coalesce_keeps_one`
- the one where a button's context menu opens → its rows are Open settings then Disable, a pick maps to its action, and Esc or Cancel closes with no pick
  `Test: crates/sqyre-overlay/src/context_menu.rs::rows_are_open_then_disable`  
  `Test: crates/sqyre-overlay/src/popup_menu.rs::context_picks_map_to_actions_and_esc_cancels`

### Following the program in front

- the one where Raid's window comes to the front, then Notes → the buttons follow each change, and nothing is redrawn while the same window stays in front
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::the_focus_poller_follows_the_window_in_front_until_stopped`
- the one where only the hub shows, or only General buttons that may show over Sqyre → Sqyre does not look for the window in front; with a program's button, a button that hides over Sqyre, or a button being placed, it does
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::the_window_in_front_is_followed_only_while_a_button_depends_on_it`
- the one where Farm is in front of Fish and its title changes → Farm's app is worked out once and Fish's not until Fish comes to the front; where the desktop does not mark the window in front, no app is worked out at all
  `Test: crates/sqyre-capture/src/linux/wayland/foreign_toplevel.rs::only_the_window_in_front_has_its_app_read_and_only_once`
  `Test: crates/sqyre-capture/src/linux/wayland/foreign_toplevel.rs::a_list_without_active_marks_reads_no_app_to_say_so`
- the one where the desktop is COSMIC or a wlroots one and marks a window as activated → that window is the one in front; maximized or fullscreen alone does not make it so
  `Test: crates/sqyre-capture/src/linux/wayland/foreign_toplevel.rs::wlr_and_cosmic_mark_the_window_in_front_alike`

### Visibility gate

- the one where a gated button's item is on screen, then gone → it shows at the look that finds it and hides at the next look that misses, with no look inside its interval, no re-search while the frame is unchanged, and no look at a bound button while another window is in front (General's buttons always look)
  `Test: crates/sqyre-overlay/src/gate_poll.rs::found_applies_immediately_and_the_interval_gates_looks`
  `Test: crates/sqyre-overlay/src/gate_poll.rs::an_unchanged_frame_token_reuses_the_last_result`
  `Test: crates/sqyre-overlay/src/gate_poll.rs::eligibility_follows_the_current_window`
- the one where the new-button interval is 900 ms and a button's Show when found is turned on → it looks every 900 ms
  `Test: crates/sqyre-app/src/data/entities/tests.rs::a_button_newly_shown_when_found_looks_as_often_as_the_setting_says`

### Hub fan

- the one where satellites fan from a right-edge hub, listed before the hub itself → they fan inward without overlap at high DPI, stay on the monitor near a corner, and follow the hub's new position
  `Test: crates/sqyre-overlay/src/hub_layout.rs::satellites_fan_inward_from_right_edge`  
  `Test: crates/sqyre-overlay/src/host_core.rs::satellites_listed_before_the_hub_follow_its_new_position`
- the one where the hub is drawn → its buttons are disks, a disabled hub sends nothing, and relocate mode sends only the raw face
  `Test: crates/sqyre-overlay/src/hub_layout.rs::hub_buttons_are_disks`  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::disabled_hub_emits_nothing`  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::relocate_emits_raw_face_only`
- the one where the fan opens → the satellites animate outward from the hub
  `Test: crates/sqyre-overlay/src/hub_layout.rs::fan_animation_travels_out_from_hub`
- the one where the display is scaled to 200% → the hub is where it was dropped, as every button is
  `Test: crates/sqyre-overlay/src/hub_layout.rs::hub_place_scales_with_the_display`

### Placement and paint

- the one where a button's point is on monitor 2, then monitor 2 is unplugged → it moves from the point to its own saved position
  `Test: crates/sqyre-app/src/overlay/tests.rs::a_button_whose_points_monitor_is_missing_keeps_its_own_position`
- the one where a phone's screen has 2.5 pixels to a point → the buttons and the hub's fan are 2.5 times as large, without overlap in the fan, and every button's corner is where it was placed
  `Test: crates/sqyre-app/src/overlay/tests.rs::a_phones_density_enlarges_the_buttons_and_moves_none`  
  `Test: crates/sqyre-overlay/src/hub_layout.rs::a_dense_screen_makes_the_fan_larger_where_the_hub_is`
- the one where a button is relocate-dragged → the point it was grabbed by stays under the pointer
  `Test: crates/sqyre-overlay/src/host_core.rs::relocate_drag_keeps_the_grab_point_under_the_pointer`
- the one where a button's X, size and corner radius are raised in its form → the button on the desktop changes with each, before Save
  `Test: crates/sqyre-app/src/overlay/tests.rs::the_previewed_button_follows_its_form`
- the one where the hub is open in its form and its size is raised → the desktop has one hub, with the new size
  `Test: crates/sqyre-app/src/overlay/tests.rs::the_edited_hub_shows_once_as_its_form_has_it`
- the one where new specs arrive while a button is being dragged → it keeps its live place until removed
  `Test: crates/sqyre-overlay/src/host_core.rs::a_dragged_button_keeps_its_place_until_removed`
- the one where a button's paint changes, border width or hover tint included → the layered update repaints it
  `Test: crates/sqyre-overlay/src/host_common.rs::spec_delta_classifies_changes`  
  `Test: crates/sqyre-overlay/src/host_common.rs::layered_update_repaints_every_paint_change`

### Tooltip

- the one where a tooltip shows for a button at a changed UI scale → it sits on the monitor under the button's centre and refreshes with its text and scale
  `Test: crates/sqyre-overlay/src/os_popup.rs::a_tip_goes_on_the_monitor_under_the_button_centre`  
  `Test: crates/sqyre-overlay/src/host_common.rs::tip_refresh_tracks_text_and_scale`

### Hotkey chooser

- the one where Farm and Mine share F1 and Mine is picked → Mine starts, and Farm does not start when Mine ends  
  `Test: crates/sqyre-app/src/run/tests.rs::a_shared_chord_opens_the_chooser_and_picking_launches`
- the one where Farm and Mine are both `ctrl+f1` on press, Fish is `ctrl+f1` on release, and Farm is queued twice → one group offers Farm and Mine, Fish is its own group, Farm shows once  
  `Test: crates/sqyre-bridges/src/pending/tests.rs::macros_sharing_a_chord_and_trigger_are_one_group`
- the one where Sell has no hotkey and Gone is not in the library → both start directly, by name, not through the chooser  
  `Test: crates/sqyre-bridges/src/pending/tests.rs::macros_without_a_hotkey_start_directly`

## Out of scope

- Right-click context menu on Wayland (follow-up)
- Android overlay buttons (own host)
- Overlay relocate editor mode (Data Editor)
- Recording suppressing the hub (see [../ui/recording-input.md](../ui/recording-input.md))
- Chord recording (see [../ui/recording-input.md](../ui/recording-input.md))
