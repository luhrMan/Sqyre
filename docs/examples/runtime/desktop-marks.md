# Desktop marks: outlines and points drawn on the screen

## Story

While a recorder runs, Sqyre draws on the desktop itself: the search-area outline being dragged and the points a macro recording holds. Every platform draws them the same way, and they never take a click from the app underneath.

## Rules

- The search-area outline and the recorded-point markers are gold rectangles drawn by one surface per session: layer-shell surfaces on Wayland (X11 windows when the compositor has no layer-shell), X11 windows on X11, popups on Windows.
- Both are click-through and topmost, so markers show on Wayland as the outline does.

## Examples

- the one where a search area is dragged and then dropped → the surface shows the outline's four edges once per new rectangle and hides them on clear  
  `Test: crates/sqyre-capture/src/marks.rs::the_outline_sends_its_four_edges_once`
- the one where a macro recording holds points → each point gets a square centered on it, long recordings are sampled to the cap, and clearing hides them  
  `Test: crates/sqyre-capture/src/marks.rs::markers_are_squares_on_the_points`

## Out of scope

- What each recorder does with its keys and clicks: [ui/recording-input.md](../ui/recording-input.md)
- Overlay buttons and the Quick Access hub: [overlay-buttons.md](overlay-buttons.md)
