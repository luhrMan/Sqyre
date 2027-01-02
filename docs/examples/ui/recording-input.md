# Recording input

## Story

Macro-action, hotkey-chord, single-key, and screen-click capture each own their keys; and macro hotkeys stay suspended until that capture finishes. Which shell shortcuts wait for a recorder is in [surfaces.md](surfaces.md).

## Rules

- Key and hotkey record are one prompt; single-key record records one key. It shows the chord last pressed — the keys down when a key last went down; for single-key record, only that newest key — and releasing keys keeps it. **Save** records it (disabled until something was pressed); **Cancel** saves nothing. Every key, Esc and Enter included, is recordable: only the buttons act. The side buttons `mouse4` and `mouse5` are keys there, alone or in a chord; left, right and middle stay mouse buttons and are not recorded as keys. Suspend lasts from open until Cancel, or after Save until the chord is released.
- A chord or color recorded from an action editor goes back to the form that started it: an action's form, a type's default in Settings, or the record review. If two started one, the later one gets it and the other stops waiting. One started in the Hotkey popup ([shell.md](shell.md)) goes to the macro's hotkey, and the popup stays open under the prompt so it can be saved. A failed color sample shows its error on the form that asked.
- A finished macro recording is not added by itself: a prompt lists the actions it made, in order, and asks. **Add** puts the checked ones, all to begin with, at the selected place as one undo step; **Cancel** drops them, and nothing of the recording is kept, its points included. Esc does nothing there, since Esc is what ends a recording. Its points are named when it is added, and the first action added is selected. A recording that made no actions asks nothing.
- A recording's actions are in the order things happened. A press let go within the tap time, with nothing recorded in between, is one tap; any other press is a down and an up, and what happened while it was held, or the wait while nothing did, stands between them. Moving less than the move distance between two presses or releases records nothing, so a shaky click is still one tap; what led up to a click is kept however short it is. A wait lasts as long as the pause it stands for. A press of `mouse4` or `mouse5` is that button, not a key.
- A recording keeps the mouse's real movement: each stretch of it is a Follow Path with a new Mouse Path, holding every position the system reported and when. A click ends the stretch, and the next movement starts a new Follow Path. Any other press or release ends it too, so what happened during a movement stays in its place. A drag is a path up to the press, the down, a path, and the up. A path ends exactly where its click was. Each recorded Follow Path starts at its own recorded point, so leaving one out moves none of the others. A pause in a movement as long as the wait threshold ends the path and becomes a Wait, and the movement after it is a new path. Where less than the move distance comes before or after the pause, it stays in the path instead, as long as it was. Wayland reports the mouse's position too seldom for this: between reports, the path follows the mouse's own raw motion, fitted to end at each reported position. Where the mouse was reported at one place only, as when a click comes with no movement, it is a Move to there.
- One mouse path is recorded by the record button in the picker of a Follow Path's path, or by a mouse path's own form. It is the whole movement until Esc, its pauses and what is clicked on the way included as time only, and it goes where it was asked for with no prompt: for a Follow Path, a new Temporary path, and its start point where the action has none; for a mouse path, its steps, saved at once. Where the mouse did not move, nothing changes and that is said.
- The prompt also names each recorded point, and each recorded path together with its start point, which share one name. A typed name is theirs when it is added; a name another Temporary point or mouse path has is refused, and the prompt stays. Where a saved point is no further off than the snap distance, its nearest one is offered: checked, the Move goes to that point and no new one is made. A path's start is offered none, since the whole path would move with it. An unchecked Move or Follow Path makes no point and no path.
- Pointing at a row of the prompt that names a place previews that place, as elsewhere: pictured in the tooltip ([data-editor-forms.md](data-editor-forms.md), Previews of places) and outlined on the desktop ([desktop-marks.md](../runtime/desktop-marks.md)). A recorded point's row previews where it was recorded, whatever name is typed for it; the offered saved point, where that is; a Move, where it goes as chosen now; a Follow Path, where it starts. Nothing is saved for it.
- The points, search areas and mouse paths that recordings and picks make are kept in the Temporary program, which the Data Editor's program list and the palette do not show. Closing the app removes those that nothing saved names: no macro, one that does not load included, no action default and no program. Those of the same name stay while any of them is named.
- A recorded or picked place is kept on the monitor it is on. One on no monitor goes to the nearest monitor, at its edge.
- Cells are picked on the desktop too, from the pin over a search area's cells preview, in the cells popup of a form's field or in a run's Prompt. A click takes one cell and a drag its block, up to the grid's edge; begun on a picked cell it takes them away, and begun beside the grid it does nothing. Each goes into the field at once and the pick stays open until Esc, which ends it and keeps what was picked. A pick that begins with the whole area, or with every cell of the grid, starts from no cells; the field goes back to the whole area when none is left. Android has no such button: it sees no touch in another app.
- A cells pick asked for by a run's Prompt ends when that Prompt goes. A question for a Search area on desktop opens one by itself, and hides the window its own way ([waiting-actions.md](../runtime/waiting-actions.md)).
- Overlay macro buttons are cleared and the quick-access fan snaps shut while screen-click or macro-action capture is armed.

