# Agent guide

Sqyre is a Rust Cargo workspace (egui desktop automation app + Android); the repo may still be named Squire. Full workflow: [`docs/DEVELOPING.md`](docs/DEVELOPING.md). Do not add a second implementation language or dual-build stack.

## Layout

- `crates/sqyre-app` — GUI binary → `./bin/sqyre`; brand SVGs in `crates/sqyre-ui/assets/`, packaging icons in `crates/sqyre-app/assets/icons/`
- Libs: `sqyre-domain`, `-ui`, `-serialize`, `-persist`, `-validate`, `-match`, `-vision`, `-ports`, `-capture`, `-executor`, `-hotkeys`, `-input`, `-overlay`, `-update`
- Android: `sqyre-android` (only JNI crate) + Kotlin shell in `android/` → `make android`; see [`docs/ANDROID.md`](docs/ANDROID.md)
- Tools: `sqyre-probe` (capability probe → `./bin/sqyre-probe`)
- OCR models: `assets/ocr-models/` embedded into the binary via `include_bytes!` (fetched by `make ocr-models`, not committed; compile-time input)

## Build

- `make` (debug) / `make release` → `./bin/sqyre`; `make dev` = release opts without LTO; `make help` lists all targets.
- Release artifacts: `make appimage` / `flatpak` / `windows` (Desktop devcontainer) and `make android` (Android devcontainer).
- Linux `make` builds add `--features portal-capture` (Wayland); plain `cargo build/clippy -p sqyre-app` skips that code.
- Toolchain pinned in `rust-toolchain.toml`; edition 2021. New shared deps go in `[workspace.dependencies]` (`default-features = false` when defaults are heavy) and must pass `cargo deny` and `make machete`. Features unify workspace-wide — native-only deps via target `cfg`.

## Two trees until switch-over

The owner-approved rewrite in [`structure/README.md`](structure/README.md) keeps two trees:

- **Frozen old tree.** `sqyre-domain`, `-serialize`, `-validate`, `-persist`, `-ports`, `-executor`, `-ui`, `-app`, `-overlay`. Only real bug fixes; each adds an Example Map example the new tree must pass too. An old test that checks a map the new tree has changed is deleted, not kept red. No new dependencies or API changes for the rewrite.
- **New tree.** `crates/next/sqyre-next-*`, binary `sqyre-next`; `sqyre-next-app`, `-ui`, `-overlay`, `-executor`, `-persist`, `-domain`, `-ports`, `-bridges`, `-adapters`, `-serialize`, `-validate`, `-fields-derive`, `-theme`. Final form only; no backwards compatibility inside the new tree. `make next`; `make check` / `make test` cover both trees. `crates/next/clippy.toml` adds stricter renderer, egui, env and spawn locks.
- **Kept crates.** `sqyre-capture`, `-input`, `-hotkeys`, `-android`, `-match`, `-vision`, `-update`, `-probe`. Additive API the adapters need only; nothing the old tree uses changes.
- **I24.** No new crate depends directly on an old one. No new crate except `sqyre-next-adapters` depends on a kept crate. Only `sqyre-next-adapters`, never an old or kept crate, maps kept types; no new crate depends on an old one. No old or kept crate depends on a new one. egui is limited to `sqyre-next-ui` / `sqyre-next-overlay` in the new tree. New crates `#![forbid(unsafe_code)]` unless FFI; no features except `test-support` / `sandbox`; normal deps never activate `test-support`. `architecture.rs`, `cargo deny`, clippy and diff-quality enforce the locks.
- Per commit, `make fmt && make check && make test`, `make windows`, `make android-check`; Windows adds a MinGW CI job; both trees are built and tested. **Switch-over** is the named dual-tree exception, not a general dual code path.

## Essentials

- Done means `make fmt && make check && make test` pass on the tip (`.agents/skills/verify-new-code`).
- Ask before consequential guesses about goals, scope, approach, destructive actions, or missing inputs. Infer trivial choices from project conventions, batch concrete questions early, and treat unanswered Example Map **Questions** as blocking unless explicitly deferred.
- No backwards compatibility: change APIs, call sites, schemas, and migrations directly; no shims, aliases, deprecations, dual code paths, or legacy-only defaults. Preserve old behavior only when the user explicitly requests it.
- No exceptions to a shared rule: when a case doesn't fit a uniform pattern (an excluded type, a skipped test case, a special-case branch, an `#[allow]`), first find why and change the code so it fits, usually by splitting the concept that doesn't fit. Only when that is impossible, stop and ask the user, naming the exception and why it can't fit. Never grant one silently in code, tests, or docs.
- Platform code uses `#[cfg(...)]` modules, never platform APIs inside `if cfg!(...)`. One OS-neutral public surface (`OsCapturer`, `OsWindowFocuser`); shared OS-neutral logic lives beside platform files (`.agents/skills/cross-platform`).
- Crate arrows stay downward: UI/executor use ports traits; do not grow `SqyreApp` / catalog / settings hubs when a narrower type works (`.agents/skills/crate-boundaries`).
- Library errors use `thiserror`; no `anyhow`, `Box<dyn Error>`, or `Result<_, String>` in new/touched APIs; see [`crates/AGENTS.md`](crates/AGENTS.md).
- Diag via the `sqyre_ports` façade; run logs via executor—not `println!` / `tracing`. Never log restore tokens, typed text, or clipboard contents; see [`crates/AGENTS.md`](crates/AGENTS.md).
- Headless CI: tests must not need a display, portal, or `/dev/input` (`.agents/skills/testing`).
- Git: author/committer is the repo owner; no AI/tool attribution, trailers, or co-authors in commits, branches, or PRs.

## Detailed guidance

Universal policies live in this file and nested `AGENTS.md` files. Shared skills live in [`.agents/skills/`](.agents/skills/) and are discovered by both Cursor and OpenCode; machine-specific skills such as Git identity remain local and gitignored:

| Topic | File |
|-------|------|
| Example Maps (UI/runtime behavior SoT) | [`docs/examples/README.md`](docs/examples/README.md), `.agents/skills/example-mapping` |
| Crate layering, hubs, capture/diag | [`crates/AGENTS.md`](crates/AGENTS.md), `.agents/skills/crate-boundaries` |
| Git identity (local, gitignored) | `.agents/skills/git-identity` |
| Platforms, `#[cfg]`, shared vs FFI modules | `.agents/skills/cross-platform` |
| Rust style, errors, unsafe, logging | [`crates/AGENTS.md`](crates/AGENTS.md) |
| Quality gate | `.agents/skills/verify-new-code` |
| Tests, coverage floors, perf budgets | `.agents/skills/testing` |
| egui layout/popup/focus/scroll helpers → maps | `.agents/skills/egui-layout-gotchas` |
| Persisted UI write-back → map | `.agents/skills/egui-layout-gotchas`, [`docs/examples/ui/settings-preferences.md`](docs/examples/ui/settings-preferences.md) |
| UI usability checklist → map index | `.agents/skills/ui-usability`, [`docs/examples/README.md`](docs/examples/README.md) |
| Devcontainer release parity | `.agents/skills/devcontainer-release-parity` |
| Debugging from logs | `.agents/skills/debug-from-logs` |
| Headless tooltip/popup/focus/persist tests | `.agents/skills/egui-interaction-testing` |
| Wayland/desktop parity, probe | `.agents/skills/linux-desktop-parity` |
| Search/OCR/pixel hot path, benchmarking | `.agents/skills/search-timing-consistency` |
