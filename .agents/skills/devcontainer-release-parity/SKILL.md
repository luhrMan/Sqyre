---
name: devcontainer-release-parity
description: >-
  Keep .devcontainer able to build every Linux-host release target. Use when
  changing Makefile release targets, build Dockerfiles, CI release jobs, native
  libraries/linkers, OCR model inputs, Cargo release features, toolchain
  versions, Flatpak sources, or Windows/AppImage/Flatpak packaging.
---

# Devcontainer release-build parity

Whenever a **build or packaging requirement** changes (Makefile targets, Dockerfiles under `scripts/`, CI release jobs, native libs, linkers, OCR models, Cargo features for release binaries), update [`.devcontainer/`](../../../.devcontainer/) so the container can still produce every release artifact meant to be built from Linux.

## Releases the container must support

| Target | How |
|--------|-----|
| `make` / `make release` | Native in-container (Rust + X11) |
| `make appimage` | Native AppImage tools in the image, or Docker fallback |
| `make flatpak` | Native `flatpak-builder` when bwrap/userns work; else privileged Flatpak builder image via **host Docker socket** |
| `make windows` | Docker MinGW cross (`scripts/windows/`) via **host Docker socket** |

## When you change builds

1. Add new host packages/tools to [`.devcontainer/Dockerfile`](../../../.devcontainer/Dockerfile), or document why they only live in a nested build image.
2. If a target needs Docker (`make windows`, AppImage/Flatpak Docker fallback), keep the **docker-outside-of-docker** feature (or equivalent CLI + `/var/run/docker.sock`) in [`.devcontainer/desktop/devcontainer.json`](../../../.devcontainer/desktop/devcontainer.json) and [`.devcontainer/android/devcontainer.json`](../../../.devcontainer/android/devcontainer.json). Desktop builds the `base` stage (no Android SDK). Android builds the `android` stage for `make android` / the emulator.
3. Keep nested images self-contained ([`scripts/windows/Dockerfile`](../../../scripts/windows/Dockerfile), AppImage path, Flatpak builder image)—the outer container only needs the Docker client + enough deps for native Linux builds.
4. Update [`docs/DEVELOPING.md`](../../../docs/DEVELOPING.md) if the developer workflow changes.
5. Smoke-check from the container mindset: `make release`, `make appimage`, `make flatpak` (or its Docker path), and `make windows` must remain reachable.
6. Toolchain bumps move together: `rust-toolchain.toml`, `ARG RUST_VERSION` in `.devcontainer/Dockerfile` and `scripts/windows/Dockerfile`, every `dtolnay/rust-toolchain@…` in `.github/workflows/main.yml`.
7. `Cargo.lock` changed → rerun `scripts/linux/packaging/flatpak/generate-cargo-sources.sh` (Flatpak builds offline; CI reuses the committed `cargo-sources.json`).
8. `.devcontainer/Dockerfile` is also the CI Linux build image: any tool a Make target or CI step calls is installed there with `cargo install --locked`.
9. Nested `docker run -v` mounts use host paths via `scripts/lib/docker-host-path.sh` (`LOCAL_WORKSPACE_FOLDER`).

## Examples

```text
❌ Add make windows MinGW image but leave the container without Docker CLI/socket
✅ Feature docker-outside-of-docker + scripts/windows/Dockerfile for the toolchain

❌ New release link dep only in CI workflow
✅ Same package (or documented nested image) in .devcontainer/Dockerfile
```
