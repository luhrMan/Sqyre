# Developing Sqyre

## Dev container (recommended)

Open the repository in a dev container. **Desktop** (`.devcontainer/desktop/`) is the one to use day to day. It builds the Dockerfile `base` stage: Rust 1.100.0, clang (pipewire bindgen), X11 link deps, AppImage packaging tools (`appimage-builder`, squashfs-tools), **flatpak** + **flatpak-builder**, and the **Docker CLI** (host daemon via socket) so `make windows`, AppImage Docker fallbacks, and Flatpak Docker fallbacks work inside the container. It does not install the Android SDK, NDK, Gradle, or emulator. **Android** (`.devcontainer/android/`) is that image plus JDK 17, the SDK/NDK, Gradle, **cargo-ndk**, and the emulator/scrcpy (`android` stage) for `make android` and `make android-emulator`. Pick it only when you are building the APK — that stage is slow to build. Native Flatpak builds still need host user namespaces / `bwrap`; otherwise use the privileged Flatpak builder image via Docker.

Nested `docker run -v` mounts use the host path via `LOCAL_WORKSPACE_FOLDER` (`${localWorkspaceFolder}`). Rebuild the container after pulling that change so the env var is set.

If Cursor reports **“container is not running”** during attach, stale containers are usually the cause — remove them (`docker ps -a` → `docker rm -f <id>`) and **Rebuild Container**. Large `target/` trees are excluded from file watchers (see `.devcontainer/desktop/devcontainer.json`; the Android config matches). Cargo never deletes old artifacts, so `make check` ends with `make clean-sweep`, which deletes superseded builds of the `sqyre-*` crates and keeps the current and previous ones; use `cargo clean` only if you need a full cold rebuild.

`shutdownAction` is set to `none` so Cursor does not stop the container when an Agents window closes or a secondary attach ends (a known Cursor Dev Containers bug). Stop it yourself when finished: `docker stop <id>` or Docker Desktop. After pulling this change, **Rebuild Container** once so the setting takes effect.

### Host permissions / SELinux / git

On Fedora, Bazzite, and other SELinux-enforcing hosts, a plain bind mount of the repo often yields **Permission denied** on files and broken git (“dubious ownership”) inside the container. The devcontainer sets `--security-opt=label=disable`, remaps the `vscode` user to the host UID (`updateRemoteUserUID`), marks `/workspace` as a git `safe.directory`, and re-owns writable caches (`target/`, `.cache/`, cargo home, rustup home) on each attach. Nested `make windows` / AppImage / Flatpak Docker binds use the `:z` SELinux label.

After pulling these changes, **Rebuild Container** (not just reopen). If `target/` or `.cache/` were created as root on another machine, delete them on the host or let `post-start.sh` chown them once they are unwritable.

From the repo root:

```bash
make            # ./bin/sqyre (debug)
make release    # fmt + check, then ./bin/sqyre (release)
make run        # cargo run -p sqyre-app
make check      # diff-quality + fmt --check + clippy (-D warnings) + cargo deny + machete + test-support
make machete    # unused crate deps
make test       # cargo nextest (falls back to cargo test)
make bench      # criterion: match, vision (no OCR), serialize (not in CI)
make coverage   # llvm-cov HTML + lcov under target/coverage/
make coverage-floors  # line-% gates for pure crates (needs cargo-llvm-cov)
make clean-sweep # delete superseded sqyre-* builds, keeping the current and previous (ends every make check)
make docs-media # regenerate docs/images screenshots
make appimage   # fmt + check, then bin/*.AppImage (Linux)
make flatpak    # fmt + check, then bin/com.sqyre.app.flatpak (Linux; Docker fallback if needed)
make windows    # fmt + check, then bin/sqyre.exe (Docker MinGW cross / native on Windows)
make android-check  # cargo ndk check (editor + runtime) for arm64-v8a (Android devcontainer)
make android    # fmt + check, then bin/sqyre-debug.apk (Android devcontainer; see ANDROID.md)
make android-emulator  # boot an x86_64 emulator (needs /dev/kvm), install and launch the APK
make ocr-models # fetch the ocrs ONNX models embedded into the binary at compile time
make release-bundle  # portable bin/sqyre-bundle/ (dist/LTO shipping; no check gate — see scripts/linux/packaging/PACKAGING.md)
make dev            # fast prototype of release-bundle → bin/sqyre-dev/ ([profile.proto], no LTO)
make release-bundle-dhat  # same + dhat-heap → bin/sqyre-bundle-dhat/ (leak hunts; not for shipping)
```

