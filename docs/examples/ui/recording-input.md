# Recording input

## Story

Macro-action, hotkey-chord, single-key, and screen-click capture each own their keys; and macro hotkeys stay suspended until that capture finishes. Which shell shortcuts wait for a recorder is in [keyboard-focus.md](keyboard-focus.md).

## Rules

- Macro-action (`MacroRecordBridge` / `MacroRecordUi`): Esc **stops** capture. Esc is absent from the event list and from the review actions. Hotkeys stay suspended while capture is armed; Esc finish and Cancel both resume.
- Key and hotkey record are one prompt (`ChordRecordUi`; `ChordRecordTarget::Key` records one key). It shows the chord last pressed — the keys down when a key last went down; for `Key`, only that newest key — and releasing keys keeps it. **Save** records it (disabled until something was pressed); **Cancel** saves nothing. Every key, Esc and Enter included, is recordable: only the buttons act. Suspend lasts from open until Cancel, or after Save until the chord is released (`WaitingRelease`).
- Right Ctrl is its own key, `rctrl`, like `rshift`, `ralt` and `rcmd`: every hook and the focused-window path report it as `rctrl`, so a recorder saves `rctrl` for it. A chord matches either side of a modifier, so a chord saved with `ctrl` still fires from right Ctrl (and a chord saved with `rctrl` from left Ctrl). The failsafe folds the sides too.
- Screen-click (`ScreenClickBridge`): Esc cancels the armed session (point, color, or search area) and yields no result. With `hide_app_during_recording`, the main window may hide while screen-click or macro-action capture is armed; `recording_suppresses_shell` then skips normal shell input. The overlay/grab owns the click (`set_grab_owns_input` also blocks hook clicks).
- Overlay macro buttons are cleared and the quick-access fan snaps shut while `screen_click` or `macro_record_bridge` is armed.

## Examples

- the one where macro-action capture receives `a` then Esc → recording stops, the event list has no Esc, and the review actions include `a` but not Esc  
  `Test: crates/sqyre-hotkeys/src/macro_record.rs::records_keys_until_esc`  
  `Test: crates/sqyre-hotkeys/src/macro_record.rs::esc_stops_recording`  
  `Test: crates/sqyre-ui/src/record/macro_record/mod.rs::macro_record_esc_finishes_resumes_and_omits_esc`
- the one where macro-action capture is cancelled → hotkeys resume, the UI closes, and no events remain  
  `Test: crates/sqyre-ui/src/record/macro_record/mod.rs::macro_record_cancel_resumes_hotkeys`
- the one where ctrl then ctrl+a are held and released → the prompt keeps ctrl+a; Save returns it and hotkeys resume  
  `Test: crates/sqyre-ui/src/record/chord.rs::released_chord_is_kept_until_save`
- the one where right Ctrl is pressed → the Linux, Windows and egui maps name it `rctrl`, and left Ctrl `ctrl`  
  `Test: crates/sqyre-hotkeys/src/continue_wait.rs::right_ctrl_is_its_own_key`  
  `Test: crates/sqyre-ui/src/record/egui_keys.rs::maps_common_record_keys`
- the one where a macro hotkey saved as ctrl+a is pressed with right Ctrl → it fires (and likewise a Pause continue chord)  
  `Test: crates/sqyre-hotkeys/src/macro_hotkeys.rs::ctrl_chord_fires_from_either_ctrl_key`  
  `Test: crates/sqyre-hotkeys/src/continue_wait.rs::wait_chord_saved_as_ctrl_fires_from_right_ctrl`
- the one where right Ctrl, Alt, Shift and Esc are pressed → the failsafe chord matches  
  `Test: crates/sqyre-domain/src/keys.rs::failsafe_folds_right_ctrl`
- the one where Esc is pressed in the record prompt → it stays open and records `esc`; Cancel saves nothing and hotkeys resume  
  `Test: crates/sqyre-ui/src/record/chord.rs::esc_is_recorded_and_cancel_dismisses`
- the one where single-key record sees `a` then `b` held → only `b` is saved  
  `Test: crates/sqyre-ui/src/record/chord.rs::key_target_keeps_the_newest_key`
- the one where nothing was pressed → Save does nothing  
  `Test: crates/sqyre-ui/src/record/chord.rs::save_waits_for_a_key`
- the one where Save is clicked with `a` still down → hotkeys stay suspended until `a` is released  
  `Test: crates/sqyre-ui/src/record/chord.rs::saved_chord_waits_for_release`
- the one where screen-click is armed (point, color, or search area) and Esc is pressed → the session cancels with no point, color, or area  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::esc_cancels_armed_session`
- the one where hide-during-recording is on and screen-click or macro-action capture is armed → the main window hides and the shell suppresses normal input; disarm shows it again; the setting off leaves the window up  
  `Test: crates/sqyre-app/src/app/run/mod.rs::armed_recording_may_hide_main_window`
- the one where the selection grab owns input → hook clicks stay blocked until explicitly allowed  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::grab_owns_input_flag_roundtrip`  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::allow_hook_clicks_keeps_grab_flag`
- the one where an enabled overlay button exists and screen-click or macro-action capture is armed → the hosted button list is cleared and the quick-access fan closes  
  `Test: crates/sqyre-app/src/shell/shortcuts.rs::armed_recording_clears_overlay_buttons`

## Out of scope

- Wait / move / tap / snap thresholds (Settings → Recording; runtime)
- Wayland / X11 grab implementation and overlay drawing
