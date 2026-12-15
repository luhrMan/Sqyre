# Desktop marks: outlines and points drawn on the screen

## Story

While a recorder runs, Sqyre draws on the desktop itself: the search-area outline being dragged and the points a macro recording holds. They never take a click from the app underneath.

## Rules

- The search-area outline and the recorded-point markers are gold rectangles drawn by one surface per session: layer-shell surfaces on Wayland (X11 windows when the compositor has no layer-shell), X11 windows on X11, popups on Windows.
- Both are click-through and topmost, so markers show on Wayland as the outline does.

## Examples

- the one where a search area is rubber-banded, held, then released too small → four gold edges show once, the same rectangle again sends nothing, and the too-small release clears them  
  `Test: crates/next/sqyre-next-overlay/src/marks.rs::the_outline_sends_its_four_edges_once`
- the one where points are recorded, a thousand of them and then none → each point draws a gold square centered on it, capped at the marker limit, and clearing sends nothing
  `Test: crates/next/sqyre-next-overlay/src/marks.rs::markers_are_squares_on_the_points`

## Out of scope

- What each recorder does with its keys and clicks: [ui/recording-input.md](../ui/recording-input.md)
- Overlay buttons and the Quick Access hub: [overlay-buttons.md](overlay-buttons.md)