Release builds (`make release`, `make release-bundle`, `make release-bundle-dhat`, `make dev`) need **≥4 GiB** container RAM on a cold `target/`; if rustc is SIGKILL'd, raise Docker memory or set `CARGO_BUILD_JOBS=1`. Make defaults `CARGO_BUILD_JOBS` to 16 on hosts with ≥16 CPUs, otherwise 4; an explicit `CARGO_BUILD_JOBS` in the environment or on the command line wins. With a warm `target/` cache, `make release-bundle` / `make dev` are much faster and lighter than before (they no longer run clippy/deny first). Prefer `make dev` for day-to-day bundled iteration; it uses `[profile.proto]` (release opts, no LTO), `[profile.release]` uses thin LTO (default codegen-units), and `release-bundle` uses `[profile.dist]` (`codegen-units = 1`). Do not set `RUSTFLAGS='-C target-cpu=native'` for AppImage/Windows shipping artifacts. `release-bundle-dhat` uses a separate `target-dhat/` so it does not overwrite the normal release binary.

Run `make help` for the full target list. Workspace layout: [RUST.md](./RUST.md).

Linux `make` targets add `--features portal-capture` (Wayland capture and input); a plain `cargo build` / `cargo clippy -p sqyre-app` skips that code. New shared dependencies go in `[workspace.dependencies]` (`default-features = false` when the defaults are heavy). Features unify across the workspace, so a native-only dependency goes under a target `cfg`.

Build caches (all gitignored):

| Path | Role |
|------|------|
| `target/` | Incremental compile artifacts (host + docker bind-mount; Windows under `target/x86_64-pc-windows-gnu/`). Trimmed by `make clean-sweep`. |
| `target-dhat/` | Separate release artifacts for `make release-bundle-dhat` (avoids clobbering normal `target/release`). Trimmed the same way. |
| `.cargo-home/` | Optional workspace-local cargo/rustup install |
| `.cache/cargo/` | Cargo registry/git cache used by CI and docker AppImage / Windows builds |
| `.cache/sccache/` | sccache disk fallback in CI containers (primary cache is the GitHub Actions backend) |
| `.cache/sccache-windows/` | sccache rustc cache for `make windows` (Linux/CI bind mount; GHA backend used in CI) |
| Docker volumes `sqyre-windows-*` | Windows cross cargo/target/sccache when the repo is on a Docker Desktop Windows path |
| Dev container volume `sqyre-cargo-home` | Persistent `/home/vscode/.cargo` in the container |

`make appimage` via Docker reuses `CARGO_HOME` when Make exports `.cargo-home`, otherwise `.cache/cargo`. `make windows` defaults to `CARGO_INCREMENTAL=1`; on Docker Desktop it stores cargo caches in Linux volumes (bind-mounted `target/` on a Windows host path is very slow). CI uses `SQYRE_WINDOWS_SCCACHE=1` instead. See [`scripts/windows/PACKAGING.md`](../scripts/windows/PACKAGING.md).

---

## Make targets

