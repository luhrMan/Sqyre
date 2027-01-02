# Global keys: Esc, failsafe, panic key, chords, modifier sides

## Story

While Sqyre is not focused, its global hook still sees every key; each press goes to exactly one taker, in one fixed order.

## Rules

- The hook runs from when Sqyre opens until it quits, so macro hotkeys, the panic key and every recorder work without anything else being used first. If it cannot start or it stops early, the status bar says hotkeys and key recording are off, and why.
- On Wayland, unplugging a keyboard or mouse lets go of what was held on it, and the others go on. When none is left the hook has stopped.
- On Linux, hotkeys, capture, input, marks and overlay buttons all take the session for the same thing, X11 or Wayland. A session that says it is X11 is X11, also with a Wayland desktop running inside it.
- Every hook backend (X11 listen, Wayland evdev watch, Windows LL hook) only turns its native events into Sqyre keys and buttons; one router decides what they do.
- The side buttons are keys `mouse4` and `mouse5`: every hook reports them, a chord can hold them with other keys, and they can be the panic key. Left, right and middle stay mouse buttons.
- Esc goes to the first taker: macro recording, then screen-click recording, then the failsafe chord (Esc+Ctrl+Alt+Shift, either side of each modifier), then the panic key.
- When a Pause waits on a lone Esc, Esc resumes it and does not stop the run. That is decided before the wait sees the key.
- A panic key other than Esc stops the run when pressed without Ctrl or Shift. With no panic key set, no single key stops a run (the failsafe still does).
- A stop or failsafe fires before the key reaches the continue wait, macro chords and macro recording.
- Right Ctrl is its own key, `rctrl`, like `rshift`, `ralt` and `rcmd`: every hook and the focused-window path report it as `rctrl`, so a recorder saves `rctrl` for it. A chord matches either side of a modifier, so a chord saved with `ctrl` still fires from right Ctrl (and a chord saved with `rctrl` from left Ctrl). The failsafe folds the sides too.
- **Hotkey off.** Disable hotkey in a macro's row menu keeps its hotkey set but never armed, whatever groups are chosen, until Enable hotkey.
- **Hotkey tags.** The hotkey button at the right end of a group's row in the macro list switches its hotkeys, Untagged's too; switched on, it has a frame and the accent's colour. Choosing groups arms only the hotkeys of the macros in them, groups under them included; with none chosen every hotkey is armed. A group under a chosen one shows as chosen and cannot be changed on its own. The choice is saved, follows a renamed tag, and drops a tag no macro has any more.
- **Following the focused program.** With its setting on, the program in front chooses the tags instead: its name and its macro tags, those some macro has. A window that is no program's chooses none, so every hotkey is armed. While Sqyre is in front, or the desktop does not say, the last program stands. The groups' buttons show what it chose and cannot be pressed meanwhile, and their tips say why, and the choice made with them is kept for when the setting is off.
- **Pressed during a run.** The running macro's own hotkey does what the setting says: nothing, stop the run, or stop it and start it again once it has ended. Every other macro's hotkey does nothing then, and does not start its macro afterwards.
- Wayland evdev motion is relative counts, not desktop pixels, so no one takes it for a position: macro recording and screen-click recording read the real pointer, and a macro recording uses the counts only to tell how the mouse got from one position to the next ([../ui/recording-input.md](../ui/recording-input.md)).

- On Wayland the desktop can deliver shortcuts itself, where it offers that. Sqyre offers it each macro hotkey, plus stopping the run, the failsafe, and starting or ending a macro recording. The user can change their keys in the desktop's own settings, and Sqyre goes on showing the keys it suggested.
- Sqyre asks the desktop once a macro has a hotkey, again when what it offers changes, and when Settings → Permissions → Set up shortcuts is clicked. A dismissed dialog is not shown again until one of those happens.
- A macro hotkey the desktop delivers fires only from there; every other one, and all of them when the desktop stops delivering, fires from the hook. The hook always keeps the panic key and the failsafe.
- Macros that share a chord are not offered, so they still come up together in the chooser. A lone Esc is not suggested as the stop shortcut, since the desktop would keep it from every other program. A panic key of `mouse4` or `mouse5` is not suggested either. A hotkey that holds `mouse4` or `mouse5` is not offered: the desktop cannot deliver those buttons, so the hook fires it.
- The record shortcut starts a recording when it is let go and ends one when it is pressed, and its own keys are not recorded. It starts none while another recorder has the keys, a macro runs, no macro is selected, or a finished recording still waits for Add.

## Examples

- the one where a keyboard is unplugged while A is held on it, and A is then pressed on another → A is let go, then pressed and let go again  
  `Test: crates/sqyre-hotkeys/src/linux_evdev.rs::an_unplugged_keyboard_lets_go_of_its_keys_and_the_others_go_on`
- the one where the only input device is unplugged → the hook ends and says so  
  `Test: crates/sqyre-hotkeys/src/linux_evdev.rs::a_watch_whose_last_device_goes_says_so`
- the one where the session says it is X11 and a Wayland display is set too → the hook watches X11, as with none set  
  `Test: crates/sqyre-probe/tests/hotkeys_without_display.rs::an_x11_session_with_a_wayland_display_set_watches_x11`  
  `Test: crates/sqyre-capture/src/linux/session.rs::the_session_type_decides_and_the_displays_only_fill_in`
- the one where Wheat's hotkey button is pressed in the macro list, then Farm's, then Farm's again → only Farm/Wheat's macro is armed, then everything in Farm (and still after Sqyre reopens), then every macro  
  `Test: crates/sqyre-app/src/hotkey_tags/tests.rs::a_groups_hotkey_switch_arms_it_alone_and_is_saved`  
  `Test: crates/sqyre-app/src/hotkey_tags/tests.rs::hotkey_tags_arm_only_their_macros_and_none_arms_all`
