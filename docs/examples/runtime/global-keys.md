# Global keys: Esc, failsafe, panic key, chords, modifier sides

## Story

While Sqyre is not focused, its global hook still sees every key; each press goes to exactly one taker, in the same order on X11, Wayland and Windows.

## Rules

- Every hook backend (X11 listen, Wayland evdev watch, Windows LL hook) only turns its native events into Sqyre keys and buttons; one router decides what they do.
- Esc goes to the first taker: macro recording, then screen-click recording, then an open popup (the hotkey chooser), then the failsafe chord (Esc+Ctrl+Alt+Shift, either side of each modifier), then the panic key.
- When a Pause waits on a lone Esc, Esc resumes it and does not stop the run. That is decided before the wait sees the key.
- A panic key other than Esc stops the run when pressed without Ctrl or Shift. With no panic key set, no single key stops a run (the failsafe still does).
- A stop or failsafe fires before the key reaches the continue wait, macro chords and macro recording.
- Right Ctrl is its own key, `rctrl`, like `rshift`, `ralt` and `rcmd`: every hook and the focused-window path report it as `rctrl`, so a recorder saves `rctrl` for it. A chord matches either side of a modifier, so a chord saved with `ctrl` still fires from right Ctrl (and a chord saved with `rctrl` from left Ctrl). The failsafe folds the sides too.
- Wayland evdev motion is relative counts, not desktop pixels, so the evdev hook sends no motion at all: macro recording and screen-click recording read the real pointer instead.

## Examples

- the one where the panic key is Esc and nothing takes it → the run stops  
  `Test: crates/sqyre-hotkeys/src/router.rs::esc_stops_a_run_when_it_is_the_panic_key`
- the one where the panic key is off → Esc stops nothing  
  `Test: crates/sqyre-hotkeys/src/router.rs::esc_does_nothing_without_a_panic_key`
- the one where the panic key is F9 → F9 stops the run, Right Ctrl+F9 does not  
  `Test: crates/sqyre-hotkeys/src/router.rs::another_panic_key_stops_unless_ctrl_or_shift_is_held`
- the one where macro recording is armed → Esc ends the recording and the run keeps going  
  `Test: crates/sqyre-hotkeys/src/router.rs::macro_recording_takes_esc_before_the_panic_key`
- the one where a point recording is armed → Esc cancels it and the run keeps going  
  `Test: crates/sqyre-hotkeys/src/router.rs::screen_click_takes_esc_before_the_panic_key`
- the one where the hotkey chooser is open → it takes Esc and the run keeps going  
  `Test: crates/sqyre-hotkeys/src/router.rs::an_open_popup_takes_esc_before_the_panic_key`
- the one where Ctrl, Right Alt, Shift and Esc are held → the failsafe fires, not the panic key  
  `Test: crates/sqyre-hotkeys/src/router.rs::the_failsafe_chord_fires_the_failsafe_not_the_panic_key`
- the one where a Pause waits on Esc → Esc resumes it and nothing stops  
  `Test: crates/sqyre-hotkeys/src/router.rs::esc_resumes_a_pause_on_esc_instead_of_stopping`
- the one where Ctrl+K is a macro's chord → pressing it starts that macro  
  `Test: crates/sqyre-hotkeys/src/router.rs::a_chord_fires_its_macro`
- the one where right Ctrl is pressed → the Linux, Windows and egui maps name it `rctrl`, and left Ctrl `ctrl`  
  `Test: crates/sqyre-capture/src/linux/x11/record.rs::right_ctrl_is_its_own_key`  
  `Test: crates/sqyre-ui/src/record/egui_keys.rs::maps_common_record_keys`
- the one where a macro hotkey saved as ctrl+a is pressed with right Ctrl → it fires (and likewise a Pause continue chord)  
  `Test: crates/sqyre-hotkeys/src/macro_hotkeys.rs::ctrl_chord_fires_from_either_ctrl_key`  
  `Test: crates/sqyre-hotkeys/src/continue_wait.rs::wait_chord_saved_as_ctrl_fires_from_right_ctrl`
- the one where right Ctrl, Alt, Shift and Esc are pressed → the failsafe chord matches  
  `Test: crates/sqyre-domain/src/keys.rs::failsafe_folds_right_ctrl`
- the one where the mouse moves on Wayland → the evdev hook sends nothing, so no recorder sees mouse counts as a position  
  `Test: crates/sqyre-hotkeys/src/linux_evdev.rs::relative_motion_sends_nothing`

## Out of scope

- What each recorder does with its keys: [ui/recording-input.md](../ui/recording-input.md)
- The panic key setting itself: [ui/settings-preferences.md](../ui/settings-preferences.md)
- Focused-window Esc: [ui/keyboard-focus.md](../ui/keyboard-focus.md)
