# Playback input: keys, mouse and text

## Story

A run presses keys, moves and clicks the mouse and types text through the OS's own input, on every monitor.

## Rules

- Keys go out by native code: evdev codes through XTest on X11 and through the portal's EIS session on Wayland, the VK table through Windows' synthetic input (SendInput) on Windows.
- On X11 every input (keys, buttons, the wheel, the pointer and text) goes through capture's one registered XTest connection; nothing else opens an X connection for input.
- On Windows every input is one synthetic input event: keys by the VK table, buttons and the wheel as mouse events, text as Unicode units, so any character types on any layout.
- As a run starts it lets go of the pointer and of any mouse button Windows still reads as down, `mouse4` and `mouse5` included, so the click or chord that started the run is not part of it. A button that is not down is sent nothing. The app window keeps drawing meanwhile: only the run waits, half a second at most, for the buttons to read as up. X11, Wayland and Android have nothing to let go of.
- On Windows, input and captures use physical pixels on every monitor, whatever its scale.
- A press sends its key's or mouse button's down (Down), up (Up), or down then up (Tap). A stop between a tap's down and its up still sends the up, whatever the setting for held inputs says.
- A Press of `mouse4` or `mouse5` clicks that side button, whether it was saved as that button or as that key. Android has no such click: it is `Unsupported`.
- A key or button the system would not let go of stays noted as held and is tried again at the next release; the failure is logged.
- Quitting stops a run that is going on and waits up to a second for it to end, so it lets go of what it holds. For one that does not end in time Sqyre lets go itself, when the setting to release held inputs is on.
- One Scroll action turns the wheel three notches, up or down.
- Follow Path moves the mouse through its Mouse Path's positions, in whole desktop pixels and never scaled to the screen. Each position is sent at its time since the path began, so a late one does not delay those after it. A stop ends it between two positions.
- A run does not begin while a Follow Path it may reach, in a macro it runs too, names a mouse path that is gone or has no steps to read: the error is at that action. A disabled one does not count, and a path that a variable names is looked up when it is reached.
- Follow Path begins at its start point, or where the mouse is when it has none. Where the system can't tell where the mouse is, a Follow Path with no start point fails and says so.
- After each action the run waits the macro's global delay, then its mouse delay after a mouse press, a scroll, a move or a path, or its keyboard delay after a key press or typed text.
- Type sends any character. On X11 a character the keyboard layout lacks is bound to a spare keycode for its one press. On Wayland a letter or digit is pressed through the portal (a capital inside Shift); any other character is typed over XWayland, which only reaches X11 windows.
- A missing X server is an error from the action that needs it, not from opening the input backend.
- What a run failed on is an error at the action that failed, in whichever macro holds it, until the macro that was started runs again.
- A defect in Sqyre that breaks off a run ends it like any failed run: the error is shown, held keys and buttons are let go, and the next macro can start.
- With the setting on, the cursor goes back to where it was before the run, however the run ends.
- With the setting on, a square in the colour of the desktop marks marks where each press lands, for as long as the setting says; the newest press's replaces the one before.
- With the setting on, the running action is marked in its macro's tree and a container's row fills with its progress. Inside a closed row, that row is marked instead. The tree scrolls to the marked row when it changes; it opens and closes nothing.
- A run that ends by itself plays the finish sound; a stopped or failed one does not. Adding and deleting have sounds too, and undo has none. Each can be turned off or be a file of the user's; one that does not play is replaced by the built-in sound.

## Examples

- the one where Follow Path starts at (100, 50) and its steps are 1 right at once, 3 right and 2 up after 8 ms, and 1 left and 5 down after 20 ms → the mouse goes to (100, 50), (101, 50), (104, 48) and (103, 53), 8 and 20 ms before the last two
  `Test: crates/sqyre-executor/src/input/tests.rs::a_path_is_followed_step_by_step_from_its_start_point`
- the one where it has no start point → it goes on from (10, 20), where the mouse is; where the system can't tell, it fails and nothing moves
  `Test: crates/sqyre-executor/src/input/tests.rs::a_path_with_no_start_point_begins_where_the_mouse_is`
- the one where sending a step takes longer than the time to the next → the next goes at once, and the one after that on time
  `Test: crates/sqyre-executor/src/input/tests.rs::a_late_step_does_not_delay_the_ones_after_it`
- the one where the run is stopped between two steps of a path → no further step is sent
  `Test: crates/sqyre-executor/src/input/tests.rs::a_stop_ends_a_path_between_two_steps`
- the one where a macro presses A, then runs Sub, whose loop follows a path with no file → nothing is pressed and the error is at the Follow Path in Sub; with the Follow Path disabled it runs
  `Test: crates/sqyre-executor/src/input/tests.rs::a_run_does_not_begin_when_a_path_it_may_follow_has_no_steps`
- the one where a Press of mouse4 is saved as that button, then as that key → each tap sends mouse4 down and up  
  `Test: crates/sqyre-executor/src/input/tests.rs::a_press_of_mouse4_clicks_the_side_button`
