# Plan 04: one image-search pipeline

Status: planned. Findings: S5. Invariants: I8. Scope: `sqyre-vision`,
`sqyre-match`, `sqyre-executor/src/search/`, `sqyre-app/src/native/match_engine.rs`,
`sqyre-app/src/overlay/gate_match.rs`, `sqyre-ui/src/host/match_engine.rs`.
Behavior maps: [`docs/examples/runtime/search-detection.md`](../docs/examples/runtime/search-detection.md),
[`docs/examples/ui/image-search-targets.md`](../docs/examples/ui/image-search-targets.md).
Skill: `.agents/skills/search-timing-consistency`.

Depends on plan 02 (`RunOptions` carries close-match distance and variant
exit).

## Why

Finding H of `structural-duplication.md` added
`sqyre_vision::match_template_file` so Image Search and Match Check share the
inner call. The work around that call is still written three times:

| Step | Executor Image Search (`search/image.rs`) | Match Check (`native/match_engine.rs`) | Overlay gate (`overlay/gate_match.rs`) |
|------|------|------|------|
| Blur kernel and blurred search | `:236` | `:16-18` | `:43-44` |
| Prepared search (`prepare_search`) | yes | no | when full scale (`:52`) |
| Template + mask load, scale | via `match_template_file` (`:950`) | via `match_template_file` | `prepare_template` + `match_template_with_prepared` directly (`:87-124`) |
| Peaks, clustering, close-match distance | `find_peaks_for_method` + `cluster_points` | `find_peaks_for_method` | its own |
| Search-area resolve and clamp | executor resolver | caller | `resolve_search_area` + `clamp_search_rect` (`:33-37`) |

The overlay gate was not in finding H at all. A template can show as found in
Match Check, hide an overlay button, and still miss in a run (or the
reverse), because blur, scaling, preparation and peak rules can differ.
Every matching fix has to be made in three places.

## Decisions

- **`sqyre_vision::search`**: one function from inputs to hits.

  ```rust
  pub struct SearchInput<'a> {
      pub region: &'a RgbImage,           // already cropped and clamped
      pub targets: &'a [TemplateRef<'a>], // path, mask, variant id
      pub settings: SearchSettings,       // blur, scale %, method, flip, tolerance
      pub limits: SearchLimits,           // close-match distance, variant exit early
  }
  pub struct SearchOutput { pub hits: Vec<Hit>, pub maps: Option<Vec<MatchMap>> }
  ```

  `maps` is filled only when asked (Match Check draws the whole map).
- Search-area resolution and clamping happen once, through the
  `CoordinateResolver` port the catalog already implements for the executor,
  plus `clamp_search_rect`. The gate and Match Check use that port instead of
  calling `resolve_search_area` themselves.
- The function lives in `sqyre-vision` (it already depends on `sqyre-match`
  and owns the caches). No new trait: the UI's `MatchEngine` host trait
  becomes a thin call to it in the app.

## Steps

1. **Parity test first.** A fixture region + template set where the three
   paths are run as today and their hit lists compared. Expect differences;
   record them in the test as the drift being removed.
2. **`SearchInput` / `SearchOutput` / `search`** in `sqyre-vision`, built from
   the executor's current code (the one with the most behavior and tests).
   Move-only from `search/image.rs` where possible.
3. **Executor uses it.** `match_one_variant` and the variant loop call
   `search`; executor tests unchanged.
4. **Match Check uses it.** `native/match_engine.rs` becomes request →
   `SearchInput` → `search` with maps on.
5. **Overlay gate uses it.** `gate_match.rs` builds `SearchInput` from the
   gate's settings and calls `search`. Any behavior change from step 1's
   record gets a rule in `overlay-buttons.md` / `search-detection.md`.
6. **Parity test asserts equality** across all three.
6a. **Only vision reaches match (compile check for I8).** Move `ImageBuf`
   (the frame type the executor, OCR and logs pass around) from
   `sqyre-match` to `sqyre-ports` (move-only; `sqyre-match` gains its first
   `sqyre-ports` edge, which points down); the executor's
   `MatchError` source becomes vision's search error (`#[from]`, plan 08).
   Drop `sqyre-match` from the executor's and app's dependencies; make
   vision's blur, prepare and peak wrappers `pub(crate)` so `search` is its
   only matching entry point; add the `cargo deny` rule
   `{ crate = "sqyre-match", wrappers = ["sqyre-vision"] }`. A fourth
   orchestration then fails `make check` (deny) or does not compile
   (visibility). This replaces plan 09's grep for `blur_image` /
   `prepare_search` / `find_peaks_for_method`.
7. **Bench.** `make bench` for the search path before and after
   (`search-timing-consistency` skill); the overlay gate polls, so its cost
   per tick must not grow.

## Tests

- The parity test (step 1 → step 6).
- Existing executor search tests unchanged.
- Coverage floor for `search_cache` (56.7) should rise; add a floor for the
  new `search` module.

## Risks

- The overlay gate may have been tuned to skip `prepare_search` for speed.
  Keep that as a `SearchSettings` option chosen by the same rule everywhere
  (full scale or not), not by caller.

## Done when

- Blur → scale → prepare → match → peaks exists once (I8), and only
  `sqyre-vision` depends on `sqyre-match` (`cargo deny`).
- The parity test passes and is cited from `search-detection.md`.
