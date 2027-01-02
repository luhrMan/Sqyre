# Developing Sqyre

## Dev container (recommended)

Open the repository in a dev container. **Desktop** (`.devcontainer/desktop/`) is the one to use day to day. It builds the Dockerfile `desktop` stage: Rust 1.101.0, clang (pipewire bindgen), X11 link deps, AppImage packaging tools (`appimage-builder`, squashfs-tools), Xvfb, MinGW and Wine (`make test-windows`), and the **Docker CLI** (host daemon via socket) so `make windows`, `make flatpak` and `make android-emulator` work inside the container. It does not install the Android SDK, NDK, Gradle, or emulator. **Android** (`.devcontainer/android/`) is the `base` stage (the same without Xvfb, MinGW and Wine) plus JDK 17, the SDK/NDK, Gradle, **cargo-ndk**, and the emulator/scrcpy (`android` stage) for `make android` and `make android-emulator`. Pick it only when you are building the APK — that stage is slow to build.

Nested `docker run -v` mounts use the host path via `LOCAL_WORKSPACE_FOLDER` (`${localWorkspaceFolder}`). Rebuild the container after pulling that change so the env var is set.

If Cursor reports **“container is not running”** during attach, stale containers are usually the cause — remove them (`docker ps -a` → `docker rm -f <id>`) and **Rebuild Container**. Large `target/` trees are excluded from file watchers (see `.devcontainer/desktop/devcontainer.json`; the Android config matches). Cargo never deletes old artifacts, so `make check` ends with `make clean-sweep`, which deletes superseded builds of the `sqyre-*` crates and keeps the current and previous ones; use `cargo clean` only if you need a full cold rebuild.

`shutdownAction` is set to `none` so Cursor does not stop the container when an Agents window closes or a secondary attach ends (a known Cursor Dev Containers bug). Stop it yourself when finished: `docker stop <id>` or Docker Desktop. After pulling this change, **Rebuild Container** once so the setting takes effect.

From a host shell, `.devcontainer/run <command>` runs a command in the Desktop container, and `.devcontainer/run --android <command>` in the Android one. It works in the main checkout and in any worktree inside it. The container has the repository twice: as `/workspace`, and at its host path, which is where git looks for a worktree's repository. After pulling this change, **Rebuild Container** once to get that mount and the sccache volume.

### Agent worktrees

`worktrees/agent-1`, `agent-2` and `agent-3` are always there, so their `target/` stays warm. One is free when it is on no branch and has no changes:

```bash
git worktree list                  # free ones say "(detached HEAD)"
git -C worktrees/agent-1 status --short
```

Take a free one by starting your branch in it, from the branch the work builds on: `git switch -c <branch> <base>`. When the work is committed, free it with `git switch --detach`; the branch stays. If none is free, ask instead of adding a fourth: each `target/` grows to tens of GB. To make a missing one: `git worktree add --detach --lock worktrees/agent-1`; the lock keeps Claude Code's clean-up of old worktrees away from it.

Run `git worktree add` from the host, never from `/workspace` in the container: git records absolute paths, and the host has no `/workspace`. To fix one made there, run `git worktree repair worktrees/agent-1` on the host.

In VS Code or Cursor, use **File → Open Folder** in the window attached to the Desktop container, with the worktree's full host path. Reopen in Container on a worktree starts a second container, which cannot see the repository. The main window leaves `worktrees/` out of search, file watching and rust-analyzer; **Rebuild Container** once to get that.

In Claude Desktop, open the worktree's folder as the project and leave the Worktree toggle off: the toggle makes a new worktree for that one session instead of using these. For the same reason, do not pass `--worktree` to `claude`.

Compiled dependencies come from sccache, which all checkouts share. The workspace's own crates are built in each. sccache strips each checkout's git root (`SCCACHE_BASEDIRS_GIT_ROOT`), so `trim-paths` remaps still hit across worktrees and across `/workspace` and the host path. **Rebuild Container** once so new terminals get that env; `make` exports it as well. `check`, `test`, `test-windows`, `coverage` and `coverage-floors` run one at a time over all checkouts: a second one says which checkout it is waiting for.

