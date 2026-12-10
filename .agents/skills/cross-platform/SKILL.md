---
name: cross-platform
description: >-
  Apply Sqyre conditional-compilation, target, feature, FFI, and shared-versus-
  platform module conventions. Use when editing platform-specific Rust, Cargo
  target dependencies/features, Win32/X11/PipeWire code, OS-neutral public
  surfaces, Android JNI boundaries, or code that must compile on another target.
---

# Cross-platform Rust

Single source for platform conventions; other rules and skills link here.

## Platforms

| Target | Status |
|--------|--------|
| Linux X11 | Shipped (`linux/x11/` in `sqyre-capture`, including the RECORD input watch behind X11 hotkeys) |
| Linux Wayland | Shipped. Portal ScreenCast+PipeWire capture and RemoteDesktop EIS input need `portal-capture` (Linux Makefile targets enable it); foreign-toplevel/AT-SPI windows and layer-shell outline/grab always build; hotkeys use portal GlobalShortcuts with evdev fallback (`linux/wayland/`, `linux/session.rs`). Per-desktop gaps: `linux-desktop-parity` |
| Windows | Bare `.exe`: GDI capture, outline, focus, low-level hooks, layered overlay buttons (`sqyre-capture` `win/`, `sqyre-overlay` `win.rs`) |
| Android | MediaProjection capture, accessibility gestures, app-launch focus via `sqyre-android` (only JNI crate); app picker, SAF document picks, notification Stop/Continue, embedded OCR models, accessibility-overlay macro buttons; no keys, hooks, or folder picks ([`docs/ANDROID.md`](../../../docs/ANDROID.md)). `target_os = "android"` is not `linux` but is `unix` |

Ship formats: Linux AppImage + Flatpak, Windows `.exe`, Android APK. No MSI/Nix unless asked.

## `#[cfg]` vs `cfg!`

- `#[cfg(...)]` removes code at compile time; `cfg!(...)` is a runtime bool and still type-checks on every target.
- Never call platform-only APIs inside `if cfg!(...)`; use `#[cfg]` modules or blocks.
- Platform imports live inside the `#[cfg]` block/module that uses them; do not paper over with `#[allow(unused_imports)]`.
- Cargo: `[target.'cfg(...)'.dependencies]` for OS crates (`x11`, `windows`, `tray-icon`, …).
- Use family predicates (`unix` / `windows`) only when behavior truly matches; usually split `target_os = "linux"` / `"windows"` / `"android"`.

```rust
// CORRECT
#[cfg(target_os = "windows")]
fn capture() { /* Win32 */ }

// WRONG — still type-checked on Linux
fn capture() {
    if cfg!(target_os = "windows") { /* Win32 APIs */ }
}
```

## Features and targets

- Features are additive: enabling one only adds code. No mutually exclusive features; no `cfg(not(feature = …))` that changes enabled behavior; no `x11`/`wayland` features—use `cfg(target_*)` and runtime session detection.
- Custom cfgs must be declared (`[lints.rust] unexpected_cfgs` `check-cfg` or `cargo::rustc-check-cfg`).
- A Linux build only proves Linux cfgs. Touching `win_*`/`cfg(windows)` → `make windows` (or say it was not compiled); `portal-capture` code → `--features portal-capture`.

## FFI (Win32 / X11 / PipeWire)

- `windows` crate only (no `winapi`). Own each handle (`HDC`, `HBITMAP`, `Display*`, `XImage`, PipeWire fds/buffers) in an RAII guard whose `Drop` releases it, so `?`/early returns cannot leak (see `X11State`, `MappedFd`).
- Keep `unsafe` inside the platform module behind safe functions; follow the safety-comment rules in [`crates/AGENTS.md`](../../../crates/AGENTS.md).

## Public surface

- One OS-neutral API across targets: `OsCapturer`, `shared_capturer`, `SharedRunCapturer`, `OsWindowFocuser` (never `X11Capturer`-style names).
- Shared traits (`ScreenCapturer`, `WindowFocuser`, `AutomationBackend`) stay OS-agnostic.
- Wayland vs X11 is a runtime session choice (`linux/session.rs`) behind the same surface, not a parallel API.
- No dual codecs, parallel public APIs, or compatibility shims for the same capability; see root `AGENTS.md`.

## Module layout (platform vs shared)

- **FFI / unsafe / OS types** stay in `#[cfg]` platform modules: `linux/x11/`, `linux/wayland/`, `win/` (or `win.rs`), `android.rs`. `linux/mod.rs` holds Linux code that picks between X11 and Wayland. Name a Windows module `win`, never `windows`, so it cannot shadow the `windows` crate. Extend those modules for new OS calls—do not invent a second Win32/X11 stack.
- **X11 connections and overlay windows**: open a `Display` with `sqyre_capture::linux::x11::display::XDisplay` (registers it with the winit error filter, closes on drop) and build override-redirect windows with `linux::x11::window::OverlayWindow`. Do not call `XOpenDisplay` / `XCloseDisplay` or fill `XSetWindowAttributes` by hand.
- **OS-neutral policy and host-loop logic** (commands, animation state, layout math, shared `HostCmd`-style enums) belongs in shared modules *beside* the platform files, compiled on every relevant target. Prefer extracting a shared core over growing dual mega-files (overlay `linux/x11/` + `win.rs`, mirrored portal helpers, etc.).
- Platform modules call into the shared core; the shared core must not import Win32/X11/PipeWire types. See `crate-boundaries`.
