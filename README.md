<p align="center">
  <img src="crates/sqyre-theme/assets/sqyre.svg" width="120" height="120" alt="Sqyre logo" />
</p>

<h1 align="center">Sqyre</h1>

<p align="center">
  <strong>Free, open-source macro builder and automation tool for Linux and Windows</strong> — automate mouse clicks, keyboard input, and screen-aware steps (image search, OCR, pixel detection) with a visual, no-code tree editor.
</p>

<p align="center">
  <a href="https://luhrman.dev/sqyre/"><img src="https://img.shields.io/badge/website-luhrman.dev%2Fsqyre-5865F2" alt="Sqyre website" /></a>
  <a href="https://github.com/luhrMan/Sqyre/releases/latest"><img src="https://img.shields.io/github/v/release/luhrMan/Sqyre?label=release" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0 license" /></a>
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20Android-informational" alt="Platforms: Linux, Windows, Android" />
</p>

<p align="center">
  <a href="https://luhrman.dev/sqyre/"><strong>Website</strong></a>
  ·
  <a href="https://github.com/luhrMan/Sqyre/releases">Releases</a>
  ·
  <a href="docs/DEVELOPING.md">Developing</a>
  ·
  <a href="docs/RUST.md">Workspace</a>
  ·
  <a href="LICENSE">GPL-3.0</a>
</p>

---

## 📋 Project description

Sqyre is a desktop app for building and running macros **without writing code**. Each macro is a tree of actions: loops and branches for flow control, detection steps when the screen matters, and leaf actions for concrete mouse and keyboard input.