### Host permissions / SELinux / git

On Fedora, Bazzite, and other SELinux-enforcing hosts, a plain bind mount of the repo often yields **Permission denied** on files and broken git (“dubious ownership”) inside the container. The devcontainer sets `--security-opt=label=disable`, remaps the `vscode` user to the host UID (`updateRemoteUserUID`), marks `/workspace` as a git `safe.directory`, and re-owns writable caches (`target/`, `.cache/`, cargo home, rustup home) on each attach. Nested `make windows` / `make flatpak` Docker binds use the `:z` SELinux label.

After pulling these changes, **Rebuild Container** (not just reopen). If `target/` or `.cache/` were created as root on another machine, delete them on the host or let `post-start.sh` chown them once they are unwritable.

From the repo root:

```bash
make            # ./bin/sqyre (debug)
make release    # fmt + check, then ./bin/sqyre (release)
make run        # debug build, then bin/sqyre
make check      # diff-quality + fmt --check + clippy (-D warnings) + cargo deny + machete
make machete    # unused crate deps
make test       # cargo nextest (falls back to cargo test)
make test-windows # clippy, the tests and a launch for Windows, under Wine (Desktop devcontainer)
make bench      # criterion: match, vision (no OCR), serialize (not in CI)
make coverage   # llvm-cov HTML + lcov under target/coverage/
make coverage-floors  # line-% gates for pure crates (needs cargo-llvm-cov)
make clean-sweep # delete superseded sqyre-* builds, keeping the newest (ends every make check)
make docs-media # render the audit scenes to target/audit
make appimage   # fmt + check, then bin/*.AppImage (Linux)
make flatpak    # fmt + check, then bin/com.sqyre.app.flatpak (Linux; needs Docker)
make windows    # fmt + check, then bin/sqyre.exe (Docker MinGW cross / native on Windows)
make android-check  # cargo ndk check (editor + runtime) for arm64-v8a (Android devcontainer)
make android    # fmt + check, then bin/sqyre-debug.apk (Android devcontainer; see ANDROID.md)
make android-emulator  # boot an x86_64 emulator (needs /dev/kvm), install and launch the APK
make ocr-models # fetch the ocrs ONNX models embedded into the binary at compile time
make release-bundle  # portable bin/sqyre-bundle/ (dist/LTO shipping; no check gate — see scripts/linux/packaging/PACKAGING.md)
make dev            # fast prototype of release-bundle → bin/sqyre-dev/ ([profile.proto], no LTO)
```

Release builds (`make release`, `make release-bundle`, `make dev`) need **≥4 GiB** container RAM on a cold `target/`; if rustc is SIGKILL'd, raise Docker memory or set `CARGO_BUILD_JOBS=1`. Make gives these builds 16 jobs on hosts with ≥16 CPUs, otherwise 4; debug builds use every CPU. An explicit `CARGO_BUILD_JOBS` in the environment or on the command line wins. With a warm `target/` cache, `make release-bundle` / `make dev` are much faster and lighter than before (they no longer run clippy/deny first). Prefer `make dev` for day-to-day bundled iteration; it uses `[profile.proto]` (release opts, no LTO), `[profile.release]` uses thin LTO (default codegen-units), and `release-bundle` uses `[profile.dist]` (`codegen-units = 1`). Do not set `RUSTFLAGS='-C target-cpu=native'` for AppImage/Windows shipping artifacts.

Debug builds keep only line tables (`[profile.dev]`): backtraces name files and lines, but a debugger shows no variables. For those, build with `CARGO_PROFILE_DEV_DEBUG=full`.

Use `make sqyre` and `make probe` rather than `cargo build -p`: they build the whole workspace's binaries, which share most dependencies with `make test`. `-p` picks other features and compiles about 200 crates again.

Run `make help` for the full target list. Workspace layout: [RUST.md](./RUST.md).

