# Image Search

An Image Search looks for the icons of your **items** inside a **search area**, then runs the actions inside it once for each find. The centre of the find is saved in two variables, `foundX` and `foundY` unless you name others.

![Image Search overview](images/image-search-overview.png)

## Items

Items are kept in the Data Editor, each under a program:

| Field | What it does |
|-------|--------------|
| **Icon variants** | The pictures looked for. An item can have several |
| **Mask** | A rectangle or circle left out of every icon when matching. An **Inverse** mask keeps only that part |
| **Rows** / **Cols** | How many grid cells the item covers. Used only when you search chosen cells |
| **Stack max** | The most of the item one cell holds, given to your macro as `StackMax` |
| **Tags** | Let an Image Search pick the item by tag |

In the action, choose what to look for in either way, or both:

- **Items:** the items you pick, or a `{variable}` that holds one item per line. The picker lists the macro's variables below the items.
- **Tags:** every item that has all the included tags and none of the excluded ones. The items are looked up when the search runs, so one you add later is found too. An excluded tag never drops an item you picked yourself.

## Search area

A search area is a rectangle on one of your monitors, with a grid of **Rows** and **Cols**. An Image Search looks in the whole area or in some of its cells.

![A whole area, or some of its cells](images/image-search-area-types.svg)

| Written as | Searches |
|------------|----------|
| `Game~Bag` | The whole area |
| `Game~Bag@1,1-2,2` | A block of cells, from row 1, column 1 to row 2, column 2 |
| `Game~Bag@1,1+1,3+2,2` | Single cells |

You don't have to type these: pick the cells in the action's form, or right on the screen.

A new Image Search looks in `General~Monitor 1 Center Square`, a square in the middle of your first monitor that covers a quarter of it. A smaller area is searched faster.

## Searching chosen cells

With cells chosen, each item is looked for in every block of cells its **Rows** and **Cols** cover. The icon must lie inside that block; one that sits across the edge of two blocks is not found.

![Where an item is looked for in 2×2 chosen cells](images/image-search-placements.svg)

A block an item is found in is taken. Items after it, and other places for the same item, skip every block that touches a taken cell.

![A find claims its cells](images/image-search-cell-occupation.svg)

So the order of the items can matter. They are taken by name, A to Z, unless you change **Sort by** under Advanced:

| Sort by | Order |
|---------|-------|
| **Name** | A to Z, or Z to A |
| **Footprint** | Larger items first, or smaller ones |
| **Tags** | By your **Tag priority** |
| **Manual** | As you arrange them |

**Then** sets the direction, and the order of items that tie. If small items claim cells that belong to a large one, sort by **Footprint**.

## Icon variants

An item's icons are tried in the order of their names. With **Variant exit early** on, the first one found ends the search for that item. The setting is on by default, in Settings → General, under Advanced.

![Icon variants, tried by name](images/image-search-variants.svg)

With chosen cells, this counts for each block on its own: finding one icon in a cell doesn't stop another from being found in the next. In a whole area it counts for the area, so once one icon is found, the item's other icons are not looked for. Turn the setting off if several looks of one item can be on the screen at once.

## Matching

**Tolerance** is how closely the screen must match an icon. It starts at 0.95; 1 is a perfect match. Lower it when an icon is missed, and raise it when something else is found.

These are under Advanced:

| Field | What it does |
|-------|--------------|
| **Blur** | Softens the screen and the icons before matching, which helps with noise and small differences |
| **Match scale** | Matches at a lower resolution, which is faster and less exact |
| **Method** | How a match is scored. Keep **Default** unless you have a reason not to |
| **Plane flip** | Looks for the icons mirrored |

With the **Difference** method, a lower score is better and 0 is a perfect match, so **Tolerance** works the other way round: use a small value, such as 0.05.

To try an item against an area without running a macro, use **Match Check** in the Data Editor.

## Waiting

Image Search, OCR and Find Pixel wait in the same way. **Wait mode** is one of:

| Wait mode | What happens |
|-----------|--------------|
| **Once** | Looks once |
| **Until appears** | Looks until something is found, then runs its actions |
| **Until disappears** | Looks until nothing is found, then runs **Else** |
| **Repeat until found** | Runs **Else** after each look that finds nothing. Once something is found, runs its actions and ends |
| **Repeat while found** | Runs its actions after each look that finds something. Once nothing is found, runs **Else** and ends |

- **Wait seconds** is the time limit. Leave it empty for none. When a wait runs out of time, it looks one last time and goes by what it sees.
- **Interval ms**, under Advanced, is the pause between looks. Left empty, it is 100 ms on a computer and 500 ms on Android.
- **Max iterations**, under Advanced, is the most looks a repeat makes. Left empty, it is the **Loop limit** in Settings.

## What happens with the finds

The actions inside run once for each find, row by row from the top left. Change that under **Match order**, in Advanced. A Break inside ends the rest of the finds.

For each find, these variables are set:

| Variable | Holds |
|----------|-------|
| `foundX`, `foundY` | The centre of the find |
| `ItemName`, `VariantName` | The item, and which of its icons was found |
| `Rows`, `Cols`, `StackMax` | The item's own values |
| `ImagePixelWidth`, `ImagePixelHeight` | The size of the icon |

After the last find, `foundX` and `foundY` go back to the first one, so an action after the search can use them.

To move the mouse to each find, put a **Mouse Move** to `General~Image Search Reference` inside the search. That point's X and Y are `{foundX}` and `{foundY}`.

![From a find to the mouse](images/image-search-found-to-move.svg)

When nothing is found, `foundX` and `foundY` are cleared and the actions in **Else** run. Turn on **Add else** in the action's form to have one.

## When something is not found

Open the action's log. For each icon it says how many were found, and the best score beside the tolerance it needed, such as `best 0.912 vs 0.950`.

- **The best score is just short:** lower **Tolerance** a little, or save the icon again from the screen.
- **The best score is far off:** the search may be looking in the wrong place. Take a picture of the search area with **Screen Cap** in the Data Editor, and check the area and its monitor.
- **Part of the icon changes,** such as a number on it: give the item a **Mask** that leaves that part out.
- **The item has no icon to look for:** add one in the Data Editor.
