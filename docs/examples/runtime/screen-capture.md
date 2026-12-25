# Screen capture: when the screen is recorded

## Story

Sqyre costs no power while it waits: the screen is recorded only while something needs it.

## Rules

- The screen is recorded for a run, for a look of a show-when-found button, for a preview or tool that shows the screen, for a recording or a pick, and while overlay buttons are being moved. Nothing else records it, an overlay button that only stands there included.
- A recording rests about two seconds after the last look, so that looks close together share one. The next look wakes it. There is no setting for it.
- A run, a recording, a pick and moving overlay buttons keep the recording up without a pause until they end, however they end.
- A look after a rest shows the screen as it is then, never a picture from before.
- While the recording rests the desktop's pointer is unknown, not taken as where it was last. Overlay buttons tell the pointer on them without it.
- With an overlay button up over a focused X11 window on a Wayland desktop without layer-shell (GNOME), the recording stays up: only it tells the pointer there.

## Examples

- the one where the last look was half a second ago, then two seconds → the recording is still up; it rests and its picture is dropped, and the next look wakes it  
  `Test: crates/sqyre-capture/src/linux/wayland/portal_pipewire/tests.rs::the_screen_is_recorded_only_until_nobody_looks_any_more`
- the one where a run searches, waits a long time and ends → the recording is up through the wait and rests at the end; a run that only types has nothing copied for it  
  `Test: crates/sqyre-capture/src/linux/wayland/portal_pipewire/tests.rs::a_held_screen_stays_on_and_is_copied_only_for_looks`
- the one where a run breaks off → it held the screen until then, and holds it no more  
  `Test: crates/sqyre-executor/src/run/tests.rs::a_run_holds_the_screen_until_it_ends_however_it_ends`
- the one where a point pick is armed, then cancelled with Esc → the screen is held for the pick only  
  `Test: crates/sqyre-overlay/src/recording.rs::the_screen_is_held_only_while_a_pick_follows_the_pointer`
- the one where the pointer is 10, 4 on a button at 1894, 527, at 100% and at 200% on COSMIC → it is at 1904, 531 and at 1915, 535 on the desktop  
  `Test: crates/sqyre-overlay/src/linux/wayland/mod.rs::a_point_on_a_button_is_that_far_from_its_corner_on_the_desktop`

## Out of scope

- An Android run that takes screenshots instead of recording ([waiting-actions.md](waiting-actions.md))
- What a search does with a frame ([search-detection.md](search-detection.md)) and when a button looks ([overlay-buttons.md](overlay-buttons.md))
