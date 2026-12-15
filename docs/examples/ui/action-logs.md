# Action logs: what each action did

## Story

Each action's log is one list of what it did, attempt by attempt: its text, the images it looked at, and what it found, each find shown on its image and on the desktop.

## Rules

- A log is one list ([lists.md](lists.md)) in log order: text, image and find entries are rows, an image or item find with its thumbnail.
- Each attempt is a group; what came before the first attempt is "Start". Only Start and the latest attempt are open at first.
- An image is saved unmarked; the log draws its finds and marks on it wherever it is shown (a thumbnail, its tooltip, the zoom view), the hovered or selected find on top. Hovering a thumbnail shows it larger; clicking it opens the zoom view.
- Each find is a row under its finds line. Hovering it outlines it on the desktop ([desktop-marks.md](../runtime/desktop-marks.md)); selecting it keeps the outline.

## Examples

- the one where a run logs an attempt with a find → the Logs window shows the attempt's lines open, the find row pins on click, collapsing the attempt hides its lines, and Clear empties the log  
  `Test: crates/next/sqyre-next-app/src/lib.rs::logs_window_sections_finds_and_clear`

## Out of scope

- How a run writes its log (see [search-detection.md](../runtime/search-detection.md))