## Examples

- the one where a point pick is armed and the grab reports a press at (50, 60) → the pick finishes there, the grab disarms, and input returns to the hook  
  `Test: crates/sqyre-overlay/src/recording.rs::the_grab_feeds_the_bridge_and_disarms_when_the_pick_finishes`
- the one where the macro hotkey's Record is pressed, Ctrl+A goes down, and Save is clicked → the prompt shows the chord, Save writes it to the meta form with hotkeys suspended until the chord is released, and a later Cancel changes nothing
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::key_recorder_records_the_hotkey_and_resumes_on_release`
- the one where Ctrl+A is saved and Record is pressed again with it still held → hotkeys resume when every key is up, whether Ctrl+B is then saved or the recording cancelled
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::recording_again_with_the_saved_chord_held_gives_the_hotkeys_back`
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::cancelling_a_recording_with_the_saved_chord_held_gives_the_hotkeys_back`
- the one where Record is double-clicked and the recording cancelled → hotkeys resume
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::a_quick_double_click_on_record_gives_the_hotkeys_back`
- the one where the **+** in a search-area field's picker arms a pick and two clicks land at (10, 20) and (110, 70) → the grab disarms, hotkeys resume, and the field holds the Temporary search area once saved; a point pick does the same with one click
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::screen_pick_area_writes_a_temporary_search_area`
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::screen_pick_point_writes_a_temporary_point`
- the one where a cells pick drags out two blocks, then Esc is pressed before either is read → the pick stays open through both, and both are taken before it ends
  `Test: crates/sqyre-bridges/src/screen_click/tests.rs::a_cells_pick_takes_drags_until_esc`
- the one where For Each Cell holds the whole of a 3×4 area, and on the desktop cells 1,1 to 2,2 are dragged, 3,4 is clicked, 1,1 is clicked again, a drag begins beside the grid, and Esc is pressed → the field holds 1,2, 2,1, 2,2 and 3,4, and hotkeys resume only at Esc
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::cells_picked_on_screen_go_into_the_field_until_esc`
- the one where the only picked cell is clicked again → the field holds the whole area
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::cells_picked_on_screen_go_into_the_field_until_esc`
- the one where a place is 10 px above the second, larger monitor, or left of it below the first → it is kept on the second monitor, at the edge it is next to
  `Test: crates/sqyre-app/src/macros/temporary/tests.rs::a_place_off_every_monitor_goes_to_the_nearest_one`
- the one where a macro moves to Rec002, one that does not load names Rec001, an action default names Rec003, and the app is closed with points, search areas and mouse paths Rec001 to Rec005 → the first three of each are there at the next start, and the others are gone
  `Test: crates/sqyre-app/src/macros/temporary/tests.rs::closing_the_app_clears_the_places_nothing_names`
- the one where the program list is shown whole, or searched for "temp" → the Temporary program is not in it
  `Test: crates/sqyre-app/src/data/lists/tests.rs::the_temporary_program_is_not_listed`
