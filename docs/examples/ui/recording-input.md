# Recording input

## Story

Macro-action, hotkey-chord, single-key, and screen-click capture each own their keys; and macro hotkeys stay suspended until that capture finishes. Which shell shortcuts wait for a recorder is in [surfaces.md](surfaces.md).

## Rules

- Macro-action capture: Esc **stops** capture. Esc is absent from the event list and from the review actions. Hotkeys stay suspended while capture is armed; Esc finish and Cancel both resume.
- Key and hotkey record are one prompt; single-key record records one key. It shows the chord last pressed — the keys down when a key last went down; for single-key record, only that newest key — and releasing keys keeps it. **Save** records it (disabled until something was pressed); **Cancel** saves nothing. Every key, Esc and Enter included, is recordable: only the buttons act. Suspend lasts from open until Cancel, or after Save until the chord is released.
- Screen-click capture: Esc cancels the armed session (point, color, or search area) and yields no result. With Hide app during recording on, the main window may hide while screen-click or macro-action capture is armed, and the shell then skips normal input. The overlay or grab owns the click, and the global hook's clicks are blocked too.
- A chord or color recorded from an action editor goes back to the form that started it: an action's form, Add Action's defaults, or the record review. If two started one, the later one gets it and the other stops waiting. A recording no editor started (the toolbar's macro hotkey record) goes to the selected macro's hotkey, never into an open draft. A failed color sample shows its error on the form that asked.
- Overlay macro buttons are cleared and the quick-access fan snaps shut while screen-click or macro-action capture is armed.

## Examples

- the one where a point pick is armed and the grab reports a press at (50, 60) → the pick finishes there, the grab disarms, and input returns to the hook  
  `Test: crates/next/sqyre-next-overlay/src/recording.rs::the_grab_feeds_the_bridge_and_disarms_when_the_pick_finishes`

## Out of scope

- Wait / move / tap / snap thresholds (Settings → Recording; runtime)
- Wayland / X11 grab implementation
- Which key a modifier side is and how chords match it: [../runtime/global-keys.md](../runtime/global-keys.md)
- The outline and point markers drawn while recording: [../runtime/desktop-marks.md](../runtime/desktop-marks.md)
