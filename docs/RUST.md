# Sqyre Rust workspace

Cargo workspace at the repo root (egui + PureCV). Shipped CI releases: Linux binary + AppImage + Flatpak, Windows `sqyre.exe` (MinGW cross), and the Android APK.

## Layout

| Path | Role |
|------|------|
| `Cargo.toml` | Workspace manifest |
| `crates/*` | Library + app crates |
| `crates/sqyre-ui/assets/` | Brand SVGs (app shield, steppers) embedded by `sqyre-ui` |
| `crates/sqyre-app/assets/icons/` | Packaging icons (`sqyre.png`, `sqyre.ico`) rasterized from the brand SVG. A test checks the PNG and draws it again: `cargo test -p sqyre-app --test packaging_icon -- --ignored` |
| `assets/ocr-models/` | ocrs ONNX models the tests read with (`make ocr-models`) |

## Crates

| Crate | Role |
|-------|------|
| `sqyre-domain` | Macro + action kinds; `{name}` variable-reference grammar (`varref`) |
| `sqyre-fields-derive` | `Fields` / `View` derives |
| `sqyre-serialize` | YAML codecs |
| `sqyre-validate` | Names / action save checks |
| `sqyre-persist` | `~/.sqyre/db.yaml` + program catalog + user settings / backups |
| `sqyre-ports` | OS-neutral service traits, values and errors |
| `sqyre-bridges` | Pure hook↔UI state |
| `sqyre-theme` | Look as data (no egui types) |
| `sqyre-ui` | The renderer: walk, surfaces, widgets, eframe shell |
| `sqyre-executor` | Runs a validated macro over ports |
| `sqyre-match` | Normalized OpenCV `TM_*_NORMED` methods + mask + peak/dedup |
| `sqyre-vision` | RGB load, match façade, find-pixel, OCR preprocess / ocrs |
| `sqyre-input` | Input ports: XTest on X11, portal EIS on Wayland, SendInput on Windows, arboard |
| `sqyre-capture` | Capture / focus / selection outline (Linux X11, Windows GDI, Android MediaProjection) |
| `sqyre-hotkeys` | OS key and button hooks (`hooks`), desktop shortcuts on Wayland (`portal-shortcuts`) |
| `sqyre-update` | GitHub Releases check + self-replace (Linux binary/AppImage, Windows `.exe`; Flatpak unsupported); pinned downloads of the optional parts |
| `sqyre-overlay` | Floating macro overlay buttons |
| `sqyre-android` | JNI boundary for the Kotlin shell |
| `sqyre-probe` | Desktop session probe |
| `sqyre-app` | Root value, dispatcher, services; Run/Stop macros |
| `sqyre-dev` | Developer commands behind the Makefile (checks, packaging, the Windows and Android builds, the emulator) and CI (`release-plan`); never shipped |

## Develop

Requires **Rust ≥ 1.101.0** (egui 0.38 / PureCV). The repo pins `1.101.0` via [`rust-toolchain.toml`](../rust-toolchain.toml); the `.devcontainer` and Windows cross image match that; OCR is pure-Rust ocrs — no Tesseract/leptonica system libs.

Linux automation/capture need X11 (`libx11-dev`, `libxtst-dev`, `libxinerama-dev`, `libxfixes-dev`). Windows uses GDI capture plus Win32 focus, selection outline, and low-level hotkey hooks (`windows` crate). Android uses MediaProjection capture and accessibility gestures.

From the repo root:

```bash
make                 # debug sqyre
```

```bash
make                 # ./bin/sqyre (debug)
make release         # fmt + check, then ./bin/sqyre (release)
make windows         # fmt + check, then ./bin/sqyre.exe (Docker MinGW cross / native on Windows)
make check           # diff-quality + fmt --check + clippy (-D warnings) + cargo deny + machete
make agent-review    # local read-only review since main; fails on a Block finding
make test            # cargo nextest (falls back to cargo test)
make smoke           # debug bin/sqyre --version
make bench           # criterion (match / vision / serialize; not CI)
make coverage        # llvm-cov nextest → HTML + lcov + summary.json under target/coverage/
make run             # debug build, then bin/sqyre; loads ~/.sqyre/db.yaml
make appimage        # fmt + check, then Linux AppImage
make flatpak         # fmt + check, then Flatpak bundle
```

Or directly:

```bash
cargo nextest run --workspace
cargo run -p sqyre-app
```

Optional host tools (also installed in the `.devcontainer` image): `cargo-nextest`, `cargo-deny`, `cargo-llvm-cov`, `cargo-machete`.

Do not expect X11 inside the container — build there, run the binary on the host.

Host binary: `./bin/sqyre` after `make`, or `./target/debug/sqyre` from cargo. Esc stops a running macro; Esc+Ctrl+Alt+Shift exits (failsafe).

Still improving: Wayland. Windows ships without an MSI.

OCR uses [ocrs](https://github.com/robertknight/ocrs). The ONNX models are an optional download, listed with their hashes in `crates/sqyre-update/src/parts.rs`; the tests use the copies in `assets/ocr-models/` (`make ocr-models`), and `SQYRE_OCR_MODELS=<dir>` names another folder of model files.