- the one where a pick is armed with hide-during-recording on → the window hides for the capture and shows again when it finishes; with the setting off it stays
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::hide_during_recording_follows_the_setting_and_the_arm`
  `Test: crates/sqyre-ui/src/test.rs::a_hidden_shell_shows_no_panels`
- the one where Shift goes down, the left button is clicked at (50, 60) and Shift is let go → Shift down, a Move to (50, 60), a left tap, Shift up  
  `Test: crates/sqyre-app/src/recorder.rs::a_click_with_shift_held_is_between_its_down_and_up`
- the one where Ctrl+C is pressed, C repeating while it is down → Ctrl down, a C tap, Ctrl up  
  `Test: crates/sqyre-app/src/recorder.rs::a_key_chord_holds_its_modifier_around_the_key`
- the one where A goes down, B goes down, A is let go, then B → those four, in that order  
  `Test: crates/sqyre-app/src/recorder.rs::rolled_keys_keep_their_order`
- the one where the left button goes down at (50, 60) and is let go at (200, 60) → a Move to (50, 60), left down, a Follow Path from (80, 60) to (200, 60), left up  
  `Test: crates/sqyre-app/src/recorder.rs::a_drag_moves_while_the_button_is_down`
- the one where the mouse is reported at (10, 10), (12, 11) and (100, 10), 10 ms apart → one Follow Path with all three, 10 ms apart
  `Test: crates/sqyre-app/src/recorder.rs::a_movement_keeps_every_position_and_when`
- the one where a movement leads to a click at (42, 11), and another follows it → a Follow Path that ends at (42, 11), a tap, and a second Follow Path
  `Test: crates/sqyre-app/src/recorder.rs::a_click_ends_a_path_and_the_next_movement_starts_another`
- the one where the mouse stops for 100 ms, the wait threshold, and goes on 20 px → a Follow Path, a Wait of 100 ms, a second Follow Path
  `Test: crates/sqyre-app/src/recorder.rs::a_pause_in_a_movement_is_a_wait_between_two_paths`
- the one where a movement ends 1 px at a time, with pauses past the wait threshold, at a click → one Follow Path with those pauses in it, a tap
  `Test: crates/sqyre-app/src/recorder.rs::a_slow_end_of_a_movement_stays_in_its_path`
- the one where the system reports the mouse twice, and between them it went right, then down → the path has the corner, and is at each reported place exactly
  `Test: crates/sqyre-app/src/recorder/motion/tests.rs::raw_motion_fills_in_between_reported_positions`
  `Test: crates/sqyre-app/src/recorder/motion/tests.rs::what_the_speed_gets_wrong_is_spread_over_the_way`
- the one where the mouse is clicked before the system has reported where it got to → the click is there
  `Test: crates/sqyre-app/src/recorder/motion/tests.rs::a_click_is_where_the_mouse_had_gone_when_the_report_comes_later`
- the one where a touch screen moves the pointer with no mouse motion → a move of its own, when it was reported
  `Test: crates/sqyre-app/src/recorder/motion/tests.rs::a_position_with_no_raw_motion_is_a_move_of_its_own`
- the one where a movement and a click are added → the macro gets a Follow Path and a Press, and Temporary one mouse path and its start point; one undo removes it all
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recorded_movement_is_added_as_a_path_and_its_start_point`
- the one where Record Path is pressed in a new Follow Path's picker, the mouse goes through three places and Esc is pressed → the action has the Temporary path Rec001 with two steps and starts at the point Rec001, and no prompt asks
  `Test: crates/sqyre-app/src/capture/tests.rs::a_follow_path_records_its_path_from_the_picker`
- the one where Record path is pressed in the form of the empty path Sweep → its steps are saved at once and drawn; a second recording in which the mouse stands still leaves them
  `Test: crates/sqyre-app/src/capture/tests.rs::a_mouse_path_records_its_steps_from_its_form`
