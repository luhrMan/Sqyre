---
paths:
  - "crates/sqyre-vision/**"
  - "crates/sqyre-match/**"
  - "crates/sqyre-executor/src/detect/**"
  - "crates/sqyre-executor/src/detect.rs"
---

# Image search, Find Pixel and OCR

Read first: `docs/examples/runtime/search-detection.md` (the rules) and `docs/IMAGE_SEARCH.md` (the user's view).

- Every template search runs the one `search` in `sqyre-vision/src/search.rs`. Only `sqyre-vision` depends on `sqyre-match` (I8).
- **Parallelism:** the executor's `detect/image.rs` runs jobs at once on Rayon. Code below it stays serial when already on a pool worker (`on_rayon_worker`, `rayon::current_thread_index`), and row-parallel otherwise. Do not nest a `par_iter`. Do not hold a lock or a build gate across one: the pool can deadlock.
- **Results do not depend on scheduling:** the serial and the parallel path give the same hits in the same order. Test both.
- **Caches:** `search_cache.rs` is process-global, capped by bytes, and trusts an entry without `stat`. Everything that changes the cached value is in its key. `TemplateSearch::forget` empties the caches and the per-worker scratch; a new cache or thread-local buffer must be emptied there too.
- `VisionSearch` keeps regions by pixel buffer identity, capped by bytes, and lets one go once nobody else holds its pixels. Pass on the capture's shared buffer, and one cut of a cell for all items, not a copy for each.
- Matching follows OpenCV (`crates/sqyre-match/tests/opencv_templmatch.rs`), and OCR its golden files. Do not change an expected value to make a test pass; ask.
- A speed claim needs `make bench` numbers from before and after. Never loosen `perf_budget_secs`.