Use it as a macro recorder, auto clicker, keyboard and mouse automation tool, or a no-code alternative to scripting tools like AutoHotkey, with native support for both X11 and Wayland on Linux. Learn more at **[luhrman.dev/sqyre](https://luhrman.dev/sqyre/)**.

Macros, images, masks, and data tables live under **`~/.sqyre/`** (user home on every platform). The catalog of programs, reusable points, search areas, and templates is edited in-app; settings live in `settings.yaml` beside `db.yaml`.

**Platforms**

| Platform | Status |
|----------|--------|
| **Linux** | Shipped on **X11** and **Wayland** (portal ScreenCast / RemoteDesktop + EIS where the session supports them; Permissions settings in-app) |
| **Windows** | Released `.exe` (GDI capture, window focus, selection outline, hotkeys, tray; no MSI) |
| **Android** | Sideload APK (editor + runtime); see [docs/ANDROID.md](docs/ANDROID.md) |

**Stack:** [egui](https://github.com/emilk/egui) · PureCV · [ocrs](https://github.com/robertknight/ocrs).

---

## ✨ Features

### Actions

| Category | Actions |
|----------|---------|
| **Mouse & keyboard** | Move, press (key or mouse button), scroll, type |
| **Detection** | Image search (PureCV; multi-variant icons), OCR (ocrs), find pixel — optional wait-until-found |
| **Variables** | Set (values + expressions), save to file or clipboard |
| **Control flow** | Loop (by count, while a condition holds, or both), break/continue, for each row, for each cell, if |
| **Wait** | Wait (for a time or until a key), prompt |
| **Miscellaneous** | Focus window, run macro, navigate select/key |

### Also in the app

- **Data editor** — programs, items (with icon variants), masks, points, search areas (with a grid of cells), atlases, and overlay buttons, plus two tools: Screen Cap and Match Check
- **Command palette** (`Ctrl+K`) — jump to macros, add actions, open editor tabs
- **Macro recording** — capture moves, clicks, keys, and waits, then review them and add them to the tree
- **Hotkeys** — press or release, multiselect tag filter on the macro list (optional while-focused Program tags), chooser when multiple macros share a chord
- **System tray** — hide / show the main window
- Zip backups of the data directory; in-app auto-update from GitHub Releases (Linux/Windows)
- Global, keyboard, and mouse delays per macro; runtime variable panel while a macro runs

### Screenshots

`make docs-media` renders the app's screens from in-memory egui tests to `target/audit/`.

| | |
|---|---|
| Main window | ![Main window](docs/images/main-window.png) |
| Add action picker | ![Add action picker](docs/images/add-action-picker.png) |
| Data editor | ![Data editor](docs/images/data-editor.png) |
| Settings | ![Settings](docs/images/settings.png) |
| Command palette | ![Command palette](docs/images/command-palette.png) |

---

## 🚀 Quick start

**End users** — grab a build from [GitHub Releases](https://github.com/luhrMan/Sqyre/releases) (overview and docs at [luhrman.dev/sqyre](https://luhrman.dev/sqyre/)):

1. Download the Linux binary / AppImage / Flatpak, or Windows `sqyre.exe`.
2. Run the binary.
3. New to Sqyre? Click the book above the macro list and pick a **template**: a ready-made macro that asks for what it needs when you run it.
4. Create a macro — the root is always a **loop** — add actions from the picker or command palette, then **Run** from the toolbar at the top, a hotkey, or an overlay button.

**Developers** — open the repo in the **dev container** (Rust and X11 link deps are preinstalled), then:

```bash
make            # → ./bin/sqyre (debug)
make run        # debug build, then bin/sqyre
```

> Build in the container; run the Linux binary on a host with a display. See [Developing](docs/DEVELOPING.md) for full setup.

---

## 📦 Installation

### From releases

| Artifact | Notes |
|----------|--------|
| Linux binary / AppImage / Flatpak | Native automation on X11 / Wayland |
| Windows `sqyre.exe` | Portable; no MSI installer |
| Android APK | Sideload build; see [docs/ANDROID.md](docs/ANDROID.md) |

Shipped Linux/Windows builds can check GitHub Releases for updates (Ed25519-signed checksums). Local `-dev` builds skip update checks.

### From source

**Recommended:** use the [Desktop dev container](.devcontainer/desktop/). The [Android dev container](.devcontainer/android/) adds the SDK, NDK, and emulator; use it only for APK builds.

```bash
make                 # debug → ./bin/sqyre
make release         # release → ./bin/sqyre
make appimage        # → bin/Sqyre-*.AppImage
make flatpak         # → bin/com.sqyre.app.flatpak
make windows         # → bin/sqyre.exe (Docker MinGW cross on Linux)
make android         # → bin/sqyre-debug.apk (Android devcontainer)
```

| Goal | Command |
|------|---------|
| Linux binary (default) | `make` / `make sqyre` → `./bin/sqyre` |
| Run without installing | `make run` |
| Release binary | `make release` |
| Windows | `make windows` |
| AppImage | `make appimage` |
| Flatpak | `make flatpak` |
| Android APK | `make android` → `bin/sqyre-debug.apk` |
| ocrs ONNX models (for the tests) | `make ocr-models` |

Override cargo args with `CARGO_FLAGS=...`. Manual host setup (Rust ≥ 1.101.0, clang, X11 libs) is documented in [docs/DEVELOPING.md](docs/DEVELOPING.md) and [docs/RUST.md](docs/RUST.md).

---

## ⚙️ Configuration

### Data directory

| Path | Role |
|------|------|
| `~/.sqyre/` | Default data dir (all platforms; under the user home) |
| `db.yaml` | Macro database |
| `settings.yaml` | User preferences |
| `~/.config/sqyre/data_dir` | Only if you moved the data dir: a text file whose first line is its full path (Windows: `%APPDATA%\sqyre\data_dir`) |

Sqyre has no setting for moving the data dir. To move it, quit Sqyre, move the folder, and write its new full path into the `data_dir` file above. Delete that file to go back to `~/.sqyre/`. On Linux the file is under `$XDG_CONFIG_HOME` when that is set.

### Settings highlights

Most options are edited under **Settings** in the app. Notable areas:

| Area | Purpose |
|------|---------|
| General | Panic key, loop limit, nested Run Macro depth, release held inputs when a macro ends, hotkey tags while a program is focused, diagnostic logging |
| Action defaults | What new actions of each type start with |
| Appearance | UI scale, font size, action colors, compact program headers, hide the app during recording |
| Overlay | How overlay buttons behave, and what new ones look like |
| Sound | Sound cues and volume |
| Permissions | What Sqyre may see, control and listen to; portal grants on Wayland |
| Data | Scheduled zip backups and how many to keep, restore, update checks, start on login |
| Logging | Which types of log messages the terminal shows |

### Environment variables

| Variable | Purpose |
|----------|---------|
| `SQYRE_OCR_MODELS` | Directory containing `text-detection.onnx` + `text-recognition.onnx` |
| `SQYRE_DIAG=1` | Write diagnostic timeline to `logs/diag.log` in the data dir |
| `RELEASE_VERSION` | Stamp release builds for auto-update (maintainers) |

### Optional downloads

Two parts are not in the download, to keep it small. Install them in **Settings → Optional downloads**:

| Part | For | Files |
|------|-----|-------|
| Text recognition (12 MB) | OCR actions | [`text-detection.onnx`](https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx), [`text-recognition.onnx`](https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx) |
| Colour emojis (5 MB) | Emojis in names, in colour | [`Noto-COLRv1.ttf`](https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts/Noto-COLRv1.ttf) |

On a computer without internet, download the files elsewhere and add them there with **Add a downloaded file**. They are kept in `parts/` in the data folder. `SQYRE_OCR_MODELS` names another folder with both models, for testing different weights.

---

## 💻 Usage examples

### Build a macro

1. Launch `./bin/sqyre` (or your release binary).
2. Create a macro — the root is always a **loop**.
3. Add child actions from the picker or **Ctrl+K**.
4. Select an action to edit it in the right panel (coordinates, keys, templates, OCR regions, variables), picking reusable points, search areas, and images from entity pickers.
5. Run from the toolbar at the top, a **hotkey**, an **overlay button**, or after **recording** a sequence.

### Control flow

- **Image search**, **OCR**, **find pixel**, and **if** run child steps only when their condition matches.
- **Loop** / **for each row** / **for each cell** repeat children; **break** / **continue** control those loops.
- **Esc** stops a running macro (change the key in **Settings → General**); **Esc+Ctrl+Alt+Shift** is the failsafe, which stops it whatever that key is.

### Typical workflows

```text
# Image-gated click
Image Search (items, search area) → Mouse Move (found point) → Press (left button)

# OCR branch
OCR (search area, target text) → Type / Press when the text is found

# Data-driven loop
For each row (table) → Mouse Move / Press using row variables
```

## 🧪 Running tests

```bash
make test                 # cargo nextest (falls back to cargo test)
make check                # fmt --check + clippy (-D warnings) + cargo deny
make smoke                # debug bin/sqyre --version (no display)
make coverage             # llvm-cov HTML + lcov under target/coverage/
make coverage-floors      # line-% gates for pure crates
make docs-media           # render the app's screens to target/audit/
make bench                # criterion (local only; not CI)
```

Headless CI uses null backends / stub hotkeys where OS hooks are unavailable. Coverage tooling (`cargo-llvm-cov`) is preinstalled in the dev container. Details: [docs/DEVELOPING.md](docs/DEVELOPING.md).

---

## Security

Sqyre drives mouse, keyboard, and screen capture on your machine. Treat macros and shared `db.yaml` / backup zips as **trusted local automation**.

**Built-in safeguards**

- **Failsafe** — Esc stops a run, or the panic key you chose; Esc+Ctrl+Alt+Shift always does
- **Held-input release** — optionally release keys/buttons still held when a macro ends
- **Loop budgets** — configurable limit on loop passes and on nested Run Macro depth
- **Path confinement** — file save / load actions stay inside the variables folder of the data directory (`..`, absolute paths, and links out of it are refused)
- **Updates** — release checksums are Ed25519-signed; the client verifies `SHA256SUMS.sig` before trusting hashes (fail-closed if the public key is unconfigured)
- **Linux portals** — Wayland capture/input use desktop portals; grant or revoke from **Settings → Permissions**

**Practical advice**

- Only import macros and backups from sources you trust
- Review detection and type/key actions before running someone else’s tree
- Prefer the Permissions panel on Wayland over blanket compositor workarounds
- Keep auto-update enabled on release builds so you receive signed updates

Report security-sensitive issues privately to the maintainer via [GitHub](https://github.com/luhrMan/Sqyre) when possible.

---

## 📝 Contributing

Contributions are welcome. A practical path:

1. Open the repo in the **dev container** (or match the toolchain in `rust-toolchain.toml`).
2. Make focused changes; follow existing crate boundaries (`docs/RUST.md`).
3. Run `make check` and `make test` before opening a PR.
4. Prefer clean breaking changes over compatibility shims (project policy).
5. For platform code, use `#[cfg(target_os = "...")]` modules — not `cfg!()` with platform-only types.

Helpful docs:

- [Image Search](docs/IMAGE_SEARCH.md) — items, search areas and cells, icon variants, waiting
- [Developing](docs/DEVELOPING.md) — build, CI, packaging, coverage
- [Rust workspace](docs/RUST.md) — crate map
- [Documentation index](docs/README.md)

---

## 📄 License

Sqyre is licensed under the **GNU General Public License v3.0** — see [LICENSE](LICENSE).

---

## Donations

If Sqyre saves you time, consider supporting development:

- **Monero:** `85rMS89cS9M8w8cD7ByC1EVXqenx9VBooakM46MLFptN8aRr3uojqfFPUNapWjTk3DPKZy5hadwN6UoGYrt5c7qkTqVWKdU`
- **[GitHub Sponsors — @luhrMan](https://github.com/sponsors/luhrMan)**