- the one where "Sweep" is typed for a path that starts 3 px from the point Door → Door is not offered; the path and its start point are both Sweep
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recorded_path_and_its_start_take_the_name_typed_for_them`
- the one where mouse4 goes down and up during a macro recording → the recording holds that button, not the key `mouse4`
  `Test: crates/sqyre-bridges/src/recording/tests.rs::a_recording_keeps_moves_clicks_and_key_edges`
- the one where the pointer slips 3 px during a click → one Move and one tap  
  `Test: crates/sqyre-app/src/recorder.rs::a_shaky_click_is_one_tap`
- the one where the mouse is next reported 150 px away, once, with Shift held → the Move stands between Shift down and Shift up  
  `Test: crates/sqyre-app/src/recorder.rs::a_move_with_a_key_held_is_between_its_down_and_up`
- the one where Shift goes down after 300 ms, a click follows 400 ms later, and Shift is let go 500 ms after it → waits of 300, 400 and 500 ms, each before what it led up to  
  `Test: crates/sqyre-app/src/recorder.rs::waits_around_a_held_press_are_the_real_gaps`
- the one where W is held for 2 seconds, then the left button for 700 ms → each is a down, a wait as long as the hold, and an up  
  `Test: crates/sqyre-app/src/recorder.rs::a_held_press_keeps_how_long_it_was_held`
- the one where the recording ends with Shift and the left button still down → each is recorded as a down, in the order they went down  
  `Test: crates/sqyre-app/src/recorder.rs::a_press_never_released_is_written_down_in_its_place`
- the one where a click is recorded and Esc ends it → a prompt lists a Move and a Press and the macro is unchanged; Add inserts both with their Temporary point and selects the Move, and one undo removes it all
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recording_is_added_as_one_commit_when_asked`
- the one where the same recording is cancelled, or another surface opens over the prompt → the macro and the Temporary program are unchanged
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_cancelled_recording_leaves_nothing_behind`
- the one where Esc is pressed while the prompt shows → it stays, and its Add button still adds the recording
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::the_recording_prompt_shows_and_adds`
- the one where a point pick takes `Rec001` while the prompt shows → Add names the recording's point `Rec002`, and its Move goes there
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recording_names_its_points_when_it_is_added`
- the one where the Move is unchecked, or both actions are → Add adds the Press alone and no point; with nothing checked it adds nothing and the prompt stays
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::only_the_checked_actions_of_a_recording_are_added`
- the one where the point is named "rec001" while `Rec001` is there, then "Chest" → the first is refused; the second adds the point Chest, and the Move goes there
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recorded_point_takes_the_name_typed_for_it`
- the one where Game has the points Far 10 px and Door 3 px from the click → Door is offered, unchecked; checked, the Move goes to Door and no point is made; with a snap distance of 0, neither is offered
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recorded_move_can_go_to_a_saved_point_nearby`
- the one where a click at 100, 100 and one 200, 300 into the second monitor are recorded, with Door 3 px from the first → pointing at the first Move or its point pictures and outlines 100, 100, at the offer Door, and at the second point its own place on its own monitor; the outline goes with the pointer; once Door is chosen the Move previews Door; it works over every page; Cancel keeps no point
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recordings_places_are_pictured_and_outlined_before_they_are_saved`
- the one where "Chest" is typed for a recorded point and the pointer is on the name's box → where it was recorded is pictured and outlined
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recorded_point_is_previewed_from_its_name_box`
- the one where a macro starts running while the prompt shows → Add is refused and the prompt stays; once the run ends, Add lands it
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recording_waits_for_a_run_to_end`
- the one where a recording ends with nothing recorded → no prompt shows
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::an_empty_recording_asks_nothing`
- the one where Add cannot be saved → the prompt stays, so the recording is not lost, and adding again once it can be saved lands it
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::a_recording_whose_save_fails_can_be_added_again`
- the one where macro recording is armed with the hub fan open → the fan snaps shut that frame, and syncing the empty snapshot clears every shown overlay button
  `Test: crates/sqyre-app/src/overlay/tests.rs::capturing_snaps_the_hub_fan_shut`  
  `Test: crates/sqyre-overlay/src/macro_overlay.rs::an_empty_snapshot_clears_every_shown_button`
- the one where Save is clicked before anything is pressed, then again after Ctrl+A → the first click does nothing and the recorder stays open; the second saves and closes it
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::key_recorder_save_stays_disabled_until_a_key_is_pressed`
- the one where a single-key recording presses A, then A with B, then releases both → it shows only B, and keeps showing B after the release
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::key_record_single_key_keeps_only_the_newest`
- the one where Esc is pressed, then Enter with it, in a chord recording, then both are released → the chord holds Esc and Enter throughout, the release included
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::key_record_records_esc_and_enter_and_keeps_the_chord_on_release`
- the one where the macro hotkey's Record is pressed and mouse4 goes down → the prompt shows `mouse4`, and Save writes it to the hotkey
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::key_recorder_records_mouse4_as_the_hotkey`
- the one where the macro hotkey recorder holds Ctrl+A and the selected action's continue-key recorder opens → the first chord is dropped, the second recorder waits, and saving writes only its chord into the action's form
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::a_later_key_recorder_takes_the_chord_from_the_first`
- the one where a Find Pixel's Target color pick lands where no capture can sample → the pick finishes, hotkeys resume, the field keeps its color, and "Could not sample the color" is reported on that field
  `Test: crates/sqyre-app/src/macros/screen_pick/tests.rs::a_failed_color_sample_is_reported_on_its_form`
- the one where the Hotkey popup's Record is clicked with an action selected, Ctrl+B is pressed, then Esc, and Save is clicked → the chord lands in the macro's hotkey, the popup is still open, and the action's draft is untouched
  `Test: crates/sqyre-app/src/macros/key_record/tests.rs::the_hotkey_popup_records_into_the_macro_and_stays_open`

## Out of scope

- Wait / move / tap thresholds and the snap distance's own value (Settings → Recording; runtime)
- Wayland / X11 grab implementation
- Which key a modifier side is and how chords match it: [../runtime/global-keys.md](../runtime/global-keys.md)
- The outline and point markers drawn while recording: [../runtime/desktop-marks.md](../runtime/desktop-marks.md)
