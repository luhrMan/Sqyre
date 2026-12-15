# Data Editor forms: running program, collections, and overlay buttons

## Story

The program form identifies a bound app with one icon, and the folder opens that process path in the platform file manager.

A collection picks out parts of the catalog: an atlas collects search areas and points from the active resolution bucket, and a search-area cell pick collects cells of one search area's grid. Editing a collection changes only the collection; what it refers to stays in the catalog.

An overlay button belongs to a program and starts one macro; how it is named after that macro and follows it is in [entities.md](entities.md).

## Rules

### Running program

- The running-program row has one leading icon. A loaded process icon is that icon; otherwise it is the window glyph. Clicking it opens the window picker.
- The folder glyph is shown only when a process path is set. Its tooltip is that path.
- Clicking the folder opens the file manager at the tooltip path. A directory opens itself. A file opens the folder that contains it; Windows Explorer selects the file.
- On Android the tooltip path is the app package. The folder opens that package's system App info screen.

### Atlas members

- The add list includes every search area and every point in the active bucket that is not already a member, including 1×1 areas.
- Edit opens Search Areas for a search-area member and Points for a point.
- A disabled member ([lists.md](lists.md)) is skipped by neighbor arrows.
- Delete removes that member from the atlas draft. The search area or point remains.

### Search-area cells

- The grid is the search area's rows and columns over its saved example image. A name click on a search area still selects the whole rectangle; the grid control opens the cell picker.
- Left click adds a cell and left drag unions the dragged rectangle with the selection; right click removes a cell and right drag subtracts the rectangle.
- A drag works on the selection from when the pointer went down ([surfaces.md](surfaces.md)): shrinking the rectangle drops only cells that belonged to the larger preview.
- Each selected cell paints its own selection stroke inside the cell.

### Masks

- A circle mask's base and height, and a rectangle mask's radius, are unused ([fields.md](fields.md#unused-fields)): hidden, not checked, kept.
- While a mask has an image, the image is the mask and every shape setting is unused: hidden, not checked, kept. Removing the image falls back to the shape settings as they were. No kind is stored on the mask saying which it is.

### Overlay buttons

- Overlay buttons are stored in their program.
- New Overlay Button picks the first macro without a button in the selected program; when every macro has one, nothing is created and the banner says so.
- Choosing another macro in the form renames the button. Choosing a macro that already has a button in that program is a rename onto a taken name ([entities.md](entities.md)).
- The Quick Access Hub is a button in the General program. It is created with General and can be disabled.

## Examples

### Overlay buttons

- the one where General has no hub yet (and a tampered one later) → seeding creates the hub with its locked brand face, re-seeding restores that face while keeping its stored position, and ordinary button creation still refuses the hub's name  
  `Test: crates/next/sqyre-next-persist/src/op/apply/tests.rs::the_hub_seeds_through_the_door_and_creation_still_refuses_its_name`

## Out of scope

- Launching the executable itself
- Choosing a different path than the one stored on the program
- Saved images for points
- A second grid that is not on the search area
- Stroke kind on other grids
- How Image Search, OCR, and Find Pixel treat the saved set (see [IMAGE_SEARCH.md](../../IMAGE_SEARCH.md))
