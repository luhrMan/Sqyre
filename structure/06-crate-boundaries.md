# Plan 06: crate edges that match the layers

Status: planned. Findings: S13, S14, S15, S23, S24, S25, S26. Invariants:
I10. Scope: `Cargo.toml` of every crate, `sqyre-hotkeys`, `sqyre-capture`
(`lib.rs`), `sqyre-overlay`, `sqyre-ui` (`theme/`, `assets.rs`, `icons/`,
`demo_data.rs`), `sqyre-ports` (`x11_input.rs`, `portal_remote.rs`,
`session_desktop.rs`), `sqyre-persist` (`lib.rs`, `fs_name.rs`).
Skill: `.agents/skills/crate-boundaries`.

Depends on plan 05 (services passed down make the splits mechanical) and
plan 03 step 6 (window matching already out of capture).

## Why

### S13 — `sqyre-hotkeys` is two crates in one

It holds OS hooks (X11 RECORD, evdev, Win32, portal shortcuts; 16 globals)
**and** pure state shared between the hook thread and the UI
(`MacroHotkeyBridge`, `ScreenClickBridge`, `MacroRecordBridge`,
`ContinueWaitBridge`, `StopFlag`, `chord_of`, `format_hotkey`, `latch`).

- The executor depends on it for `validate_continue_key` (a domain function
  it re-exports, `hotkeys/src/lib.rs:23-26`) and `format_hotkey` (a one-line
  wrapper over `sqyre_domain::join_keys`) (`executor/src/actions/flow.rs:339, 347`).
- The UI depends on it for the bridges. With `hooks` on (the app default),
  `sqyre-hotkeys` depends on `sqyre-capture`, so the UI's build graph contains
  capture even though UI code never imports it.

### S14 — capture's public surface is its internals

`sqyre-capture` has `pub mod linux` (`lib.rs:11`) and about 40 free
functions. Other crates import platform modules directly:
`sqyre_capture::linux::x11::record` (hotkeys), `…::x11::display::{XDisplay, RootPointer}`
and `…::x11::window::OverlayWindow` (overlay), `…::wayland::*_available`
(app, probe). The earlier decision to keep window primitives in capture
(`structural-duplication.md`, review of `overlay-host-consolidation.md`)
stands; what is missing is a deliberate, named surface for them.

### S15 — overlay pulls in all of the UI

`sqyre-overlay` depends on `sqyre-ui` (70k lines of egui panels) for
`theme::{tokens, brand_s, install_fonts}`, `assets::app_icon_rgba`,
`icons::overlay`, `record::hud`, `host::{log, wake, desktop}`. Its own hosts
paint with a software rasterizer (`raster.rs`); only the sandbox needs egui.

### S23 — Linux types at the top of ports

`LinuxInput`, `X11Input`, `PortalRemoteInput` and COSMIC detection are
exported at the root of the OS-neutral `sqyre-ports`. They are a good
injection seam (capture owns every X display), but sit beside the neutral
traits with no namespace.

### S24, S25, S26 — leftovers

- `sqyre_ui::demo_data` is `pub` and ungated; only tests and
  `test_scaffolding.rs` use it. `icons::demo` is a global store consulted on
  the production icon path (`icons/cache.rs:75, 106, 366, 443, 693`).
- Alias wrappers and re-exports the rules forbid:
  `persist::is_safe_fs_entity_name` wraps validate's; persist re-exports
  `resolve_scalar_int` and serialize's YAML guards; hotkeys re-exports domain
  key functions; match re-exports `MatchMethod`; validate re-exports
  `looks_like_arithmetic`. (The executor's re-export of ports' log and
  highlight types is the same pattern.)
- `cfg(target_arch = "wasm32")` and WASM comments remain after PR #195
  (`app/frame.rs:141, 207`, `app/run/mod.rs:108, 738`,
  `startup/single_instance.rs:5`, `ui/icons/cache.rs:60, 363`,
  `ui/preview_tooltip/mod.rs:329`, `ui/widgets/empty_state.rs:28`,
  `persist/database.rs` "Used by WASM", root `Cargo.toml:59`).

## Decisions

- **Split `sqyre-hotkeys`.** New crate `sqyre-bridges` (pure, no OS deps,
  no globals except the latches it documents) holds the bridges, `StopFlag`,
  `chord_of`/`partition_pending`, `latch`. `sqyre-hotkeys` keeps the OS hooks
  and depends on bridges. UI and executor depend on bridges only.
  `format_hotkey` is deleted; callers use `sqyre_domain::join_keys`.
  New crate approved by the owner (2026-12-10).