On Linux, `sqyre-app` and `sqyre-probe` turn on the portal features of `sqyre-capture` and `sqyre-hotkeys` (Wayland capture, input and shortcuts), so a plain `cargo build` or `cargo clippy --workspace` covers that code; `-p sqyre-capture` or `-p sqyre-hotkeys` alone does not. New shared dependencies go in `[workspace.dependencies]` (`default-features = false` when the defaults are heavy). Features unify across the workspace, so a native-only dependency goes under a target `cfg`.

Build caches (all gitignored):

| Path | Role |
|------|------|
| `target/` | Incremental compile artifacts (host + docker bind-mount; Windows under `target/x86_64-pc-windows-gnu/`). Coverage builds live in `target/llvm-cov-target/`. Trimmed by `make clean-sweep`. |
| `.cargo-home/` | Optional workspace-local cargo/rustup install |
| `.cache/cargo/` | Cargo registry/git cache used by CI and `make windows` |
| Dev container volume `sqyre-sccache` | Compiled dependencies, shared by all worktrees and both devcontainers (up to 20 GB) |
| `.cache/sccache/` | sccache disk fallback in CI containers (primary cache is the GitHub Actions backend) |
| Dev container volume `sqyre-cargo-home` | Persistent `/home/vscode/.cargo` in the container |

`make windows` builds incrementally; CI compiles through sccache instead. See [`scripts/windows/PACKAGING.md`](../scripts/windows/PACKAGING.md).

---

## Make targets

The checks (`diff-quality`, `agent-review`, `clean-sweep`, `coverage-clean`, `coverage-floors`) and the packaging, Windows, Android and emulator targets are commands of `crates/sqyre-dev`; `cargo run -p sqyre-dev` lists them with their arguments. New build logic goes there, not in a shell script.