| Target | Output |
|--------|--------|
| `all` / `sqyre` | `bin/sqyre` (debug) — **default** |
| `release` | `bin/sqyre` (release) |
| `check-fmt` | `cargo fmt --all -- --check` |
| `fmt` | `cargo fmt --all` (write) |
| `clippy` | `cargo clippy --workspace --all-targets` (`-D warnings`) |
| `deny` | `cargo deny check` (licenses / advisories / bans / sources) |
| `machete` | `cargo machete` (unused dependencies) |
| `diff-quality` | Diff-scoped checks: wrong-layer imports, compat shims, `cfg!(target_os/windows/unix)`, lowered coverage floors, loosened `perf_budget_secs`, app/search changes without a new `docs/examples` `Test:` citation |
| `agent-review` | Local read-only review of commits since the merge-base with `origin/main` (`AGENT_REVIEW_BASE` overrides the base). Prints a per-commit verdict and exits non-zero on a Block finding. Not part of `check` or CI |
| `check` | `diff-quality` + `check-fmt` + `clippy` + `deny` + `machete`, then `clean-sweep` (CI quality gates) |
| `test` | `cargo nextest run --workspace` (falls back to `cargo test`) |
| `smoke` | Debug `bin/sqyre --version` (no display) |
| `bench` | Criterion benches for `sqyre-match`, `sqyre-vision`, `sqyre-serialize` (local only; not CI) |
| `coverage` | llvm-cov nextest → HTML + `lcov.info` + `summary.json` under `target/coverage/` (no % gate) |
| `coverage-floors` | Line-coverage floors for pure crates (`sqyre-domain`, `varref`, `path_confine`, `sqyre-serialize`, `sqyre-validate`, `sqyre-persist`, `sqyre-executor`; see `scripts/coverage-floors.json`) |
| `clean-sweep` | Deletes superseded `sqyre-*` builds and their incremental caches from `target/` and `target-dhat/`; keeps the current and previous copy of each, what they were built against, and all dependencies, whatever their age. `scripts/clean-sweep.sh --dry-run target` lists what would go |
| `run` | `cargo run -p sqyre-app` |
| `docs-media` | Regenerate `docs/images/` screenshots |
| `appimage` | `bin/Sqyre-*.AppImage` |
| `flatpak` | `bin/com.sqyre.app.flatpak` |
| `release-bundle` | `bin/sqyre-bundle/` (portable Linux; dist/LTO; no check gate) |
| `dev` | `bin/sqyre-dev/` (same layout; `--release` / no LTO; fast prototyping) |
| `release-bundle-dhat` | `bin/sqyre-bundle-dhat/` (same + `dhat-heap`; local leak hunts only) |
| `windows` | `bin/sqyre.exe` (Docker MinGW cross on Linux; native on Windows) |
| `android-check` | `cargo ndk check` of `sqyre-app` and the Android backends for `arm64-v8a` |
| `android` | Sideload APK → `bin/sqyre-debug.apk` (`ANDROID_PROFILE`, `ANDROID_ABIS`; [ANDROID.md](./ANDROID.md)) |
| `android-emulator` / `android-emulator-headless` / `android-emulator-stop` | x86_64 API 35 emulator (window or headless) that installs and launches `bin/sqyre-debug.apk`; needs `/dev/kvm` and an APK that includes x86_64, which `make android` builds by default ([ANDROID.md](./ANDROID.md#emulator)) |
| `ocr-models` | ocrs detection/recognition ONNX models via `scripts/download-ocr-models.sh` |

Set `CARGO_FLAGS` for extra cargo args. Set `RELEASE_VERSION` (or write a `VERSION` file) before `make appimage` / `make flatpak` / `make release` / `make windows` to stamp package names and embed `SQYRE_VERSION` in the binary for auto-update checks (Flatpak disables in-app self-replace — use `flatpak update`). Local builds without either default to `0.0.0-dev` (update checks disabled).

### OCR models (`assets/ocr-models/`)

OCR runs on [ocrs](https://github.com/robertknight/ocrs) (pure Rust, RTen runtime) with two ONNX models — `text-detection.onnx` + `text-recognition.onnx` (~12 MB). They are **embedded into the binary at compile time** via `include_bytes!`, so `assets/ocr-models/` must be populated before any target that compiles `sqyre-vision` — `make` targets that need it fetch them automatically (file prerequisite on `assets/ocr-models/*.onnx`; `make ocr-models` runs the download script directly, SHA-256 verified).

`SQYRE_OCR_MODELS=<dir>` overrides the embedded pair with a directory containing both files — for testing different weights without a rebuild.

### CI and GitHub Releases

Push/PR to `main` runs a `check` job (`diff-quality`, fmt/clippy/deny/machete, doctests, `make smoke`, and a `cargo-sources.json` ↔ `Cargo.lock` drift check), a parallel `test` job running instrumented coverage (`make coverage` + floors), an `android-check` job on the Android image, and a Windows job that tests OS-agnostic crates (`sqyre-domain`, `sqyre-serialize`, `sqyre-validate`, `sqyre-persist`) — **not** a GitHub Release. Capture, hotkeys, and GPU UI tests stay Linux-only. Criterion benches (`make bench`) are local-only. `diff-quality` looks at the pull-request or push diff, not the whole tree. Commit review is local: `make agent-review`. It is not a CI job.

Releases come from [`.github/workflows/main.yml`](../.github/workflows/main.yml) on **schedule** or **manual dispatch** only:

| Trigger | When |
|---------|------|
| Cron | Daily at **23:00 UTC** (`0 23 * * *`) |
| Manual | Actions → **Build and Release** → Run workflow, or `gh workflow run "Build and Release" --ref main` |

The `gate` job sets `should_release=true` only when there is no prior `v*` tag, or the released ref (`main` on schedule, the dispatched ref on manual runs) has changed since the latest `v*` tag **excluding** `docs/**` and `*.md`. It also fails fast if `crates/sqyre-update/update_pubkey.hex` is unconfigured, before any build job spins up. Docs-only / markdown-only changes do not publish. If nothing releasable changed, release jobs are skipped.

Release build jobs set `SQYRE_SKIP_GATE=1` so `make android` skips `release-gate` (fmt + check) — the `check` job already gated the exact same commit, and `release` itself requires `check` to succeed.

**Tag shape:** `vYYYY.MM.DD` (UTC date). If that tag already exists, CI uses `vYYYY.MM.DD.HHMM`.

**Artifacts:** Linux binary + AppImage + Flatpak (`com.sqyre.app.flatpak`), Windows `.exe` (MinGW cross via [`scripts/windows/`](../scripts/windows/PACKAGING.md)), and the Android APK (`make android`). MSI packaging is not shipped yet.

Shipped Linux AppImage/Windows builds embed `SQYRE_VERSION` so the in-app updater can compare against GitHub Releases (local `0.0.0-dev` builds skip update checks). Flatpak installs use `flatpak update` instead of in-app self-replace.

**Signed updates:** Releases must publish `SHA256SUMS` and `SHA256SUMS.sig` (Ed25519 over a version-bound manifest — `sqyre-update-manifest-v1\n<version>\n<SHA256SUMS bytes>` — so an older signed manifest cannot be replayed under a newer tag). The client verifies the signature with the public key in `crates/sqyre-update/update_pubkey.hex` before trusting hashes.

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
| Windows cross image | `build-windows` (+ local `make windows`) | Content-hash tag on GHCR + Buildx layers |
| Flatpak runtimes + builder state | `build-flatpak` | Weekly-epoch key on the manifest — bounded staleness instead of a multi-GB re-save every release |
| OCR models / AppImage runtime / Gradle / rustup toolchains | Across runs | Keyed on the inputs that pin their versions |

Runnable images are tagged `ghcr.io/<owner>/<repo>-linux-build:<dockerfile-hash>`, `…-android-build:<dockerfile-hash>`, and `…-windows-cross:<scripts-hash>` (also `:latest`). `.devcontainer/Dockerfile` is multi-stage. The Desktop devcontainer and most CI jobs build `--target base`; the Android devcontainer and the Android CI jobs build `--target android`. `docker build` without `--target` still produces the `android` image because that stage is last.

---

## Native dependencies

| Resource | Purpose |
|----------|---------|
| [.devcontainer/Dockerfile](../.devcontainer/Dockerfile) | Multi-stage: `base` = Rust + AppImage/Flatpak tools; `android` = base + SDK/NDK/Gradle/emulator/scrcpy |
| [.devcontainer/desktop/devcontainer.json](../.devcontainer/desktop/devcontainer.json) | Desktop devcontainer (`base`) + Docker-outside-of-Docker for `make windows` / packaging fallbacks |
| [.devcontainer/android/devcontainer.json](../.devcontainer/android/devcontainer.json) | Android devcontainer (`android` stage) for `make android` / the emulator |
| [scripts/windows/Dockerfile](../scripts/windows/Dockerfile) | MinGW cross image for `make windows` on Linux |
| [crates/sqyre-ui/assets/](../crates/sqyre-ui/assets/) | Brand SVGs (embedded by sqyre-ui) |
| [crates/sqyre-app/assets/icons/](../crates/sqyre-app/assets/icons/) | Packaging icons (PNG / ICO) |
| [assets/ocr-models/](../assets/ocr-models/) | ocrs ONNX models embedded at compile time (`make ocr-models`, gitignored) |

OCR models are embedded at compile time from `assets/ocr-models/`; `SQYRE_OCR_MODELS` overrides them with a directory (see above).

When a build or packaging requirement changes (Make targets, Dockerfiles, CI release jobs, native libraries, linkers, OCR models, release features), the devcontainer must still build every Linux-host release target (`make release`, `appimage`, `flatpak`, `windows`):

- New host tools go in `.devcontainer/Dockerfile`, installed with `cargo install --locked` when they are Rust tools; it is also the CI Linux image. A tool used only inside a nested build image stays in that image.
- Targets that run Docker (`make windows`, AppImage/Flatpak fallbacks) need Docker-outside-of-Docker in both devcontainer.json files; nested `docker run -v` mounts go through `scripts/lib/docker-host-path.sh`.
- The desktop, Android and CI Linux images are stages of one file, `.devcontainer/Dockerfile`, so one edit there updates them all, but only when they are rebuilt: after pulling a change to it, use **Rebuild Container** for a devcontainer. `sqyre-dev-android` is rebuilt by `make android-emulator` or `make android-image`.
- A toolchain bump changes `rust-toolchain.toml`, `ARG RUST_VERSION` in `.devcontainer/Dockerfile` and `scripts/windows/Dockerfile`, and every `dtolnay/rust-toolchain@…` in `.github/workflows/main.yml` together.

---

## Manual setup (without dev container)

Prefer the container when possible. Needs **Rust ≥ 1.100.0**, clang, and X11 libs (`libx11-dev`, `libxtst-dev`, …). See [RUST.md](./RUST.md).

```bash
make            # or: cargo build -p sqyre-app
./bin/sqyre
```

For AppImage on the host, also install `appimage-builder`, `patchelf`, and `squashfs-tools`. For Flatpak, install `flatpak`, `flatpak-builder`, and `ostree` (and ensure user namespaces / bwrap work), or use the Docker fallback in `scripts/linux/packaging/flatpak/build-flatpak.sh`.

---

## Tests

```bash
make test
# or: cargo test
```

Headless CI uses Null* backends / stub hotkeys where hooks are unavailable.

### Coverage

`make coverage` instruments the full workspace (nextest when available), runs tests once, and writes HTML + LCOV + JSON under `target/coverage/` with **no** percentage gate. Requires `cargo-llvm-cov` and `llvm-tools-preview` (preinstalled in the dev container). CI uses this instead of a separate `make test` so the suite is not compiled twice. Normal local `make test` does **not** need these tools.

`make coverage-floors` fails when line coverage drops below the floors in [`scripts/coverage-floors.json`](../scripts/coverage-floors.json):

| Target | Scope | Default floor |
|--------|-------|---------------|
| `sqyre-domain` | whole crate | 83% |
| `varref` | `sqyre-domain` variable-reference grammar | 93% |
| `path_confine` | `sqyre-executor` path confinement | 90% |
| `sqyre-serialize` | whole crate | 93% |
| `sqyre-validate` | whole crate | 84% |
| `sqyre-persist` | whole crate | 77% |
| `sqyre-executor` | whole crate | 85% |

OS-specific crates (`sqyre-capture`, etc.) are intentionally **not** gated. By default floors run a smaller instrumented pass over pure crates only. After `make coverage`, pass `COVERAGE_REPORT_JSON=target/coverage/summary.json` to reuse that report (no second instrumented build) — CI does this. Set `COVERAGE_FLOORS=1` when running `make coverage` to run the floor check automatically after the report.

### README screenshots

In-memory egui goldens live under `docs/images/` (test: `cargo test -p sqyre-app --test docs_screenshots`):

| Asset | Surface |
|-------|---------|
| `main-window.png` | Macro tree + Macros sidebar |
| `add-action-picker.png` | Add Action catalog |
| `data-editor.png` | Data Editor → Coordinates / Points |
| `settings.png` | Settings → Appearance (sidebar layout) |
| `command-palette.png` | Ctrl+K command palette |

```bash
make docs-media
# or: SQYRE_UPDATE_SCREENSHOTS=1 ./scripts/generate-docs-media.sh
```

Needs wgpu (lavapipe in the dev container / CI image).

### Layout sweep

The `layout_sweep` integration test exercises docs-only UI scenes at `1920x1080`, `1280x720`, `1024x640`, `800x600`, `640x480`, `480x360`, and phone sizes `412x915` and `915x412`. Zoom cases model a 1280x720 physical window at 1.5× and 2×.
It checks `word_split`, `clipped_h`/`clipped_screen_*`, `offscreen`, `overlap`, `window_overflow`, `ratchet`, and `no_settle`.

```bash
cargo nextest run -p sqyre-app -E 'binary(layout_sweep)'
SQYRE_LAYOUT_AUDIT=1 cargo nextest run -p sqyre-app -E 'binary(layout_sweep)'
```

Audit mode writes scene PNGs, annotated PNGs, and `findings.jsonl` under `target/layout-audit/`. The known-findings list is `crates/sqyre-app/tests/layout_baseline.txt`; update it with `SQYRE_UPDATE_LAYOUT_BASELINE=1` before the same nextest command. The list should only shrink as findings are fixed.

---

## Debugging

Logs live in `~/.sqyre/logs` (one over 4 MB is set aside as `*.old` at startup):

| File | Written | Use for |
|------|---------|---------|
| `last_site.txt` | Always (`mark_site`) | Hard abort or hang: the last code site reached |
| `crash.log` | On panic | Location, payload, backtrace, last site |
| `diag.log` | With `SQYRE_DIAG=1` or Settings → General → Diagnostic logging | Timeline of `note` / `event_log` / `cap_log` lines |
| `mem.log` | With `SQYRE_MEM=1` or Settings → Diagnostics (`SQYRE_MEM_INTERVAL_MS`, default 5000) | RSS and search-cache samples; `SQYRE_MEM=grow` marks growth |

Stderr always carries `sqyre: …` diag lines. Macro and action problems show in the app's action log, not `diag.log`. Allocation stacks: `make release-bundle-dhat`, run `SQYRE_MEM=1 ./bin/sqyre-bundle-dhat/sqyre`, quit cleanly, and open the `dhat-heap.json` written to the working directory in [dh_view](https://nnethercote.github.io/dh_view/dh_view.html).

Desktop, capture, input or hotkey problems on Linux: run the probe first (see Linux desktops below).

## Linux desktops

`make probe` builds `./bin/sqyre-probe` with `portal-capture` (a plain `cargo build -p sqyre-probe` leaves the portal capabilities `pending`). `./bin/sqyre-probe --json` reports `parity_tier`, each capability's status and backend, and `permissions_needed`; `--human` adds a stderr summary, `--wait-permissions <secs>` waits for grants, and `--require a,b` replaces the required list (default: `capture.open`, `capture.rect`, `windows.list`, `input.open`, `hotkeys.start`, `outline.open`, `grab.open`).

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
