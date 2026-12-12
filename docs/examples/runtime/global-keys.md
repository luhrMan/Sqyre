# Global keys: Esc, failsafe, panic key, chords, modifier sides

## Story

While Sqyre is not focused, its global hook still sees every key; each press goes to exactly one taker, in one fixed order.

## Rules

- Every hook backend (X11 listen, Wayland evdev watch, Windows LL hook) only turns its native events into Sqyre keys and buttons; one router decides what they do.
- Esc goes to the first taker: macro recording, then screen-click recording, then an open popup (the hotkey chooser), then the failsafe chord (Esc+Ctrl+Alt+Shift, either side of each modifier), then the panic key.
- When a Pause waits on a lone Esc, Esc resumes it and does not stop the run. That is decided before the wait sees the key.
- A panic key other than Esc stops the run when pressed without Ctrl or Shift. With no panic key set, no single key stops a run (the failsafe still does).
- A stop or failsafe fires before the key reaches the continue wait, macro chords and macro recording.
- Right Ctrl is its own key, `rctrl`, like `rshift`, `ralt` and `rcmd`: every hook and the focused-window path report it as `rctrl`, so a recorder saves `rctrl` for it. A chord matches either side of a modifier, so a chord saved with `ctrl` still fires from right Ctrl (and a chord saved with `rctrl` from left Ctrl). The failsafe folds the sides too.
- Wayland evdev motion is relative counts, not desktop pixels, so the evdev hook sends no motion at all: macro recording and screen-click recording read the real pointer instead.

## Out of scope

- What each recorder does with its keys: [ui/recording-input.md](../ui/recording-input.md)
- The panic key setting itself: [ui/settings-preferences.md](../ui/settings-preferences.md)
- Focused-window Esc: [ui/surfaces.md](../ui/surfaces.md)
