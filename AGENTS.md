# Agent guide

Sqyre is a Rust Cargo workspace: an egui desktop automation app plus Android
(`sqyre-android` + Kotlin shell in `android/`). Workflow: [`docs/DEVELOPING.md`](docs/DEVELOPING.md);
Android: [`docs/ANDROID.md`](docs/ANDROID.md); crate tree and rewrite plan: [`structure/README.md`](structure/README.md).
Do not add a second implementation language or build stack.

## Done

Work is done when `make fmt && make check && make test` pass. Also, when it applies:

- `Cargo.lock` changed → `make machete`, and regenerate `scripts/linux/packaging/flatpak/cargo-sources.json` (`generate-cargo-sources.sh`).
- Windows code (`#[cfg(windows)]`) → `make windows`; Android-reached code → `make android-check`; or say it was not compiled.
- A crate listed in `scripts/coverage-floors.json` → `make coverage-floors`.
- Build or packaging requirements changed → the devcontainer still builds every Linux-host release target ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Native dependencies).

Report which gates ran and their results.

## Working rules

- Do not infer choices. When goals, scope, approach, destructive actions or inputs are unclear, ask.
- No backwards compatibility: change APIs, call sites and on-disk formats directly; no shims or dual code paths. The one exception is the old and new trees in [`structure/README.md`](structure/README.md), until the switch-over. Keep old behavior only when the user asks for it.
- No silent exceptions to a shared rule (an excluded type, a skipped test, a special-case branch, an `#[allow]`). First change the code so the case fits, usually by splitting the concept that doesn't; if that's impossible, stop and ask, naming the exception and why.
- Git: author and committer are the repo owner; no AI/tool attribution, trailers or co-authors in commits, branches or PRs.
- User-visible and runtime behavior is defined by the Example Maps ([`docs/examples/README.md`](docs/examples/README.md)): open the map before changing that behavior, and follow its rules for Questions and `Test:` citations.
- Diagnose runtime, display, capture, input, hang and crash bugs from logs, not from code alone: quote the log lines, and add diag calls when the logs are missing ([`docs/DEVELOPING.md`](docs/DEVELOPING.md) → Debugging).
