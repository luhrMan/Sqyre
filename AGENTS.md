# Agent guide

Sqyre is a Rust Cargo workspace: an egui desktop automation app plus Android
(`sqyre-android` + Kotlin shell in `android/`). Workflow: [`docs/DEVELOPING.md`](docs/DEVELOPING.md);
Android: [`docs/ANDROID.md`](docs/ANDROID.md); crate tree: [`structure/README.md`](structure/README.md).
Do not add a second implementation language or build stack.

## Devcontainer, not host

Run every build, gate, `cargo`/`make` command and tool or version check in the devcontainer.
Do not probe the host for toolchains, libraries or packages, try there first, or fall back to it: what the host has is irrelevant.
From a host shell, in the main checkout or a worktree:

```bash
.devcontainer/run make check
```

- It runs the command in the checkout it belongs to, so call the copy in your own worktree. Each checkout has its own `target/`: do not set `CARGO_TARGET_DIR`. If the environment already points it at `cursor-sandbox-cache`, unset it so cargo uses that checkout's `target/`.
- `.devcontainer/run --android` for `make android-check` and `make android`; the desktop image has no NDK.
- It says there is no devcontainer, or that it needs a rebuild → ask the user; do not build on the host or start a container of your own.
- Tool missing in the container → add it to `.devcontainer/Dockerfile`; do not install it on the host.
- Already in the container → run commands directly.
- File reads, edits, searches and git need no container.

## Several agents at once

- One writer per checkout. Use only the worktrees `worktrees/agent-1` to `agent-3`: take a free one, and if none is free, ask. Never create another, with git, a tool's own worktree feature or a subagent's isolation: [`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Agent worktrees.
- While working, check only the crate you change (`cargo check -p`, `cargo nextest run -p`); run the full gates once, at the end. Those `cargo` commands must use the checkout `target/`, not a sandbox `CARGO_TARGET_DIR`.
- `make check`, `test`, `test-windows`, `coverage` and `coverage-floors` wait for each other over all worktrees. Run them in the background, with the output in a file, and read only the errors.

## Done

Work is done when `make fmt && make check && make test` pass. Also, when it applies:

- `Cargo.lock` changed → `make machete`.
- Windows code (`#[cfg(windows)]`), or code or tests on files and paths → `make test-windows`; the Windows build itself → `make windows`; Android-reached code → `make android-check`; or say it was not compiled.
- A crate listed in `scripts/coverage-floors.json` → `make coverage-floors`.
- New function, type, widget, view piece, constant or match over kinds → run the read-only [`reuse-reviewer`](.claude/agents/reuse-reviewer.md) agent on the diff, or follow its file yourself if your tool cannot run agents. Fix each duplicate it finds; put its questions to the user.
- Build or packaging requirements changed → the devcontainer still builds every Linux-host release target ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Native dependencies).

Report which gates and reviews ran and their results.

## Area rules

Before changing files in an area, read its rules, unless your tool has already loaded them:

| Files | Rules |
|-------|-------|
| `sqyre-ui`, `sqyre-theme`, `sqyre-overlay`, `sqyre-app` | [`ui.md`](.agents/rules/ui.md) |
| `sqyre-domain`, `sqyre-fields-derive`, `sqyre-serialize`, `sqyre-validate`, `sqyre-persist` | [`data.md`](.agents/rules/data.md) |
| `sqyre-vision`, `sqyre-match`, `detect` in `sqyre-executor` | [`vision.md`](.agents/rules/vision.md) |
| `sqyre-capture`, `sqyre-input`, `sqyre-hotkeys`, `sqyre-bridges`, `sqyre-ports`, `sqyre-probe`, `sqyre-android`, `android/` | [`platform.md`](.agents/rules/platform.md) |

## Working rules

- Reuse before writing. Before adding a function, widget, view piece, type, match over kinds or constant, search for one that already does it or nearly does ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Reuse first). Use it, or extend it and move its callers over; never add a second version beside it. Say in your report what you searched for and reused, and why anything new had to be new.
- Do not infer choices. When goals, scope, approach, destructive actions or inputs are ambiguous, or a decision is the user's (behaviour, look, wording, where shared code lives, a new dependency), stop and ask before building it: name the options and recommend one. Work that does not depend on the answer goes on.
- No backwards compatibility: change APIs, call sites and on-disk formats directly; no shims or dual code paths. Keep old behavior only when the user asks for it.
- No silent exceptions to a shared rule (an excluded type, a skipped test, a special-case branch, an `#[allow]`). First change the code so the case fits, usually by splitting the concept that doesn't; if that's impossible, stop and ask, naming the exception and why.
- Version: raise MINOR in the root `Cargo.toml` in the commit that adds a user-visible feature, unless it was already raised since the last release; raise MAJOR when saved data breaks. Never PATCH: CI picks it ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Versions).
- Changelog: when a change users can see lands on the release branch (`v3.2`, then `main`), add one one-line note, in plain words, under its area in the current version's section of [`CHANGELOG.md`](CHANGELOG.md). A later tweak edits that note ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Changelog).
- Git: author and committer are the repo owner; no AI/tool attribution, trailers or co-authors in commits, branches or PRs.
- User-visible and runtime behavior is defined by the Example Maps ([`docs/examples/README.md`](docs/examples/README.md)): open the map before changing that behavior, and follow its rules for Questions and `Test:` citations.
- Diagnose runtime, display, capture, input, hang and crash bugs from logs, not from code alone: quote the log lines, and add diag calls when the logs are missing ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Debugging).