- **Capture's surface is explicit.** Replace `pub mod linux` with a
  `pub mod desktop` façade that re-exports exactly the primitives other
  crates use (`XDisplay`, `RootPointer`, `OverlayWindow`, `LayerShellConn`,
  `record`, the `*_available` checks), each documented as "platform
  primitive for overlay/hotkeys". Everything else is `pub(crate)`.
- **Overlay off the UI.** Move `theme::tokens`, `theme::brand_s`,
  `theme::fonts`, `assets` and `icons::overlay` (paint style only) into a
  small `sqyre-theme` crate that holds **the look as plain data, with no
  egui dependency** (owner, 2026-12-10): colours as RGBA, the scales as
  their newtypes, text roles, font bytes, the brand. `sqyre-ui` (plan 11's
  renderer) turns them into egui visuals, spacing and fonts; the overlay's
  rasterizer paints from them directly. `host::wake::DrainWaker` stays in
  `sqyre-ui` as plan 11's `Waker`; the overlay gets its wake-up from the
  app as a callback, so it needs no egui runtime helper. The UI and overlay
  both depend on `sqyre-theme`. `host::log::warn` becomes `sqyre_ports` diag (it already
  is the façade). `record::hud` and `desktop::monitor_for_point` move with
  their only overlay caller or to ports geometry. New crate approved by the
  owner (2026-12-10).
- **Ports namespace.** `sqyre_ports::linux::{LinuxInput, X11Input, PortalRemoteInput, LinuxSessionKind, cosmic_desktop_session}`.
- **Leftovers:** gate demo code behind `test-support`; delete the aliases and
  re-exports and update call sites; delete WASM cfgs and comments.

## Steps

1. **Leftovers first** (small, independent): WASM cfgs/comments (one commit);
   aliases and re-exports (one commit per crate); demo code behind
   `test-support` and the demo icon store out of the production path
   (`IconCache` takes an optional fixture source in tests only).
2. **Ports `linux` namespace** (move-only).
3. **Executor off hotkeys:** call `sqyre_domain::{validate_continue_key, join_keys}`
   directly; drop the dependency.
4. **`sqyre-bridges`:** create, move bridges (move-only), switch UI and
   executor deps. `cargo machete` and `cargo deny` pass.
5. **Capture `desktop` façade:** add it, switch overlay/hotkeys/app/probe
   imports, then make `linux` private.
6. **`sqyre-theme`:** create, move theme/brand/assets (move-only) with
   their egui conversions left in `sqyre-ui`; the overlay takes its wake-up
   as a callback from the app instead of `DrainWaker`; switch overlay;
   remove `sqyre-ui` from overlay's dependencies. Check the
   overlay sandbox (`make overlay-sandbox`).
7. **Crate rules for the edges this plan fixes.** Add to `deny.toml`
   `[bans] deny`: `sqyre-ui` (wrappers `sqyre-app`), `sqyre-hotkeys`
   (`sqyre-app`, `sqyre-probe`), `sqyre-bridges` (`sqyre-app`, `sqyre-ui`,
   `sqyre-executor`, `sqyre-hotkeys`, `sqyre-overlay`), `sqyre-theme`
   (`sqyre-app`, `sqyre-ui`, `sqyre-overlay`). These are left out of plan
   09 step 4a on purpose (owner, 2026-12-10): before this plan they would
   need an exception list. Adjust each list to the edges that actually
   remain after steps 3–6; `cargo deny check bans` names any edge left
   over.
8. **Update `crates/AGENTS.md`'s dependency diagram** and the
   `crate-boundaries` skill to the new edges, and say that a new internal
   edge needs its crate's `wrappers` list changed in the same commit.

## Tests

- `make check` (machete, deny) at each step.
- The crate rules (step 7) are the check for I10; there is no separate
  `cargo metadata` fitness test. `pub mod linux` becoming private (step 5)
  makes `sqyre_capture::linux` imports a compile error.

## Risks

- The two new crates go against the earlier "no new crate for structure's
  sake" decision in `structural-duplication.md`; the owner approved both on
  2026-12-10 because each removes a wrong edge rather than adding a layer.
  Note the change in that plan's review section when step 7 lands.
- `sqyre-theme` must not grow into a second UI crate. It has no egui
  dependency, which `cargo deny` keeps (plan 11 step 46), and its rustdoc
  says what belongs there.

## Done when

- `executor → hotkeys`, `ui → hotkeys`, `overlay → ui` edges are gone (I10),
  and `cargo deny` rejects them if they come back.
- No crate imports `sqyre_capture::linux`.
- No alias wrappers, cross-crate re-exports, ungated demo code or WASM
  leftovers remain.

