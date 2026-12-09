---
name: search-timing-consistency
description: >-
  Keep Sqyre Image Search, OCR, and Find Pixel extremely consistent and
  efficient — shared wait/retry shell, cache reuse, and stable timing steps.
  Use when editing search, match, OCR, find-pixel, wait-until-found, search
  cache, PreparedTemplate, SearchPrep, log_timing, capture_search_buf, or
  detection branches; when optimizing search latency or running/editing
  benches; or when search kinds diverge in behavior or timings.
---

# Search timing consistency

Prioritize **identical control flow across detection kinds** and **no wasted work per attempt**. Searches are a hot path; inconsistency or redundant capture/match work is a product bug.

**Behavioral SoT:** [`docs/examples/runtime/search-detection.md`](../../../docs/examples/runtime/search-detection.md) — wait modes, region default, dirty-bit, frame-token reuse, no second shell. This skill is how/measure, not a second acceptance list.

## Scope

| Layer | Path | Role |
|-------|------|------|
| Shared shell | `crates/sqyre-executor/src/search/common.rs` | resolve → capture → wait/repeat → branch |
| Image | `crates/sqyre-executor/src/search/image.rs` | template match (+ caches) |
| OCR | `crates/sqyre-executor/src/search/ocr.rs` | preprocess + recognize |
| Pixel | `crates/sqyre-executor/src/search/pixel.rs` | color/peak scan |
| Match engine | `crates/sqyre-match` | `PreparedTemplate`, `SearchPrep`, FFT/direct |
| Cache | `crates/sqyre-vision/src/search_cache.rs` | blurred template / mask / prepared |

Detection kinds: **Image Search**, **OCR**, **Find Pixel**. Treat them as one product surface.

## Consistency (non-negotiable)

1. **Route through `run_detection_shell`** — do not invent a private wait/repeat loop in one kind.
2. **Capture via `capture_search_buf`** — same miss policy: resolve/capture failure → log + empty/miss so wait can retry; do not abort the macro.
3. **Wait timeout → one final search** — after `wait_until_found` / `wait_while_found` times out, re-run `try_once` once (shell already does this). Keep that contract.
4. **Same defaults** — `DetectionCtx` wait/repeat intervals default to `100` ms on desktop and `500` ms when unset on Android, unless the action config overrides via `WaitTilFoundConfig`.
5. **Backoff only in `retry_until`** — interval doubles up to `min(interval*5, 2000)`. Repeat loops use a fixed interval. Do not copy backoff into one kind only.
6. **Dirty-bit / fresh** — after input that may change the screen (`mark_capture_dirty` → `take_capture_fresh`), the next search may request a new frame; clean nested searches and OCR/Find Pixel one-shots may crop the cache. All wait/repeat recaptures request a newer frame. Product rule: “recapture when the screen may have changed; reuse when it hasn’t.” Portal token details stay here — do not fork per-kind always-fresh stacks.
7. **Frame-token skip** — equal capture tokens for the same rect mean byte-identical pixels; kinds must reuse via `FrameMemo` instead of re-matching. Do not remove that memo path.
8. **Interruptibility** — sleeps go through `interruptible_sleep`; check `stop_flag` / `check_stopped` on long match work. Never block stop on a search.
9. **Hit application** — outputs, highlights, and branch children go through `apply_detection_hits` / shared helpers. No kind-specific coordinate side effects.
10. **Region-first** — blank detection actions use `DEFAULT_SEARCH_AREA` (`General~Monitor 1 Center Square`, 25% centered). Prefer smaller areas over full-desktop polls; do not “fix” defaults back to full monitor.

When adding a search feature: implement once in `common.rs` (or shared match/cache APIs), then wire all three kinds. Divergent behavior needs an explicit comment **and** tests in `crates/sqyre-executor/src/search/tests/` for each kind affected.

## Efficiency (hot path)

Every wait/repeat poll is a full attempt. Minimize work **per attempt** and **across attempts**.