- the one where the cursor is at 7, 9 when a run starts and the setting is on, then off → it goes back there after held inputs are let go; it is left alone  
  `Test: crates/sqyre-executor/src/run/tests.rs::the_cursor_goes_back_after_a_run_when_asked_to`
- the one where the desktop refuses all input as a run ends → the run still ends well, and its log says that held inputs were not let go and the cursor was not put back  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_run_that_cannot_let_go_or_put_the_cursor_back_says_so_in_its_log`
- the one where the mouse is pressed at one place, then another → each press shows its square at once in place of the last, and the square goes when its time is up  
  `Test: crates/sqyre-overlay/src/click_fx.rs::a_press_shows_its_square_and_the_newest_wins`  
  `Test: crates/sqyre-overlay/src/click_fx.rs::the_square_expires_once_on_its_duration`
- the one where an action inside a loop runs, then the loop's row is closed → the action's row is marked, then the loop's  
  `Test: crates/sqyre-ui/src/widgets/tree.rs::a_run_marks_the_running_row_or_the_closed_one_that_hides_it`
- the one where Farm runs with Farm selected, then a macro it runs is running → its action is marked, then nothing in Farm's tree  
  `Test: crates/sqyre-app/src/feedback/tests.rs::the_running_action_is_marked_only_in_its_own_macros_tree`
- the one where a run is stopped, and the next ends by itself → one finish sound  
  `Test: crates/sqyre-app/src/feedback/tests.rs::a_run_that_ends_by_itself_sounds_and_a_stopped_one_does_not`
- the one where a macro is added and deleted, then adding is silenced, then the volume is 0 → a sound for each of the first two, none after  
  `Test: crates/sqyre-app/src/feedback/tests.rs::adding_and_deleting_sound_as_the_settings_say`
- the one where the chosen sound file is missing or is no sound → the built-in one plays  
  `Test: crates/sqyre-app/src/sound.rs::every_cue_has_a_sound_and_an_unusable_file_falls_back_to_it`

- the one where an Image Search fails its run, then the macro runs again → the error is at the Image Search until that next run starts  
  `Test: crates/sqyre-app/src/run/tests.rs::a_failed_runs_error_is_at_its_action_until_the_next_run`  
- the one where a run breaks off on a defect in Sqyre → its error says so, held inputs are let go, and the next run starts  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_run_that_panics_ends_with_an_error_and_lets_its_inputs_go`  
  `Test: crates/sqyre-app/src/run/tests.rs::a_run_whose_thread_panicked_ends`
- the one where a run moves, clicks, scrolls, presses a key, types and waits → the mouse delay follows the move, click and scroll, the keyboard delay the key and the text, and neither the wait  
  `Test: crates/sqyre-domain/src/action/meta.rs::the_delay_after_an_action_comes_from_the_action`  
  `Test: crates/sqyre-executor/src/run/tests.rs::the_delays_follow_each_action_by_its_kind`
- the one where a press says Down, Up or Tap → exactly the down, the up, or down-then-up goes out
  `Test: crates/sqyre-executor/src/input/tests.rs::a_press_sends_down_up_or_both_and_a_smooth_move_says_so`
- the one where a run is stopped between a tap's down and its up, with held inputs released at the end or not → the up goes out both times  
  `Test: crates/sqyre-executor/src/input/tests.rs::a_stop_between_a_taps_down_and_up_still_lets_the_button_go`
- the one where the system lets go of the left button but refuses Ctrl → Ctrl is still held, and the release is an error  
  `Test: crates/sqyre-input/src/held.rs::what_the_system_refuses_to_release_stays_held_and_is_an_error`
- the one where Sqyre quits during a run that stops, then during one that does not → it waits for the first; for the second it lets go of held inputs itself, unless the setting is off  
  `Test: crates/sqyre-app/src/run/tests.rs::quitting_stops_the_run_and_lets_go_for_one_that_does_not_stop`
- the one where a macro is launched from the toolbar, a hotkey or an overlay button → the mouse is let go of once, before the run's thread starts, and that thread waits for it before the first action
  `Test: crates/sqyre-app/src/run/tests.rs::a_launch_clears_the_mouse_then_settles_before_the_run`
- the one where the buttons read as up at once, at the third look, or never → the run waits not at all, 20 ms, or gives up after 500 ms and starts
  `Test: crates/sqyre-input/src/desktop.rs::a_settle_ends_when_ready_and_gives_up_after_half_a_second`
- the one where DISPLAY names no server → opening the input backend still succeeds, and the first key press is what fails, from the action that needs it
  `Test: crates/sqyre-app/tests/input_open.rs::opening_input_needs_no_x_server_but_a_key_does`

## Out of scope

- Which key presses stop or pause a run: [global-keys.md](global-keys.md)
- Recording keys and the mouse: [ui/recording-input.md](../ui/recording-input.md)
