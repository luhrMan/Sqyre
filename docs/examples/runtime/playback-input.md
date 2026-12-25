# Playback input: keys, mouse and text

## Story

A run presses keys, moves and clicks the mouse and types text through the OS's own input, on every monitor.

## Rules

- Keys go out by native code: evdev codes through XTest on X11 and through the portal's EIS session on Wayland, the VK table through Windows' synthetic input (SendInput) on Windows.
- On X11 every input (keys, buttons, the wheel, the pointer and text) goes through capture's one registered XTest connection; nothing else opens an X connection for input.
- On Windows every input is one synthetic input event: keys by the VK table, buttons and the wheel as mouse events, text as Unicode units, so any character types on any layout.
- As a run starts it lets go of the pointer and of any mouse button Windows still reads as down, so the click or chord that started the run is not part of it. A button that is not down is sent nothing. The app window keeps drawing meanwhile: only the run waits, half a second at most, for the buttons to read as up. X11, Wayland and Android have nothing to let go of.
- On Windows, input and captures use physical pixels on every monitor, whatever its scale.
- A press sends its key's or mouse button's down (Down), up (Up), or down then up (Tap).
- One Scroll action turns the wheel three notches, up or down.
- After each action the run waits the macro's global delay, then its mouse delay after a mouse press, a scroll or a move, or its keyboard delay after a key press or typed text.
- Type sends any character. On X11 a character the keyboard layout lacks is bound to a spare keycode for its one press. On Wayland a letter or digit is pressed through the portal (a capital inside Shift); any other character is typed over XWayland, which only reaches X11 windows.
- A missing X server is an error from the action that needs it, not from opening the input backend.

## Examples

- the one where a run moves, clicks, scrolls, presses a key, types and waits → the mouse delay follows the move, click and scroll, the keyboard delay the key and the text, and neither the wait  
  `Test: crates/sqyre-domain/src/action/meta.rs::the_delay_after_an_action_comes_from_the_action`  
  `Test: crates/sqyre-executor/src/run/tests.rs::the_delays_follow_each_action_by_its_kind`
- the one where a press says Down, Up or Tap → exactly the down, the up, or down-then-up goes out
  `Test: crates/sqyre-executor/src/input/tests.rs::a_press_sends_down_up_or_both_and_a_smooth_move_says_so`
- the one where a macro is launched from the toolbar, a hotkey or an overlay button → the mouse is let go of once, before the run's thread starts, and that thread waits for it before the first action
  `Test: crates/sqyre-app/src/run/tests.rs::a_launch_clears_the_mouse_then_settles_before_the_run`
- the one where the buttons read as up at once, at the third look, or never → the run waits not at all, 20 ms, or gives up after 500 ms and starts
  `Test: crates/sqyre-input/src/desktop.rs::a_settle_ends_when_ready_and_gives_up_after_half_a_second`
- the one where DISPLAY names no server → opening the input backend still succeeds, and the first key press is what fails, from the action that needs it
  `Test: crates/sqyre-app/tests/input_open.rs::opening_input_needs_no_x_server_but_a_key_does`

## Out of scope

- Which key presses stop or pause a run: [global-keys.md](global-keys.md)
- Recording keys and the mouse: [ui/recording-input.md](../ui/recording-input.md)