- the one where Fight's hotkey is disabled, then enabled → every other hotkey is armed, then Fight's too  
  `Test: crates/sqyre-app/src/hotkey_tags/tests.rs::a_hotkey_turned_off_is_not_armed`
- the one where Raid is chosen and its only macro is deleted → the choice goes with it and every hotkey is armed  
  `Test: crates/sqyre-app/src/hotkey_tags/tests.rs::a_chosen_tag_goes_with_its_last_macro`
- the one where Farm is chosen, the hotkeys follow the focused program, and Raid's window, Sqyre, then a notes window come to the front → only Raid's macros are armed, still only Raid's, then every macro; with the setting off, Farm's again  
  `Test: crates/sqyre-app/src/hotkey_tags/tests.rs::hotkey_tags_follow_the_focused_program_and_leave_the_choice_alone`
- the one where running Farm's hotkey is pressed, set to ignore, stop, then restart → the run goes on; it ends; it ends and Farm starts again  
  `Test: crates/sqyre-app/src/run/tests.rs::a_running_macros_hotkey_follows_the_setting`
- the one where Mine's hotkey is pressed while Farm runs → nothing happens, then or when Farm ends  
  `Test: crates/sqyre-app/src/run/tests.rs::another_macros_hotkey_during_a_run_does_not_start_it_afterwards`
- the one where no hook runs at all: plain key and pointer events go into one router → a chord fires its macro, the panic key stops the run, a lone move does nothing  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_hook_only_sends_events_and_the_router_decides`
- the one where a macro recording and a point pick both wait on Esc → the first Esc finishes the recording and the second cancels the pick; then right Ctrl + Alt + right Shift + Esc is the failsafe, and a lone Esc is the panic key  
  `Test: crates/sqyre-bridges/src/router/tests.rs::esc_goes_to_the_first_taker`
- the one where the panic key is Esc and a Pause waits on Esc → Esc resumes the Pause and the run goes on; with no Pause waiting, Esc stops it  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_pause_on_a_lone_esc_resumes_and_does_not_stop`
- the one where the panic key is F12 → F12 stops the run, Alt+F12 too, Ctrl+F12 and Shift+F12 (either side) do not; with no panic key, Esc, F12 and A stop nothing and the failsafe still does  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_panic_key_stops_only_without_ctrl_or_shift`
- the one where F12 is the panic key, a macro chord and a Pause's continue key, while a recording runs → the stop is up before the Pause sees F12; the chord and the recording still get it  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_stop_is_raised_before_the_wait_chords_and_recording_see_the_key`
- the one where a chord is saved as `ctrl+f1` and right Ctrl + F1 is pressed while recording → the macro fires and the recording saves `rctrl`; a chord saved as `rctrl+f1` fires from left Ctrl  
  `Test: crates/sqyre-bridges/src/router/tests.rs::right_ctrl_is_its_own_key_and_a_chord_matches_either_side`
- the one where Farm's hotkey is `mouse4` and that side button is pressed → Farm starts, and a recording still sees the button  
  `Test: crates/sqyre-bridges/src/router/tests.rs::mouse4_is_a_key_and_still_a_recorded_button`
- the one where an evdev hook sends a click with no spot and no motion → the recording and the point pick take the spot from the real pointer the UI reads  
  `Test: crates/sqyre-bridges/src/router/tests.rs::with_no_hook_motion_the_recorders_read_the_pointer`
- the one where Farm and Mine share ctrl+f1, Fish has f2 and the panic key is Esc → the desktop is offered Fish on f2, stop with no keys suggested, the failsafe chord, and record; with F12 as the panic key, stop suggests F12  
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::the_desktop_is_offered_unshared_hotkeys_stop_failsafe_and_record`
- the one where Farm's hotkey is mouse4 and Fish has f2 → the desktop is offered Fish, not Farm; with mouse4 as the panic key, stop suggests no keys
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::the_desktop_is_offered_unshared_hotkeys_stop_failsafe_and_record`
- the one where the desktop delivers Farm's hotkey and the hook sees the same keys → Farm fires once; once the desktop stops delivering, the hook fires it  
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::a_delivered_macro_fires_once_and_the_hook_skips_it`
- the one where the desktop delivers stop or the failsafe → the run stops, once per press, and the panic key still works through the hook  
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::stop_and_failsafe_raise_the_stop_and_the_hook_keeps_its_own`
- the one where the record shortcut is Ctrl+F9, A is typed, and Ctrl+F9 is pressed again → the recording holds only A, and letting go starts no other  
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::the_record_shortcut_starts_on_release_ends_on_press_and_records_neither`
- the one where the record shortcut is pressed while a key recorder is open → no recording starts  
  `Test: crates/sqyre-bridges/src/desktop_shortcuts/tests.rs::the_record_shortcut_starts_nothing_while_a_recorder_has_the_keys`
- the one where the record shortcut is pressed over a recording waiting for Add, during a run, or with no macro selected → nothing is recorded, the waiting recording is kept, and the status bar says why  
  `Test: crates/sqyre-app/src/macros/recording/tests.rs::the_record_shortcut_is_refused_where_a_recording_has_nowhere_to_go`

## Out of scope

- What each recorder does with its keys: [ui/recording-input.md](../ui/recording-input.md)
- The panic key setting itself: [ui/settings-preferences.md](../ui/settings-preferences.md)
- Focused-window Esc: [ui/surfaces.md](../ui/surfaces.md)
