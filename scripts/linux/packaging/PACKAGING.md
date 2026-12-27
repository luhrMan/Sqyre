# Packaging Sqyre for Linux

Local and CI builds use **Rust** (`make` → `./bin/sqyre`; `make appimage` / `make flatpak`).

| Path | Contents |
|------|----------|
| `scripts/linux/packaging/appimage/` | AppImage recipe, desktop file |
| `scripts/linux/packaging/flatpak/` | Flatpak manifest, AppStream metainfo |
| `crates/sqyre-dev/src/build/` | The commands behind the Make targets |

App entrypoint: `sqyre-app` → binary name `sqyre`. App ID: `com.sqyre.app`.

---

## AppImage

### Prerequisites

- Rust ≥ 1.100.0, clang, X11 link deps (same as [DEVELOPING.md](../../../docs/DEVELOPING.md))
- [appimage-builder](https://appimage-builder.readthedocs.io/en/stable/intro/install.html), plus `patchelf` and `squashfs-tools`

The **dev container** installs these. PureCV needs **no OpenCV**.

### Build

From the repo root:

```bash
make appimage
```

`cargo run -p sqyre-dev -- appimage` packages an existing `target/dist/sqyre` without building it; CI does this with the `build-linux` binary.

Version: `RELEASE_VERSION`, else the root `Cargo.toml` version marked `-dev` ([Versions](../../../docs/DEVELOPING.md#versions)).

Output: **`bin/*.AppImage`**. `sqyre.AppDir` and build artifacts stay under `scripts/linux/packaging/appimage/`.

After `appimage-builder` finishes the AppDir (`--skip-appimage`, so no intermediate xz pack), `make appimage` packs it with [type2-runtime](https://github.com/AppImage/type2-runtime) (embedded FUSE3; no system `libfuse.so.2`) and **zstd** squashfs. That avoids the multi-second cold start from appimage-builder’s default **xz** payload + old AppImageKit runtime (especially when FUSE is missing and extract-and-run unpacks every launch). The type2 runtime is cached under `scripts/linux/packaging/appimage/.runtime-cache/` and verified by SHA256 (both pinned in `appimage.rs`). Absolute `APPDIR_PATH_MAPPINGS` from the build host are scrubbed before packing.

Cargo uses workspace **`[profile.dist]`** (`codegen-units = 1` on top of thin LTO from `[profile.release]`) for AppImage/Flatpak/Windows/bundle shipping; everyday `make release` uses thin LTO with default codegen-units.

On hosts without `/dev/fuse`, use `APPIMAGE_EXTRACT_AND_RUN=1` (zstd extract is ~sub-second; xz was multi-second). The AppDir binary is stripped (`strip --strip-unneeded`) before packing.

### OCR models

The recipe requires `assets/ocr-models/text-detection.onnx` + `text-recognition.onnx` (run `make ocr-models`) — they are embedded into the binary via `include_bytes!`, so nothing model-related is installed into the AppDir.

---

## Flatpak (Flathub-ready)

Manifest: [`flatpak/com.sqyre.app.yml`](flatpak/com.sqyre.app.yml) — Freedesktop **25.08**, Rust SDK extension. AppStream: [`com.sqyre.app.metainfo.xml`](flatpak/com.sqyre.app.metainfo.xml); `make flatpak` adds the version and its [`CHANGELOG.md`](../../../CHANGELOG.md) notes.

### Prerequisites

Docker. `flatpak-builder` needs user namespaces, which devcontainers block, so `make flatpak` always runs it in Flathub's CI image (`ghcr.io/flathub-infra/flatpak-github-actions:freedesktop-25.08`, `--privileged`, your own UID). flatpak-builder installs the runtimes and SDK extensions the manifest names.

Builds pass `--disable-rofiles-fuse`, so they work without `/dev/fuse`, and `--ccache`. They use half the processors. The runtimes stay in `scripts/linux/packaging/flatpak/.flatpak-builder/docker-home/`, so they are downloaded once.

### Build

```bash
make flatpak
```

Output: **`bin/com.sqyre.app.flatpak`**.

Rebuilds reuse `.flatpak-builder` module cache for the offline
`cargo-vendor` tree; only the `sqyre` module (local dir sources) always
recompiles. Keep that state dir around for faster iteration.

```bash
flatpak install --user bin/com.sqyre.app.flatpak
flatpak run com.sqyre.app
# Capability probe inside the sandbox:
flatpak run --command=sqyre-probe com.sqyre.app --json
```

### Offline crates

Flatpak builds are offline: `flatpak-builder` downloads the crates first, from a list. `make flatpak` writes that list (`cargo-sources.json`, not committed) from `Cargo.lock` for every build. Every dependency has to come from crates.io; a `sqyre-dev` test fails when one does not.

### Sandbox / data / updates

- **No `--filesystem=home`** — Flatpak data is separate from AppImage/native `~/.sqyre`.
- **`--persist=.sqyre`** — required because Sqyre writes `$HOME/.sqyre` (not XDG). Maps to host `~/.var/app/com.sqyre.app/.sqyre`; without it Flatpak uses a tmpfs and every quit resets macros/settings/portal tokens.
- **Finish-args** (see comments in the YAML): X11 + Wayland, Pulse (`--socket=pulseaudio` + read-only `xdg-config/pulse` for the host cookie — cpal’s pure-Rust Pulse client needs it), DRI, `--device=input` (Wayland hotkeys), Notifications, StatusNotifierWatcher (tray), host AT-SPI (`xdg-run/at-spi` + `org.a11y.Bus` for GNOME Wayland window list); ScreenCast/RemoteDesktop via portals. Cue audio falls back to runtime ALSA→libpulse inside Flatpak if Pulse host open fails. Tray uses `ksni` with `disable_dbus_name` under Flatpak (no `--own-name=org.kde.*`).
- **Do not** ship a private `libpipewire` that shadows SPA plugins (same rule as AppImage).
- **In-app auto-update** is disabled under Flatpak (`FLATPAK_ID`); use `flatpak update`.

### Parity check

Treat launch as insufficient. After install on a graphical session, run `sqyre-probe` inside the Flatpak and confirm required caps (`capture.*`, `windows.list`, `input.open`, `hotkeys.start`, `outline.open`, `grab.open`) per [Linux desktops](../../../docs/DEVELOPING.md#linux-desktops). On GNOME Wayland, `windows.list` needs the host AT-SPI finish-args above.

---

## Bundled release (portable directory)

Self-contained **`bin/sqyre-bundle/`** with its linked `.so` deps; the OCR models are embedded in the binary. The binary uses `$ORIGIN/lib` rpath.

```bash
make release-bundle
./bin/sqyre-bundle/sqyre
```

**Fast prototype** (same layout, plain `--release` / no LTO → `bin/sqyre-dev/`):

```bash
make dev
./bin/sqyre-dev/sqyre
```

Requires **patchelf** (installed in the devcontainer). Build on the target glibc family you intend to ship against (same constraint as AppImage). Does **not** run `make check` (unlike `make appimage` / `make flatpak`); run `make check` yourself before shipping.

**Wayland portal capture:** `libpipewire` / `libspa-*` are **not** bundled — the host PipeWire stack (GNOME/KDE already ship it) must provide SPA plugins. Bundling breaks with `can't make support.system handle`.

**Cue audio:** `libasound` is **not** bundled. Playback uses the PulseAudio protocol (PipeWire's pulse socket on current desktops). Bundled Ubuntu `libasound` looks for `libasound_module_pcm_pipewire.so` under `/usr/lib/x86_64-linux-gnu/alsa-lib/`, which Fedora does not have.

---

## Summary

| Format | Command | Main requirement |
|--------|---------|------------------|
| **Bundled dir** | `make release-bundle` | Rust + patchelf |
| **Dev bundle** | `make dev` | Same layout as bundled dir; `--release` (no LTO) → `bin/sqyre-dev/` |
| **AppImage** | `make appimage` | Rust + appimage-builder |
| **Flatpak** | `make flatpak` | Docker (privileged Flathub image, Freedesktop 25.08) |
