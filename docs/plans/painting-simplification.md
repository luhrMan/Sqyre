# Plan: simplify painting

Status: done (2026-12-10), except the manual X11 check of Phase B (24-bit
faces on an X11 session without a compositor). Steps 7–9 landed as one commit
(the new face made the old painter dead code) and steps 12–13 likewise;
Phase A also removed sqyre-vision's `gray_to_rgb`, which only the OCR
overlay used. Scope: run-log image marks
(`crates/sqyre-executor/src/log_draw.rs`, `search/{image,ocr}.rs`,
`crates/sqyre-ui/src/action_logs_ui`), the overlay CPU rasterizer
(`crates/sqyre-overlay/src/raster.rs`, `linux/x11/paint.rs`), and
image-over-rect painting in `crates/sqyre-ui` (preview tooltip, data editor
preview, collection-cell picker, match check, screen pick).

## Why

Sqyre paints in three places: egui in `sqyre-ui`, a CPU rasterizer for native
overlay windows, and the executor, which draws boxes into run-log pixels. The
waste is where they overlap:

- **Run-log boxes are painted twice.** `draw_rect_rgb` bakes red match boxes
  (`search/image.rs:589`) and green OCR word boxes (`search/ocr.rs:271`) into
  a cloned image, and `crop_match_preview` bakes one into every crop. The same
  rectangles are also logged as `LogFind` / `ImageAnnotation`, which the UI
  strokes again with egui (`finds.rs::stroke_find_rect`, `zoom.rs`). Each
  search clones its image just to draw on it, and baked boxes cannot follow
  the theme, highlight, or stay crisp when zoomed.
- **The overlay has two face rasterizers.** `rasterize` (Linux 24-bit
  windows) and `rasterize_argb` (every backend) walk the same rounded-rect
  SDF; `InkMode::{Fill, Mask, Over}` then needs three blend functions
  (`blend`, `stamp_ink`, `stamp_over`) plus `stamp_mode` to pick one.
- **Image→screen mapping is hand-rolled five times:** `image_to_content`
  (`match_check/inner/mod.rs`), `marker_scale` (`preview_tooltip/paint.rs`),
  `find_rect_on_display` and `mark_at` (`action_logs_ui/finds.rs`),
  `screen_pick.rs`, and the cell math in `pickers/collection_cell.rs`.
  `emath::RectTransform` already does this both ways and is unused.
- **The grid overlay is painted twice:** `data_editor/preview.rs`
  (`paint_grid_overlay_painter`) and `preview_tooltip/paint.rs` (area marker
  with `grid`) are near line-for-line copies, and `collection_cell.rs`
  derives the same cell rects a third way (`paint_cell_selection_painter`,
  `cell_at`).

## Decisions

- Run-log images are stored **unmarked**. Every mark is data (`LogFind`
  context rect or `ImageAnnotation`) and only the UI paints it.
- Log marks are visible **at rest**, not only on hover: an image row and the
  zoom view stroke every find and annotation on that image in its resting
  colour; the hovered / pinned find is stroked in the highlight colour on
  top. (Today the at-rest marks come from the baked pixels.)
- Colours come from theme tokens; the executor no longer picks `[255, 40, 40]`
  / `[40, 220, 80]`.
- The overlay paints **one** premultiplied ARGB face. A 24-bit X11 window
  uses that buffer unpremultiplied, with its Bounding taken from alpha
  (`shape_rects_from_alpha`, `SHAPE_ALPHA_MIN`).
- Image↔screen mapping goes through `egui::emath::RectTransform`; grids go
  through one `CellGrid` type.
- Out of scope: native windows keep fontdue glyph and text drawing (they
  cannot use egui), and no `tiny-skia` rasterizer replaces `raster.rs`.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behaviour changes.
- Every behaviour change updates its Example Map rule and adds the cited
  headless test in the same commit (`map_citations.rs` checks citations).
- Overlay changes that touch X11 24-bit windows get a manual check on an X11
  session without a compositor (`./bin/sqyre-dev`); Windows `win.rs` is
  checked by the Windows CI job.

## Phase A — Run-log marks are data, not pixels

1. **Example Map.** In `docs/examples/ui/action-logs.md`, replace "An image
   row shows a thumbnail with the hovered / pinned find marks" with the
   at-rest rule above, and add examples:
   - the one where an image search logs two matches → the thumbnail and the
     zoom view each stroke both match rects; hovering one find highlights
     only it.
   - the one where OCR logs words → each word rect is stroked at rest and
     click-inspectable in the zoom view.
   - the one where a match crop is logged → the crop shows the match rect.
