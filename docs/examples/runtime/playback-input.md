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

- the one where a run presses PageUp, Insert, numpad 0, Cmd and right Ctrl on X11 → each goes out by its evdev code  
  `Test: crates/sqyre-input/src/linux.rs::x11_keys_go_out_by_evdev_code`
- the one where a run on X11 right-clicks, scrolls down, moves to (-5, 40) and types "A!é" → XTest gets the click, three wheel notches, the warp and each character as is  
  `Test: crates/sqyre-input/src/linux.rs::x11_mouse_and_text_go_through_xtest`
- the one where a run on Wayland types "aA!é" → `a` and `A` (inside Shift) go through the portal; `!` and `é` are typed over XWayland  
  `Test: crates/sqyre-input/src/linux.rs::wayland_types_letters_by_portal_and_the_rest_over_xwayland`
- the one where a run on Windows right-clicks, scrolls up and types "é" and an emoji → the right button's down and up events, three wheel notches, and the characters as Unicode units (the emoji's surrogate pair pressed together)  
  `Test: crates/sqyre-input/src/desktop.rs::windows_mouse_and_text_events`
- the one where X11 types "a", "A", "!", "é" and "€" on a US layout → `a` on its key, `A` and `!` with Shift, `é` (AltGr only) and `€` (absent) bound to the first empty keycode  
  `Test: crates/sqyre-capture/src/linux/x11/input.rs::a_char_is_pressed_on_its_key_or_bound_to_a_spare_one`

- the one where a run moves, clicks, scrolls, presses a key, types and waits → the mouse delay follows the move, click and scroll, the keyboard delay the key and the text, and neither the wait  
  `Test: crates/next/sqyre-next-domain/src/action/meta.rs::the_delay_after_an_action_comes_from_the_action`

## Out of scope

- Which key presses stop or pause a run: [global-keys.md](global-keys.md)
- Recording keys and the mouse: [ui/recording-input.md](../ui/recording-input.md)
