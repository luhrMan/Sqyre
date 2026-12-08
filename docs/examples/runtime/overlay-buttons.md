# Overlay buttons click, dismiss, and tip the same on every desktop

## Story

Floating overlay buttons behave the same on X11, Wayland layer-shell, and Windows: a click lands once, the hub fan closes on an outside click, and the tooltip sits on the right monitor.

## Rules

- Press arms; release over the same button performs the action decided at press; release elsewhere cancels.
- The action is decided at press: stop the run when a macro is running and press-to-stop is on; ignore a press on the busy button; otherwise fire the button's macro.
- Two hub toggle (or dismiss) clicks queue a single entry.
- Opening the fan arms outside-click dismiss on every backend; a left press outside all hub chrome collapses the fan.
- The tooltip shows on the monitor under the button's centre and refreshes when its text or UI scale changes.
- Satellites are placed against the current hub position whatever order the specs arrive in.

## Examples

- the one where the fan opens on any backend → outside-click dismiss is armed, and the click that opened it does not count; closing disarms it  
  `Test: crates/sqyre-overlay/src/host_core.rs::opening_the_fan_arms_outside_dismiss_and_closing_disarms_it`
- the one where a button is hidden mid-press → its hover and armed press are dropped  
  `Test: crates/sqyre-overlay/src/host_core.rs::hiding_a_button_clears_its_hover_and_armed_press`

## Out of scope

- Right-click context menu on Wayland and the hotkey chooser on Windows (follow-up)
- Android overlay buttons (own host)
- Hub fan layout and travel (see [../ui/quick-access.md](../ui/quick-access.md))