2. **UI paints resting marks.** In `action_logs_ui`, the image row strokes
   `finds_for_image(..)` plus `image.annotations` in the resting token colour,
   then `find_marks_for_image(..)` (hovered / pinned) in the highlight colour.
   The zoom view already gathers all marks; give it the same two-tone stroke.
   One shared `stroke_marks(painter, display, image_size, marks, hot)` helper
   serves both. Tests: kittest/paint tests counting stroked rects at rest and
   on hover. The executor still bakes boxes at this point, so this commit is
   additive.
3. **Crops carry their mark.** `crop_match_preview` stops drawing its box
   and returns the crop plus the match rect in crop pixels; the image search
   logs that rect as an `ImageAnnotation` on the crop (`label` = the find's
   target, `screen` = the find's desktop rect). Update
   `log_draw.rs::crop_match_preview_draws_box` into a test that the crop is
   unmarked and the annotation rect is right.
4. **Image search stops baking.** Drop `item_overlay` and its
   `draw_rect_rgb` loop in `search/image.rs`; the step image is built from
   `search_raw` directly (no extra clone). `local_boxes` → `LogFind` is
   unchanged. Tests in `search/tests/image.rs` assert the logged step image
   equals the capture and the find rects are unchanged.
5. **OCR stops baking.** In `search/ocr.rs`, keep the `gray_to_rgb` /
   `processed` image but drop the `draw_rect_rgb` loop; annotations already
   cover every word. Test in `search/tests/ocr.rs`.
6. **Delete the drawing helpers.** Remove `draw_rect_rgb`, `put_rgb`, and
   the `pub use` in `sqyre-executor/src/lib.rs`. `log_draw.rs` keeps only
   conversion, scaling, and cropping.

## Phase B — One overlay face rasterizer

7. **Opaque output from the ARGB face.** Add
   `raster::opaque_from_argb(&mut [u8])`: unpremultiply RGB, keep alpha for
   the Bounding. Test: for an opaque `bg`, an opaque face matches the old
   `rasterize` inside the shape; for `bg[3] == 0`, the alpha mask covers the
   border ring and ink exactly as `InkMode::Mask` did (compare
   `shape_rects_from_alpha` output on both, before deleting the old path).
8. **Switch X11 to it.** `x11/paint.rs::paint_button` always calls
   `rasterize_argb`, then `opaque_from_argb` when `!btn.argb`.
   `busy_shape_alpha` builds on `rasterize_argb` the same way. Manual X11
   check: idle face, hover, busy spinner union, and the union→chrome shrink
   (no ghost S, no corner flecks).
9. **Delete the old path.** Remove `rasterize`, `InkMode`, `stamp_mode`,
   `stamp_ink`; ink drawers (`blit_glyph`, `draw_brand_mark`,
   `draw_spinner`, `stamp_spinner`) lose their `mode` argument and always
   composite source-over.
10. **One blend.** Tip and chooser painting (`fill_rounded_panel`,
    `blit_coverage`) switch from `blend` to the source-over function on their
    opaque canvas (identical result when the destination alpha is 255);
    delete `blend`. Existing `tip_tests` and chooser tests must pass
    unchanged.

## Phase C — One image↔screen mapping

11. **`RectTransform` everywhere.** Replace `image_to_content`,
    `marker_scale`, `find_rect_on_display`, the pointer→image math in
    `mark_at`, and the mapping in `screen_pick.rs` with
    `RectTransform::from_to(image_rect, display)` (and `.inverse()` for
    pointer hits). Mechanical; one commit per file is fine. Existing tests
    (`search_area_outline_sits_outside_and_blinks_off`, the finds and match
    check tests) must pass unchanged.

## Phase D — One cell grid

12. **Add `CellGrid { rect, rows, cols }`** beside `widgets/image_view.rs`
    with `cell_rect(row, col)` (1-based), `cell_at(pos)`, and
    `paint_lines(painter, stroke)` (interior lines plus outside frame). Move
    the `cell_at` tests from `collection_cell.rs` onto it.
13. **Use it.** `preview_tooltip/paint.rs` area-with-grid and
    `data_editor/preview.rs::paint_grid_overlay_painter` both call
    `paint_lines`; each keeps its own stroke and blink gate.
    `collection_cell.rs` uses `cell_rect` / `cell_at`. Existing
    `selected_cell_stroke_stays_inside_cell` and grid-marker tests must pass
    unchanged.

## Order and size

Phases are independent; do them A → B → C → D. A and B change what users
see and carry the risk (A: mark visibility in the logs window; B: X11 24-bit
faces). C and D are refactors with no behaviour change. Rough net change:
A −120 lines executor / +60 UI, B −150, C −60, D −40.

## Questions

- Hand-painted action icons (`icons/action.rs`: image-search lens, mouse
  drag, grid) could become Phosphor glyphs, leaving only the keycap and maybe
  the mouse-button icon custom-drawn. That is a visual design call: keep the
  vector icons, or switch? Deferred; not part of phases A–D.