| Do | Don't |
|----|-------|
| Reuse `get_cached_blurred_template` / `get_cached_image_mask` / `get_cached_prepared_template` | Reload/blur/prepare the same icon every poll |
| Build one `SearchPrep` per search frame (`prepare_search`) and pass it into all variant matches | Re-derive search prep per template variant |
| Match with `*_with_prepared` / preblurred APIs | Call raw `match_template` in the executor hot path |
| Parallelize independent variant jobs (`rayon`) when already the pattern | Serialize variant matches without a measured reason |
| `clear_search_cache()` when a macro run finishes (`app::run`) | Grow unbounded process cache across runs |
| Rely on `clear_search_cache` → `clear_match_scratch` for Rayon FFT TLS | Leave full-screen DFT buffers in worker TLS across runs |
| Keep pipeline image clones behind `log_images_enabled()` | Clone full frames for logs on every attempt |
| Prefer smaller search areas / early exits on stop | Full-desktop search + ignore `stop_flag` mid-parallel |
| Reuse `FrameMemo` when frame token + rect match | Re-run OCR/match on an unchanged capture |

`sqyre-match` perf budgets are load-bearing (see `testing`); fix the path (FFT vs direct, packing, prep reuse).

## Measuring

Same machine, release builds, before vs after: `make bench` on the unchanged tree → change → `make bench` again and compare medians. Debug runs, single samples, and `perf_budget_secs` tests are not measurements; report median + spread.

- **Run benches alone.** Never alongside another bench, `make test`, a build, or subagents compiling — they compete for CPU and the numbers are invalid.
- **Never game the benches.** Do not shrink inputs, cut iterations/sample counts, drop cases, or otherwise edit bench sources to show a speedup; improve the library code. A bench-source change needs its own justification, separate from the optimization.
- **Suspicious speedups are bugs until proven otherwise.** A large or input-size-independent gain usually means work was skipped. Confirm behavior is unchanged (`make test`, outputs match the old path) before reporting it.
- **Benches are independent of caches.** `search_cache`, `PreparedTemplate`, and `SearchPrep` reuse must not leak between iterations unless the bench is explicitly measuring the warm path; measure cold and warm separately.
- **No `RUSTFLAGS` / `target-cpu=native`** when measuring; use the Makefile targets as-is.
- **Use the existing harness** (`make bench` criterion benches); do not write ad-hoc timing loops.
- **Hot-path refactors are measured too.** Refactors in `sqyre-match`, `sqyre-vision`, or `sqyre-executor/src/search/` need a before/after `make bench` run with no regressions, not just passing tests.

## Timing instrumentation

Use `exec.log_timing(action_id, step, elapsed)` / `timed_step` — never `println!` / `tracing` / ad-hoc diag spam on the search hot path.

**Stable step names** (keep strings identical so logs compare across runs):

| Kind | Steps |
|------|--------|
| Shared capture helper | `capture` (inside `capture_search_buf`; nested within Image's `capture+preprocess`) |
| Image | `capture+preprocess`, `match`, `wait`, `apply` |
| OCR | `preprocess`, `recognize`, `wait`, `apply` |
| Pixel | `scan`, `wait`, `apply` |
| Action wrapper | `dispatch`, `post-delay`, `total` (from `run.rs`) |

- Time the **meaningful phases**, not every micro-helper.
- Per-variant `match_ms` in image search is fine for detailed logs; the aggregate step remains `match`.
- Do not rename steps casually — that breaks log comparison and user muscle memory.

When investigating slow searches: read action-log timing lines first (see `debug-from-logs`), then profile the phase that dominates (`capture` vs `match` vs `recognize`).

## Change checklist

Before landing search-related edits:

- [ ] All affected kinds still share wait/repeat/timeout/final-attempt behavior
- [ ] No new per-attempt disk load / blur / prepare that the cache should own
- [ ] `SearchPrep` / `PreparedTemplate` still reused where variants share a frame
- [ ] Timing step names unchanged (or all call sites + docs updated together)
- [ ] `crates/sqyre-executor/src/search/tests/` covers the behavior (wait retry, timeout final search, cache hit) when control flow or caching changes
- [ ] Stop/interrupt still responsive during match loops

## Anti-patterns

- Forking wait logic into `image.rs` / `ocr.rs` / `pixel.rs`
- Treating capture failure as hard `Err` that skips wait-until-found
- Skipping the post-timeout final search
- Re-blurring templates every poll
- Logging every frame/attempt with `diag::note` on the hot path
- Kind-specific interval/backoff “tuning” that makes one search feel different
- Adding a second cache beside `search_cache.rs`
- Adding a second wait/search stack beside `run_detection_shell`
