---
paths:
  - "crates/sqyre-ui/**"
  - "crates/sqyre-theme/**"
  - "crates/sqyre-overlay/**"
  - "crates/sqyre-app/**"
---

# UI

Read first: the screen's map in `docs/examples/ui/`, invariants I15–I19 and I24 in `structure/README.md`, and the "Reuse first" table in `docs/DEVELOPING.md`.

- A control comes from `ShowCx` (`sqyre-ui/src/view.rs`) or `sqyre-ui/src/widgets/`, a popup, prompt, menu or window from `Surface`, a size or colour from the theme. The raw egui builders are banned in the root `clippy.toml`, which `crates/sqyre-ui/clippy.toml` repeats; each ban names its replacement.
- Only `sqyre-ui` and `sqyre-overlay` name egui. `sqyre-app` and `sqyre-theme` do not.
- A widget's id is its path, never a name, a tree position or an ad hoc egui id.
- Views read derived data and never compute it. Derived data is rebuilt in `SqyreApp::refresh_derived`; `frame_without_a_commit_recomputes_nothing` (`sqyre-app/src/tests.rs`) guards this.
- Every interaction is an intent. Errors and warnings go through `Problems`.
- Background work goes through `Jobs`, not `std::thread::spawn`. No app state in egui's temporary memory.
- `make docs-media` renders the audit scenes to `target/audit/`: look at the ones a visual change touches.
