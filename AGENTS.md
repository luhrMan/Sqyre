# Agent guide

Sqyre is a Rust Cargo workspace (egui desktop automation app + Android); the repo may still be named Squire. Full workflow: [`docs/DEVELOPING.md`](docs/DEVELOPING.md). Do not add a second implementation language or dual-build stack.

## Layout

- `crates/sqyre-app` — GUI binary → `./bin/sqyre`; brand SVGs in `crates/sqyre-ui/assets/`, packaging icons in `crates/sqyre-app/assets/icons/`
- Libs: `sqyre-domain`, `-ui`, `-serialize`, `-persist`, `-validate`, `-varref`, `-match`, `-vision`, `-ports`, `-capture`, `-executor`, `-hotkeys`, `-input`, `-overlay`, `-update`
- Android: `sqyre-android` (only JNI crate) + Kotlin shell in `android/` → `make android`; see [`docs/ANDROID.md`](docs/ANDROID.md)
- Tools: `sqyre-probe` (capability probe → `./bin/sqyre-probe`)
- OCR models: `assets/ocr-models/` embedded into the binary via `include_bytes!` (fetched by `make ocr-models`, not committed; compile-time input)

## Build

- `make` (debug) / `make release` → `./bin/sqyre`; `make dev` = release opts without LTO; `make help` lists all targets.
- Release artifacts: `make appimage` / `flatpak` / `windows` (Desktop devcontainer) and `make android` (Android devcontainer).
- Linux `make` builds add `--features portal-capture` (Wayland); plain `cargo build/clippy -p sqyre-app` skips that code.
- Toolchain pinned in `rust-toolchain.toml`; edition 2021. New shared deps go in `[workspace.dependencies]` (`default-features = false` when defaults are heavy) and must pass `cargo deny` and `make machete`. Features unify workspace-wide — native-only deps via target `cfg`.

## Exploration

- Before using Read, Grep, Glob, or shell commands to explore the codebase, query Graphify first: `graphify query "<question>"`, or `tools.graphify.query_graph` through MCP. Use `graphify path` / `shortest_path` for dependency paths and `graphify explain` / targeted MCP queries for concepts.
- This applies to every code-exploration subagent; include the requirement explicitly in its prompt. Do not skip Graphify because files are already known or work is executing a plan.
- Direct file tools are allowed after Graphify has oriented the work, or when `graphify-out/graph.json` does not exist. Prefer `graphify-out/wiki/index.md` when present; use `GRAPH_REPORT.md` only for broad architecture review.
- After modifying code files, run `graphify update .` to keep the graph current.

## Essentials

- Done means `make fmt && make check && make test` pass on the tip (`.agents/skills/verify-new-code`). Review every commit in scope and give an explicit pass/issues verdict; green checks alone are not a review.
- Ask before consequential guesses about goals, scope, approach, destructive actions, or missing inputs. Infer trivial choices from project conventions, batch concrete questions early, and treat unanswered Example Map **Questions** as blocking unless explicitly deferred.
- Commit during the change: when a unit is independently correct, commit it before the next unit starts (`.agents/skills/commit-quality-review`). One concern per commit. Do not wait to be asked, and do not batch a list into one uncommitted diff.
- No backwards compatibility: change APIs, call sites, schemas, and migrations directly; no shims, aliases, deprecations, dual code paths, or legacy-only defaults. Preserve old behavior only when the user explicitly requests it.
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
| UI usability checklist → map index | `.agents/skills/ui-usability`, [`docs/examples/ui/usability.md`](docs/examples/ui/usability.md) |
| Devcontainer release parity | `.agents/skills/devcontainer-release-parity` |
| Debugging from logs | `.agents/skills/debug-from-logs` |
| Headless tooltip/popup/focus/persist tests | `.agents/skills/egui-interaction-testing` |
| Wayland/desktop parity, probe | `.agents/skills/linux-desktop-parity` |
| Search/OCR/pixel hot path, benchmarking | `.agents/skills/search-timing-consistency` |
| Commit review | `.agents/skills/commit-quality-review` |
