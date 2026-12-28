---
paths:
  - "crates/sqyre-capture/**"
  - "crates/sqyre-input/**"
  - "crates/sqyre-hotkeys/**"
  - "crates/sqyre-bridges/**"
  - "crates/sqyre-ports/**"
  - "crates/sqyre-probe/**"
  - "crates/sqyre-android/**"
  - "android/**"
---

# Platform: capture, input, hotkeys, Android

Read first: the matching map in `docs/examples/runtime/`, "Debugging" and "Linux desktops" in `docs/DEVELOPING.md`, `docs/ANDROID.md` for Android, and "After the rewrite" in `structure/README.md` for the reshaping still owed.

- Behaviour is the same on every platform unless a map's rule names one. Decisions go in OS-neutral code (`sqyre-ports`, `sqyre-bridges`) with tests; the OS modules only carry them out.
- No crate imports another's platform modules (I10). Errors keep their cause, never `map_err(… to_string())` (I12).
- Check every backend the change reaches: X11, Wayland (portal and layer-shell), Windows, Android. A Linux build compiles only its own.
- `-p sqyre-capture` or `-p sqyre-hotkeys` alone leaves out the portal features. Use the workspace build.
- Headless tests are not evidence for a live desktop. Run `make probe` and check each capability the change touches, or say it was not checked live.
- Diagnose from the logs in `~/.sqyre/logs`, not from the code alone.
