---
name: verify-new-code
description: >-
  Verify newly written or changed Sqyre code with the canonical quality gates.
  Use after Rust, build, packaging, dependency, UI, Wayland, or Windows changes;
  before declaring implementation work done or opening a PR; and when deciding
  which conditional coverage, generated-source, or platform checks apply.
---

# Verify newly written code

**Two trees.** Frozen old `sqyre-*`, new `crates/next/sqyre-next-*`, kept crates; `structure/README.md`. Both trees: `make check`, `make test`, `make next`, `make fmt`. `make check` / `make test` are workspace-wide. I24 no new→old, no new→kept except `sqyre-next-adapters`, no old/kept→new; egui only `sqyre-next-ui` / `sqyre-next-overlay`. No test-support on normal deps. Per commit `make windows` + `make android-check`; Windows MinGW CI. New crate checks `architecture.rs`, `cargo deny`, clippy `crates/next/clippy.toml`, `#![forbid(unsafe_code)]`.

After writing or materially changing Rust, build, or packaging files, run from the workspace root, in order:

1. `make fmt`
2. `make check`
3. `make test`

Use these canonical Make targets rather than ad-hoc Cargo commands so feature flags, doctests, lint checks, and CI-specific steps match the project. All must exit 0 before saying the work is done or opening a PR. On failure, fix the cause and re-run from `make fmt`. Do not silence Clippy with broad `#[allow]` or weaken workspace lint policy.

## Conditional checks

Also run when relevant:

- Dependencies / `Cargo.lock` changed → `make machete` **and** regenerate `scripts/linux/packaging/flatpak/cargo-sources.json` with `generate-cargo-sources.sh`; CI's `check-cargo-sources.sh` is not part of `make check`.
- `sqyre-app` UI changed → update or open the relevant Example Map under `docs/examples/ui/`; enumerate the **dynamic states** touched (hover tooltips, popups/menus, keyboard focus, drag, persisted sizes) and add a headless test per new/changed green. `layout_sweep` only covers static clipping. Use `egui-interaction-testing` and `example-mapping`.
- `sqyre-app` spacing tokens / shared layout constants changed → state how Android and narrow viewports were verified, or flag them unverified.
- Code in a crate listed in `scripts/coverage-floors.json` → `make coverage-floors`.
- `portal-capture` / Wayland code → use the Linux Make targets that enable portal code; a plain `cargo build/clippy -p sqyre-app` is insufficient.
- Windows-only code (`win_*`, `#[cfg(windows)]`) → `make windows`, or state it was not compiled.

The final summary names which gates ran and their result, plus any blocker.

Skip only for docs/Markdown/rule-only edits, read-only investigation, or when the user explicitly waives it.
