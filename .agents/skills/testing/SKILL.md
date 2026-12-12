---
name: testing
description: >-
  Apply Sqyre testing conventions for headless CI, deterministic behavior,
  coverage floors, doctests, Windows CI, and performance budgets. Use when
  writing or changing tests, inline cfg(test) modules, benchmarks, production
  behavior that needs regression coverage, nextest configuration, or coverage
  and performance gates.
---

# Testing

- **Two trees.** Frozen old + new `crates/next` + kept; `structure/README.md`. `make check` / `make test` run workspace tests in both trees. New `architecture.rs` locks I24, no egui in app, no static dyn, no disallowed-methods overrides outside permitted sites, no disallowed features, no normal test-support. Behavior changes in either tree cite an Example Map rule shared by both; old bug fixes require a case new must pass. Kept additions require new-tree adapter tests only when `sqyre-next-adapters` uses them. No crate-specific test run replaces `make check` + `make test`. `make windows`, `make android-check`, Windows MinGW CI; `make fmt`.
- **Headless first.** CI has no display/session. Use `NullCapturer`, `NullHotkeys`, and executor `test_support` (`RecordingBackend`, `RecordingCapturer`); never require X11, Wayland, portals, or `/dev/input`. Offscreen software wgpu (lavapipe) is allowed for `egui_kittest` tests (nextest `gpu` group). Linux graphical session-dependent checks are `#[ignore = "reason"]` (see `sqyre-probe/tests/linux_desktop_parity.rs`) and run manually; ignored Windows action checks run in Windows CI as described below.
- **Layout.** Private logic: inline `#[cfg(test)] mod tests`. Public API / cross-crate flows: `crates/<crate>/tests/`. Search control-flow/cache changes get cases in `crates/sqyre-executor/src/search/tests/` (`image.rs`, `ocr.rs`, `pixel.rs`, `collection.rs`, `cache.rs`, `hits.rs`; shared fixtures in `mod.rs`—see `search-timing-consistency`).
- **Test the layer that changed.** Pure crates (`sqyre-domain`, `-serialize`, `-validate`, `-persist`, `-executor`) get unit tests with every behavior change.
- **Parsers/codecs.** YAML codec and `sqyre_domain::varref` grammar changes extend the existing `proptest!` round-trip properties. Decoding user-supplied `db.yaml` returns `Err`, never panics, on malformed or deeply nested input.
- **Determinism.** No real sleeps; assert on recorded `sleep:N` events or use bounded polling. Seed randomness. Never add nextest retries or `#[ignore]` to hide a flake—fix it. Sole carve-out: the `gpu` test group (lavapipe `docs_screenshots` / `ui_interaction`) has `retries = 2` in `.config/nextest.toml` because software-GL screenshot runs can flake under load; all other tests must pass first try.
- **Coverage floors are load-bearing.** `scripts/coverage-floors.json` (`make coverage-floors`) is never lowered to land a change; add tests. OS crates are intentionally ungated.
- **Perf budgets.** `perf_budget_secs` in `sqyre-match` is a coarse wall-clock guard (debug ×10); never loosen it. Measure real regressions with before/after `make bench` runs on the same machine.
- **Doctests.** nextest skips them; keep doc examples ` ```text ` or `no_run` unless `cargo test --doc` runs them.
- **Windows CI** (`test-windows`, MSVC) runs workspace clippy + full nextest, then `scripts/windows/smoke.ps1` against the built exe and the ignored `sqyre-app --test windows_actions` (every desktop action against a WinForms fixture; `--run-ignored only`). Gate Linux-only tests with `#[cfg(target_os = "linux")]`; kittest/docs harnesses must not open the real screen capturer (`PreviewTooltipCache::without_capture`).
- Benches stay local-only (`make bench`); `clippy --all-targets` keeps them compiling. Measurement rules (run alone, no gaming, cache independence, no `RUSTFLAGS`): `search-timing-consistency` → Measuring.
