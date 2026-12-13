# Overlay buttons, Quick Access hub, and hotkey chooser

## Story

Floating overlay buttons: a click lands once, the Quick Access hub fans its satellites on the monitor without overlap and closes on an outside click, the tooltip sits on the right monitor, and macros that share a chord are offered in one chooser.

## Rules

### Pressing

- Every overlay target (button, hub, menu row) follows [../ui/surfaces.md](../ui/surfaces.md), including that an outside press closes an open fan or menu. A press on a menu title does nothing.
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

### Hotkey chooser

- the one where Farm and Mine are both `ctrl+f1` on press, Fish is `ctrl+f1` on release, and Farm is queued twice → one group offers Farm and Mine, Fish is its own group, Farm shows once  
  `Test: crates/next/sqyre-next-bridges/src/pending/tests.rs::macros_sharing_a_chord_and_trigger_are_one_group`
- the one where Sell has no hotkey and Gone is not in the library → both start directly, by name, not through the chooser  
  `Test: crates/next/sqyre-next-bridges/src/pending/tests.rs::macros_without_a_hotkey_start_directly`

## Out of scope

- Right-click context menu on Wayland and the hotkey chooser on Windows (follow-up)
- Android overlay buttons (own host)
- Overlay relocate editor mode (Data Editor)
- Recording suppressing the hub (see [../ui/recording-input.md](../ui/recording-input.md))
- Chord recording (see [../ui/recording-input.md](../ui/recording-input.md))
