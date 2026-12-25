# Plan: a mask is its shape, not an image

Status: approved 2026-12-25. Step 2 is built, with the rule of step 1 in
`sqyre-domain` (`mask.rs`). Left, once the form layout work is committed: the
preview reading that rule, the percentages as whole numbers, and steps 3 and 4's
Data Editor half. Until then a percentage that is no number counts as 50 in a
search, as the preview draws it, and a mask's image is still kept but no search
reads it.

## Goal

A mask is a rectangle or a circle, and every image search applies it. Mask
images go: picking, removing, storing and reading them.

## How it was before step 2

- **Searches use only the image.** Image Search (`sqyre-executor`,
  `detect/image.rs`), Match Check (`sqyre-app`, `data/tools.rs`) and an overlay
  button's "show when found" (`sqyre-overlay`, `gate_poll.rs`) each ask
  `RunCatalog::mask_file`. A mask without an image searches unmasked.
- **Only the preview reads the shape** (`sqyre-ui`, `widgets/mask.rs`). The app
  and `data-editor-forms.md` both say searches fall back to it; they do not.

So removing the images alone would leave masks doing nothing. The shape has to
reach the search first.

## Decisions

| # | Question | Decided |
|---|---|---|
| 1 | May a mask's percentages hold `{variables}`? | No: whole numbers, 0 to 100. Match Check and overlay buttons have no variables to read, and the preview shows 50 for them. |
| 2 | What is a circle's radius a percentage of? | The image's shorter side, as the preview draws it. The field's help says width; the help changes. |
| 3 | What if a mask leaves nothing of the image to look for? | The item is not searched and the reason is logged. Match Check shows the reason. |
| 4 | What happens to files already in `images/masks/`? | They stay on disk, unread. Nothing is converted or deleted. |

## Steps

Each step ends with `make fmt`, `make check` and `make test` passing, in its own
commit.

### 1. One rule for what a mask covers

- Move the preview's geometry (`MaskShapeParams`, `shape_keeps_pixel`) from
  `sqyre-ui` to `sqyre-domain`, beside `Mask`. The preview calls it there.
- Make the five percentages whole numbers with a 0 to 100 range (decision 1),
  and correct the radius help (decision 2).

### 2. Searches apply the shape

- `SearchInput::mask`, in `sqyre-ports` and `sqyre-vision`, takes the shape in
  place of a path. `sqyre-vision` draws it at the icon's size and flips it with
  the icon, using the existing `flip_mask_u8`.
- The prepared-icon cache is keyed by the shape, so an edited mask takes effect
  on the next search.
- Image Search, Match Check and the overlay gate read the item's mask from the
  program they already hold.
- A mask that leaves nothing follows decision 3.
- Goes: `RunCatalog::mask_file`, `mask_missing`, the mask file cache and its
  gate, `get_cached_image_mask`, `mask_as_u8`, `resize_mask`.
- Goes too: `match_template_file` (`template_match.rs`), the second search path
  only tests and benchmarks call. It reads mask files, so it would otherwise
  have to be rewritten. Its callers move to `search`.

### 3. Remove the images

- **Saved data (`sqyre-persist`, `sqyre-domain`):** `Op::set_mask_image`,
  `Change::SetMaskImage`, `Library::mask_file`, and the mask kind's file layout.
  Renaming, duplicating or deleting a mask then moves no files.
- **Data Editor (`sqyre-app`):** Pick mask image, Remove mask image and its
  prompt, the mask half of the image picker, and the loaded mask image.
- **Mask editor (`sqyre-ui`):** the image branch and its scrim. The shape fields
  always show. The preview over an item's icon stays.

### 4. Docs

- `ui/data-editor-forms.md`, `ui/entities.md` and `ui/surfaces.md` lose mask
  images. The shape rules go in `runtime/search-detection.md`. These map edits
  land in the commit that changes the behaviour.
- `docs/IMAGE_SEARCH.md`: what a mask does.
- `CHANGELOG.md`, in 3.0, which is not released yet: masks are shapes only, and
  searches now apply them. The version stays 3.0.

## Tests

- A table over rectangle and circle, inverse or not, flipped or not: a search
  finds an icon whose covered part differs on screen, and misses it when the
  kept part differs.
- The same mask gives the same answer in Image Search, Match Check and an
  overlay button.
- An edited mask is used by the next search.
- A mask that leaves nothing is reported and not searched.
- Removed: the tests for picking, replacing and removing a mask image.

## Risks

- **Results change.** An item that names a shape-only mask is searched unmasked
  today. Afterwards the mask counts, so tolerances may need another look.
- **Speed.** The fast path is prepared only for unmasked icons. Compare a masked
  and an unmasked search with `make bench` before and after step 2.

## Checks

`make fmt`, `make check`, `make test`, `make coverage-floors`, `make windows`
and `make android-check`. By hand: one masked item in Match Check, in a macro
run, and in an overlay button's "show when found".