| Target | Output |
|--------|--------|
| `all` / `sqyre` | `bin/sqyre` (debug) — **default** |
| `release` | `bin/sqyre` (release) |
| `check-fmt` | `cargo fmt --all -- --check` |
| `fmt` | `cargo fmt --all` (write) |
| `clippy` | `cargo clippy --workspace --all-targets` (`-D warnings`) |
| `deny` | `cargo deny check` (licenses / advisories / bans / sources) |
| `machete` | `cargo machete` (unused dependencies) |
| `diff-quality` | Diff-scoped checks: lowered coverage floors, loosened `perf_budget_secs`, app/search changes without a new `docs/examples` `Test:` citation (deleting a whole file needs none). The rules on the tree itself (`test-support` only in dev-dependencies, compat shims, platform checks in `cfg!`, platform capture imports, crate `clippy.toml` files that differ from the root one by more than the thread spawn bans) are tests in `crates/sqyre-app/tests/architecture.rs`, so `make test` runs them; the crate layers are in `deny.toml` |
| `agent-review` | Local read-only review of commits since the merge-base with `origin/main` (`AGENT_REVIEW_BASE` overrides the base). Prints a per-commit verdict and exits non-zero on a Block finding. Not part of `check` or CI |
| `agent-tokens` | Runs and tokens (input, cache write, cache read, output) of each agent in `.claude/agents/`, over this checkout and its worktrees, from the logs Claude Code keeps in `~/.claude/projects`. The desktop devcontainer mounts that directory read-only at `/claude-projects`, every project's logs included; **Rebuild Container** once to get the mount. Logs Claude Code has deleted are not counted |
| `check` | `diff-quality` + `check-fmt` + `clippy` + `deny` + `machete`, then `clean-sweep` (CI quality gates) |
| `test` | `cargo nextest run --workspace` (falls back to `cargo test`), then `x11-test` where `xvfb-run` is installed, then `doctest` |
| `test-windows` | Clippy and the workspace's tests built for Windows with MinGW and run under Wine, then the launch smoke test CI also runs: `sqyre-probe`, then the app started twice (Desktop devcontainer; not CI, which has a Windows runner). Leaves out the tests that run `git` or `cargo` (`profile.wine` in `.config/nextest.toml`). Wine is not Windows and CI builds with MSVC, so CI can still find more |
| `x11-test` | The X11 input recording and connection tests, ignored elsewhere, on a virtual X server (Desktop devcontainer; not CI) |
| `smoke` | Debug `bin/sqyre --version` (no display) |
| `bench` | Criterion benches for `sqyre-match`, `sqyre-vision`, `sqyre-serialize` (local only; not CI) |
| `coverage` | llvm-cov nextest → HTML + `lcov.info` + `summary.json` under `target/coverage/` (no % gate) |
| `coverage-floors` | Line-coverage floors for pure crates (`sqyre-domain`, `varref`, `sqyre-serialize`, `sqyre-validate`, `sqyre-persist`, `sqyre-executor`; see `scripts/coverage-floors.json`) |
| `clean-sweep` | Deletes superseded `sqyre-*` builds and their incremental caches from `target/`; keeps the newest copy of each, what it was built against, and all dependencies, whatever their age. `cargo run -p sqyre-dev -- clean-sweep --dry-run target` lists what would go |
| `run` | Debug `bin/sqyre`, then runs it |
| `docs-media` | Render the audit scenes to `target/audit/` |
| `appimage` | `bin/Sqyre-*.AppImage` |
| `flatpak` | `bin/com.sqyre.app.flatpak` |
| `release-bundle` | `bin/sqyre-bundle/` (portable Linux; dist/LTO; no check gate) |
| `dev` | `bin/sqyre-dev/` (same layout; `--release` / no LTO; fast prototyping) |
| `windows` | `bin/sqyre.exe` (Docker MinGW cross on Linux; native on Windows) |
| `android-check` | `cargo ndk check` of `sqyre-app` and the Android backends for `arm64-v8a` |
| `android` | Sideload APK → `bin/sqyre-debug.apk` (`ANDROID_PROFILE`, `ANDROID_ABIS`; [ANDROID.md](./ANDROID.md)) |
| `android-emulator` / `android-emulator-headless` / `android-emulator-stop` | x86_64 API 35 emulator (window or headless) that installs and launches `bin/sqyre-debug.apk`; needs `/dev/kvm` and an APK that includes x86_64, which `make android` builds by default ([ANDROID.md](./ANDROID.md#emulator)) |
| `ocr-models` | ocrs detection/recognition ONNX models, downloaded when missing |

Set `CARGO_FLAGS` for extra cargo args. Set `RELEASE_VERSION` to build as a release; without it every build is a `-dev` build ([Versions](#versions)).

### OCR models (`assets/ocr-models/`)

OCR runs on [ocrs](https://github.com/robertknight/ocrs) (pure Rust, RTen runtime) with two ONNX models — `text-detection.onnx` + `text-recognition.onnx` (~12 MB). They are **embedded into the binary at compile time** via `include_bytes!`, so `assets/ocr-models/` must be populated before any target that compiles `sqyre-vision` — `make` targets that need it fetch them automatically (file prerequisite on `assets/ocr-models/*.onnx`; `make ocr-models` fetches them directly, SHA-256 verified).

`SQYRE_OCR_MODELS=<dir>` overrides the embedded pair with a directory containing both files — for testing different weights without a rebuild.

### Versions

The root `Cargo.toml` holds the one version, `MAJOR.MINOR.PATCH`; every crate, package and binary takes it from there.

| Part | Raised | When |
|------|--------|------|
| MAJOR | By hand | A change that breaks saved data or needs a manual step from users |
| MINOR | By hand, in the commit that adds the feature, once per release | A new feature users can see |
| PATCH | By CI | Every other release: the next number no tag has |

Raising a part sets the ones after it to 0. The `gate` job works out the release's number (`cargo run -p sqyre-dev -- release-plan`) and passes it to the builds as `RELEASE_VERSION`. A build without `RELEASE_VERSION` calls itself `3.0.0-dev` and never updates itself.

Releases before 3.0 were tagged with their date (`v2026.11.26`). Those tags are not versions: CI and the updater ignore them, and copies that old cannot update to 3.0 by themselves.

### Changelog

[`CHANGELOG.md`](../CHANGELOG.md) has one section per `MAJOR.MINOR`, newest first, each with `###` groups of short one-line notes. The groups are areas of the app, in this order, leaving out those with no notes: Before you update, Window and layout, Macros, Actions, Action tree, Forms, Search and pickers, Data Editor, Previews and pictures, Settings, Saved data and updates, Speed, Wayland, Android, Removed. Fixes go in their area and say what now works. Write a note for users when the change lands on the release branch (`v3.2`, then `main`): one note per change users will notice, and a later tweak edits that note. A patch release's notes go in the section of its minor version. A test checks the format and that the current version has notes, and a release without them fails.

The section is the text of the GitHub release and of the Flatpak's release notes. The whole file is built into the app and published with each release under the signed checksums, so the updater can show the notes of a version before it installs it.

### CI and GitHub Releases

Push/PR to `main` runs a `check` job (`diff-quality`, fmt/clippy/deny/machete, doctests, `make smoke`, and a check that the Flatpak can download every dependency), a parallel `test` job running instrumented coverage (`make coverage` + floors), a `check-android` job on the Android image, and a `test-windows` job that runs clippy, the whole workspace's tests and a launch smoke test on native MSVC — **not** a GitHub Release. Pull requests also run `windows-mingw`, a compile check in the image that builds the shipped `sqyre.exe`. Changes only to `docs/` or `*.md` skip CI, except `docs/examples/` and `CHANGELOG.md`, which the tests check. Criterion benches (`make bench`) are local-only. `diff-quality` looks at the pull-request or push diff, not the whole tree. Commit review is local: `make agent-review`. It is not a CI job.

Releases come from [`.github/workflows/main.yml`](../.github/workflows/main.yml) on **schedule** or **manual dispatch** only:

| Trigger | When |
|---------|------|
| Cron | Daily at **23:00 UTC** (`0 23 * * *`) |
| Manual | Actions → **Build and Release** → Run workflow. Builds every release artifact and publishes nothing unless **publish** is ticked: `gh workflow run "Build and Release" --ref main -f publish=true` |

The `gate` job sets `should_release=true` only when there is no prior `v*` tag, or the released ref (`main` on schedule, the dispatched ref on manual runs) has changed since the latest `v*` tag **excluding** `docs/**` and `*.md`. It also fails fast if `crates/sqyre-update/update_pubkey.hex` is unconfigured, before any build job spins up. Docs-only / markdown-only changes do not publish. If nothing releasable changed, release jobs are skipped. A manual run without **publish** is a dry run: it builds the artifacts whatever changed, and `publish` stays `false`, so the `release` job is skipped.

Release build jobs set `SQYRE_SKIP_GATE=1` so `make android` skips `release-gate` (fmt + check) — the `check` job gates the exact same commit. `release` requires `check`, `test`, `test-windows` and `check-android` to succeed, and tags the commit that was built.

**Tag shape:** `vMAJOR.MINOR.PATCH` ([Versions](#versions)).

**Artifacts:** Linux binary + AppImage + Flatpak (`com.sqyre.app.flatpak`), Windows `.exe` (MinGW cross via [`scripts/windows/`](../scripts/windows/PACKAGING.md)), and the Android APK (`make android`). MSI packaging is not shipped yet.

Shipped Linux AppImage/Windows builds embed `SQYRE_VERSION` so the in-app updater can compare against GitHub Releases (local `-dev` builds skip update checks). Flatpak installs use `flatpak update` instead of in-app self-replace.

**Signed updates:** Releases must publish `CHANGELOG.md`, `SHA256SUMS` and `SHA256SUMS.sig` (Ed25519 over a version-bound manifest — `sqyre-update-manifest-v1\n<version>\n<SHA256SUMS bytes>` — so an older signed manifest cannot be replayed under a newer tag). The client verifies the signature with the public key in `crates/sqyre-update/update_pubkey.hex` before trusting hashes.

To configure signing (maintainer, once):

1. Generate a keypair (32-byte seed as hex), e.g. with Python `nacl` / `cryptography`, or any Ed25519 tool that can emit raw keys.
2. Write the **public** key as 64 lowercase hex characters into `crates/sqyre-update/update_pubkey.hex` and commit it.
3. Store the **private** seed hex as GitHub Actions secret `SQYRE_UPDATE_SIGNING_KEY` (never commit it). `build-linux` compiles `sign_update_sums` in the build container and uploads it as an artifact; the `release` job downloads and runs it — no second checkout/toolchain.

Until `update_pubkey.hex` is configured (not `UNCONFIGURED`), auto-update checks fail closed on signature setup.

CI caches (shared where possible):

| Cache | Shared by | Notes |
|-------|-----------|--------|
| Cargo registry (`.cache/cargo`) | All Linux jobs | One key on `Cargo.lock`; warmed once per run via `cargo-registry` |
| Cargo `target/` | Per triple | `linux` / `windows-gnu` / `android` — not cross-shareable |
| sccache | All containerized jobs | GitHub Actions cache backend: per-compilation content-addressed blobs, no save steps; `.cache/sccache` is only the in-container disk fallback |
| Linux build image (`base` stage) | `check`, `test`, `build-linux` (+AppImage) | Slim: no Android toolchain. Content-hash tag on GHCR + Buildx layers |
| Android build image (`android` stage) | `check-android`, `build-android` | `base` + SDK/NDK/Gradle/emulator/scrcpy; builds `FROM base` inline in one Buildx invocation — no dependency on the pushed base image, so it runs in parallel with `linux-image` |
| Windows cross image | `windows-mingw`, `build-windows` | Content-hash tag on GHCR + Buildx layers |
| Flatpak runtimes + builder state | `build-flatpak` | Weekly-epoch key on the manifest — bounded staleness instead of a multi-GB re-save every release |
| OCR models / AppImage runtime / Gradle / rustup toolchains | Across runs | Keyed on the inputs that pin their versions |

Runnable images are tagged `ghcr.io/<owner>/<repo>-linux-build:<dockerfile-hash>`, `…-android-build:<dockerfile-hash>`, and `…-windows-cross:<dockerfile-hash>` (also `:latest`). `.devcontainer/Dockerfile` is multi-stage. Most CI jobs build `--target base`; the Desktop devcontainer builds `--target desktop`; the Android devcontainer and the Android CI jobs build `--target android`. `docker build` without `--target` still produces the `android` image because that stage is last.

---

## Native dependencies

| Resource | Purpose |
|----------|---------|
| [.devcontainer/Dockerfile](../.devcontainer/Dockerfile) | Multi-stage: `base` = Rust + AppImage tools; `desktop` = base + Xvfb; `android` = base + SDK/NDK/Gradle/emulator/scrcpy |
| [.devcontainer/desktop/devcontainer.json](../.devcontainer/desktop/devcontainer.json) | Desktop devcontainer (`desktop` stage) + Docker-outside-of-Docker for `make windows` / `make flatpak` |
| [.devcontainer/android/devcontainer.json](../.devcontainer/android/devcontainer.json) | Android devcontainer (`android` stage) for `make android` / the emulator |
| [scripts/windows/Dockerfile](../scripts/windows/Dockerfile) | MinGW cross image for `make windows` on Linux |
| [crates/sqyre-ui/assets/](../crates/sqyre-ui/assets/) | Brand SVGs (embedded by sqyre-ui) |
| [crates/sqyre-app/assets/icons/](../crates/sqyre-app/assets/icons/) | Packaging icons (PNG / ICO) |
| [assets/ocr-models/](../assets/ocr-models/) | ocrs ONNX models embedded at compile time (`make ocr-models`, gitignored) |

OCR models are embedded at compile time from `assets/ocr-models/`; `SQYRE_OCR_MODELS` overrides them with a directory (see above).

When a build or packaging requirement changes (Make targets, Dockerfiles, CI release jobs, native libraries, linkers, OCR models, release features), the devcontainer must still build every Linux-host release target (`make release`, `appimage`, `flatpak`, `windows`):

- New host tools go in `.devcontainer/Dockerfile`, installed with `cargo install --locked` when they are Rust tools; it is also the CI Linux image. A tool used only inside a nested build image stays in that image.
- Targets that run Docker (`make windows`, `make flatpak`, `make android-emulator`) need Docker-outside-of-Docker in both devcontainer.json files; nested `docker run -v` mounts go through `host_path` in `crates/sqyre-dev/src/build/docker.rs`.
- The desktop, Android and CI Linux images are stages of one file, `.devcontainer/Dockerfile`, so one edit there updates them all, but only when they are rebuilt: after pulling a change to it, use **Rebuild Container** for a devcontainer. `sqyre-dev-android` is rebuilt by `make android-emulator` or `make android-image`.
- A toolchain bump changes `rust-toolchain.toml`, `ARG RUST_VERSION` in `.devcontainer/Dockerfile` and `scripts/windows/Dockerfile`, and every `dtolnay/rust-toolchain@…` under `.github/` together.

---

## Manual setup (without dev container)

Prefer the container when possible. Needs **Rust ≥ 1.101.0**, clang, and X11 libs (`libx11-dev`, `libxtst-dev`, …). See [RUST.md](./RUST.md).

```bash
make            # debug build -> bin/sqyre
./bin/sqyre
```

For AppImage on the host, also install `appimage-builder`, `patchelf`, and `squashfs-tools`. `make flatpak` and `make windows` need only Docker.

---

## Reuse first

Look here before writing something new. Search by what it does, not only by the name you would give it (`rg 'fn .*menu' crates/`), and read the module it would live in.

| Writing | Look in |
|---------|---------|
| A control, row, menu, picker, tooltip or empty-list text | `ShowCx`'s methods (`sqyre-ui/src/view.rs`), then `sqyre-ui/src/widgets/` |
| A popup, prompt, menu or window | `Surface` (`sqyre-ui/src/surface/`) |
| A form field | the walk's editor for its field kind (`sqyre-ui/src/walk.rs`) |
| Spacing, size or colour | the theme's steps (`sqyre-theme`), `sqyre-ui/src/layout/` |
| A piece two pages show, such as a draft's form | `sqyre-app/src/view/mod.rs` |
| A match over entity kinds, or what a path names | `DataTarget` (`sqyre-app/src/data/entities.rs`), `DataSelection` (`sqyre-app/src/view/data.rs`), `kinds!` (`sqyre-domain/src/names.rs`) |
| A read or write of an action's field by path | `sqyre-app/src/field_path.rs` |

When nothing in the crate fits, check whether egui already ships it, in the source of the version `Cargo.lock` names. Two places that do the same thing become one function in the change that adds the second. Two that only look alike stay apart: if merging needs a flag that switches behaviour, name the difference and ask.

## Tests

```bash
make test
# or: cargo test
```

Headless CI uses Null* backends / stub hotkeys where hooks are unavailable.

### Coverage

`make coverage` instruments the full workspace (nextest when available), runs tests once, and writes HTML + LCOV + JSON under `target/coverage/` with **no** percentage gate. Requires `cargo-llvm-cov` and `llvm-tools-preview` (preinstalled in the dev container). CI uses this instead of a separate `make test` so the suite is not compiled twice. Normal local `make test` does **not** need these tools. Instrumented `sqyre-*` libraries stay in `target/llvm-cov-target/` between runs. `make coverage` and `make coverage-floors` first clear the last run's counters and the tests and programs it linked (`sqyre-dev coverage-clean`): `cargo llvm-cov` reports on every one it finds, and the code of an outdated one would count as never run.

`make coverage-floors` fails when line coverage drops below the floors in [`scripts/coverage-floors.json`](../scripts/coverage-floors.json). It leaves out code only tests compile, found by following each crate's `mod` declarations and `#[cfg(test)]` items, not by file name.

The file lists whole crates (paths like `/sqyre-domain/`) and single modules, including the OS-neutral modules of `sqyre-capture`, `sqyre-input`, `sqyre-vision` and `sqyre-overlay`. OS-specific code is **not** gated. By default floors reuse `target/coverage/lcov.info` when that report is at least as new as the sources. Otherwise they run a smaller instrumented pass over the crates they list. `COVERAGE_REPORT_LCOV` still names a report to reuse. CI passes the report from the same job's `make coverage`. Set `COVERAGE_FLOORS=1` when running `make coverage` to run the floor check automatically after the report.

### Audit scenes

`make docs-media` runs the `sqyre-ui` and `sqyre-app` tests with `SQYRE_AUDIT=1`, which writes a screenshot of each audit scene to `target/audit/`. Needs wgpu (lavapipe in the dev container / CI image).

---

## Debugging

Logs live in `~/.sqyre/logs` (one over 4 MB is set aside as `*.old` at startup):

| File | Written | Use for |
|------|---------|---------|
| `last_site.txt` | Always (`mark_site`) | Hard abort or hang: the last code site reached |
| `crash.log` | On panic | Location, payload, backtrace, last site |
| `diag.log` | With `SQYRE_DIAG=1` or Settings → General → Diagnostic logging | Timeline of `note` / `event_log` / `cap_log` lines |

Stderr carries `sqyre: …` diag lines of the types ticked in Settings → Logging, and every failure; `diag.log` has all types. Every line names its `LogType` (`sqyre-domain/src/log_type.rs`); one that reports a failure uses `LogType::X.failed()`. A new type also needs its checkbox in `LoggingSettings`. Macro and action problems show in the app's action log, not `diag.log`.

Desktop, capture, input or hotkey problems on Linux: run the probe first (see Linux desktops below).

## Linux desktops

`make probe` builds `./bin/sqyre-probe`. `./bin/sqyre-probe --json` reports `parity_tier`, each capability's status and backend, and `permissions_needed`; `--human` adds a stderr summary, `--wait-permissions <secs>` waits for grants, and `--require a,b` replaces the required list (default: `capture.open`, `capture.rect`, `windows.list`, `input.open`, `hotkeys.start`, `outline.open`, `grab.open`).

Exit `0` means every required capability is `ok` or `skip`, `1` that one failed, `2` a probe error. Exit `0` alone does not prove parity: check that each capability the change touches is `ok` (for GlobalShortcuts, `portal.global_shortcuts`, since `hotkeys.start` can pass through evdev). Headless smoke tests passing is not evidence either; on a graphical session run `cargo test -p sqyre-probe --test linux_desktop_parity -- --ignored --nocapture`.

| Permission | GNOME | Plasma | Cosmic |
|------------|-------|--------|--------|
| Screen recording | Settings → Privacy → Screen Recording | System Settings → Privacy & Security → Screen Recording | COSMIC Settings → Privacy → Screen Capture |
| Synthetic input | RemoteDesktop prompt → Allow Remote Interaction | same | same |
| evdev hotkeys | `sudo usermod -aG input $USER`, then log in again | same | same |
| Global shortcuts | Portal / Settings → Keyboard | Portal / System Settings | Portal (evolving) |

| Capability (Wayland) | Backend | Gaps |
|----------------------|---------|------|
| Capture | portal ScreenCast + PipeWire (`portal-capture`) | — |
| Window list / focus | foreign-toplevel, AT-SPI fallback | GNOME has no foreign-toplevel |
| Input | portal RemoteDesktop EIS | needs Allow Remote Interaction; no uinput fallback |
| Hotkeys | evdev; portal GlobalShortcuts where offered (`portal-shortcuts`) | evdev needs `/dev/input` access; the portal cannot record keys |
| Outline / grab | wlr-layer-shell | not on GNOME |

Portal grants persist through restore tokens; the app id `com.sqyre.app` must match the Flatpak id.

---

## Packaging

See [scripts/linux/packaging/PACKAGING.md](../scripts/linux/packaging/PACKAGING.md) for AppImage and Flatpak builds.
