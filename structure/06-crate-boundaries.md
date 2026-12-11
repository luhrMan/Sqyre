# Plan 06: crate edges that match the layers

**End state** (I10): the graph in [`architecture.md`](architecture.md), held
by `cargo deny` `wrappers` rules.

- **`sqyre-bridges`** (pure, no OS deps) holds the hook↔UI bridges,
  `StopFlag`, chords and latches. `sqyre-hotkeys` keeps only OS hooks. The
  UI and executor depend on bridges only; `format_hotkey` is gone (callers
  use `sqyre_domain::join_keys`).
- **Capture's surface is explicit:** `pub mod desktop` re-exports the
  primitives overlay, hotkeys, app and probe use; `linux` is private.
- **`sqyre-theme`** is the look as plain data, no egui: palette, scales,
  text roles, fonts, brand, icons. `sqyre-ui` turns it into egui style; the
  overlay's rasterizer paints from it directly and gets its wake-up from
  the app as a callback. `overlay → ui` is gone.
- **Ports** groups Linux types under `sqyre_ports::linux`.
- No `pub` demo data (behind `test-support`, off the production icon path),
  no alias wrappers or cross-crate re-exports, no WASM leftovers.

## Steps

1. Leftovers: WASM cfgs; aliases and re-exports (one commit per crate);
   demo data behind `test-support`.
2. Ports `linux` namespace (move-only).
3. Executor off hotkeys.
4. `sqyre-bridges` (move-only), UI and executor switched.
5. Capture `desktop` façade; `linux` private.
6. `sqyre-theme` (move-only); overlay off `sqyre-ui` (check
   `make overlay-sandbox`).
7. `cargo deny` rules for `sqyre-ui`, `sqyre-hotkeys`, `sqyre-bridges`,
   `sqyre-theme`; `crates/AGENTS.md` diagram and the `crate-boundaries`
   skill updated (a new internal edge changes its crate's `wrappers` in the
   same commit).
