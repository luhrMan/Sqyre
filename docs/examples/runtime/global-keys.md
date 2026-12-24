# Global keys: Esc, failsafe, panic key, chords, modifier sides

## Story

While Sqyre is not focused, its global hook still sees every key; each press goes to exactly one taker, in one fixed order.

## Rules

- The hook runs from when Sqyre opens until it quits, so macro hotkeys, the panic key and every recorder work without anything else being used first. If it cannot start or it stops early, the status bar says hotkeys and key recording are off, and why.
- Every hook backend (X11 listen, Wayland evdev watch, Windows LL hook) only turns its native events into Sqyre keys and buttons; one router decides what they do.
- Esc goes to the first taker: macro recording, then screen-click recording, then an open popup (the hotkey chooser), then the failsafe chord (Esc+Ctrl+Alt+Shift, either side of each modifier), then the panic key.
- When a Pause waits on a lone Esc, Esc resumes it and does not stop the run. That is decided before the wait sees the key.
- A panic key other than Esc stops the run when pressed without Ctrl or Shift. With no panic key set, no single key stops a run (the failsafe still does).
- A stop or failsafe fires before the key reaches the continue wait, macro chords and macro recording.
- Right Ctrl is its own key, `rctrl`, like `rshift`, `ralt` and `rcmd`: every hook and the focused-window path report it as `rctrl`, so a recorder saves `rctrl` for it. A chord matches either side of a modifier, so a chord saved with `ctrl` still fires from right Ctrl (and a chord saved with `rctrl` from left Ctrl). The failsafe folds the sides too.
- Wayland evdev motion is relative counts, not desktop pixels, so the evdev hook sends no motion at all: macro recording and screen-click recording read the real pointer instead.

## Examples

- the one where no hook runs at all: plain key and pointer events go into one router → a chord fires its macro, the panic key stops the run, a lone move does nothing  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_hook_only_sends_events_and_the_router_decides`
- the one where a macro recording, a point pick and the chooser all wait on Esc → the first Esc finishes the recording, the second cancels the pick, the third goes to the chooser; then right Ctrl + Alt + right Shift + Esc is the failsafe, and a lone Esc is the panic key  
  `Test: crates/sqyre-bridges/src/router/tests.rs::esc_goes_to_the_first_taker`
- the one where the panic key is Esc and a Pause waits on Esc → Esc resumes the Pause and the run goes on; with no Pause waiting, Esc stops it  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_pause_on_a_lone_esc_resumes_and_does_not_stop`
- the one where the panic key is F12 → F12 stops the run, Alt+F12 too, Ctrl+F12 and Shift+F12 (either side) do not; with no panic key, Esc, F12 and A stop nothing and the failsafe still does  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_panic_key_stops_only_without_ctrl_or_shift`
- the one where F12 is the panic key, a macro chord and a Pause's continue key, while a recording runs → the stop is up before the Pause sees F12; the chord and the recording still get it  
  `Test: crates/sqyre-bridges/src/router/tests.rs::a_stop_is_raised_before_the_wait_chords_and_recording_see_the_key`
- the one where a chord is saved as `ctrl+f1` and right Ctrl + F1 is pressed while recording → the macro fires and the recording saves `rctrl`; a chord saved as `rctrl+f1` fires from left Ctrl  
  `Test: crates/sqyre-bridges/src/router/tests.rs::right_ctrl_is_its_own_key_and_a_chord_matches_either_side`
- the one where an evdev hook sends a click with no spot and no motion → the recording and the point pick take the spot from the real pointer the UI reads  
  `Test: crates/sqyre-bridges/src/router/tests.rs::with_no_hook_motion_the_recorders_read_the_pointer`

## Out of scope

- What each recorder does with its keys: [ui/recording-input.md](../ui/recording-input.md)
- The panic key setting itself: [ui/settings-preferences.md](../ui/settings-preferences.md)
- Focused-window Esc: [ui/surfaces.md](../ui/surfaces.md)
