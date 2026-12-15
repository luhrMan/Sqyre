# Playback input: keys, mouse and text

## Story

A run presses keys, moves and clicks the mouse and types text through the OS's own input, on every monitor.

## Rules

- Keys go out by native code: evdev codes through XTest on X11 and through the portal's EIS session on Wayland, the VK table through Windows' synthetic input (SendInput) on Windows.
- On X11 every input (keys, buttons, the wheel, the pointer and text) goes through capture's one registered XTest connection; nothing else opens an X connection for input.
- On Windows every input is one synthetic input event: keys by the VK table, buttons and the wheel as mouse events, text as Unicode units, so any character types on any layout.
- A press sends its key's or mouse button's down (Down), up (Up), or down then up (Tap).
- One Scroll action turns the wheel three notches, up or down.
- After each action the run waits the macro's global delay, then its mouse delay after a mouse press, a scroll or a move, or its keyboard delay after a key press or typed text.
- Type sends any character. On X11 a character the keyboard layout lacks is bound to a spare keycode for its one press. On Wayland a letter or digit is pressed through the portal (a capital inside Shift); any other character is typed over XWayland, which only reaches X11 windows.
- A missing X server is an error from the action that needs it, not from opening the input backend.

## Examples

- the one where a run moves, clicks, scrolls, presses a key, types and waits → the mouse delay follows the move, click and scroll, the keyboard delay the key and the text, and neither the wait  
  `Test: crates/next/sqyre-next-domain/src/action/meta.rs::the_delay_after_an_action_comes_from_the_action`  
  `Test: crates/next/sqyre-next-executor/src/run/tests.rs::the_delays_follow_each_action_by_its_kind`
- the one where a press says Down, Up or Tap → exactly the down, the up, or down-then-up goes out
  `Test: crates/next/sqyre-next-executor/src/input/tests.rs::a_press_sends_down_up_or_both_and_a_smooth_move_says_so`
- the one where DISPLAY names no server → opening the input backend still succeeds, and the first key press is what fails, from the action that needs it
  `Test: crates/next/sqyre-next-adapters/src/input/tests.rs::opening_input_needs_no_x_server_but_a_key_does`

## Out of scope

- Which key presses stop or pause a run: [global-keys.md](global-keys.md)
- Recording keys and the mouse: [ui/recording-input.md](../ui/recording-input.md)
