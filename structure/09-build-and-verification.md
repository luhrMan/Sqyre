# Plan 09: keep the structure from drifting back

Status: planned. Findings: S27, S28. Invariants: I10, I13, and a check for
each invariant that can be checked mechanically. Scope:
`.github/workflows/main.yml`, `Makefile`, `scripts/diff-quality.sh`,
`scripts/coverage-floors.json`, `deny.toml`, `clippy.toml` (root and
`crates/sqyre-ui/`), `crates/sqyre-app/Cargo.toml` features,
`crates/sqyre-android/src/bridge.rs`, `android/app/src/main/java/com/sqyre/app/`,
a new test crate or test file for architecture checks.

The feature removals and the crate rules for already-correct edges can ship
early. Every other check lands in the plan step whose invariant it guards.

## Why

The last round of structural plans (`docs/plans/`) fixed real duplication,
and some of it came back (S5 overlay gate, S17 run limits, S22 session
detection) because nothing fails when it does. Specific gaps:

### S28 — what CI does not see

- **Branches.** CI runs on pushes to `main`, PRs into `main`, nightly and
  manual. A long branch (this one: 937 commits) is never built for Android or
  Windows until its PR; S6 is the result. This branch merges to `main`
  after plan 00 (owner, 2026-12-10), so later plans are built by CI on
  their PRs.
- **Desktop editor-only build.** `make android-check` builds
  `--no-default-features` for Android, but no job builds the desktop app
  without `native-runtime`. There are about 210 `feature = "native-runtime"`
  gates in `sqyre-app`.
- **`overlay-buttons`** is an empty feature (`overlay-buttons = []`) gating
  28 sites. On Linux and Windows it is always on (default); it exists to turn
  the floating buttons off, but no build turns it off.
- **Owed checks** from `docs/plans/structural-duplication.md`: live checks of
  L, F and G on X11, Wayland and Windows, and the Windows CI job for
  `sqyre-app` (needs a C cross compiler for `ring`).

### S27 — the JNI contract is unchecked

`sqyre-android` calls Kotlin by method name and JNI signature strings
(`"showShell"`, `"takeScreenshot"`, `"setRunStatus"`, … in `bridge.rs`); the
Kotlin side declares 13 `external fun`s that match the 13 Rust
`Java_com_sqyre_app_*` exports today. Nothing checks either direction; a
rename on one side fails only at run time on a device.

### No architecture checks

Crate edges, global wiring and forbidden patterns are enforced by review and
`AGENTS.md` only. `cargo deny` and `machete` check external dependencies,
not internal arrows.

## Decisions

- **No CI trigger change** (owner's decision, 2026-12-10). The owner runs CI
  on this branch until plan 00 merges it into `main`; later plans land
  through PRs into `main`, which CI already builds.
- **Remove every editor-only build** (owner's decision, 2026-12-10), on
  desktop and Android. `native-runtime` stops being a feature: its optional
  dependencies (`sqyre-executor`, `-vision`, `-match`, `-capture`, `-probe`,
  `-overlay`, `rayon`) become normal dependencies of `sqyre-app`, and the
  ~210 `feature = "native-runtime"` gates and the `not(…)` stubs go. The
  overlay crate's `runtime` feature (31 gates) goes with it. The only other
  users are `scripts/android/check.sh` (its editor-only line),
  `scripts/android/build-apk.sh` (empty `ANDROID_FEATURES`), and
  `docs/ANDROID.md` / `docs/DEVELOPING.md`.
- **`hooks` follows from that.** Once there is no editor-only build, the
  `hooks` feature only separates Android (no global hooks) from desktop. That
  is a platform difference, so it becomes `#[cfg(not(target_os = "android"))]`
  per the `cross-platform` skill (owner's decision, 2026-12-10).
- **Delete `overlay-buttons`** (owner's decision, 2026-12-10); the buttons
  are a runtime setting (Settings → Overlay).
- **Features that stay:** `portal-capture` (needs libpipewire headers),
  `dhat-heap` (profiling), `test-support`, the overlay `sandbox`.
- **Checks by mechanism, strongest first** (README decision "How
  invariants are enforced"). Each lands in the plan step named, in the same
  commit as the change it guards. What earlier drafts listed as eight
  fitness tests in `architecture.rs` splits like this:

  | Was | Invariant | Now | Lands in |
  |-----|-----------|-----|----------|
  | 1. Allowed internal edges | I10 | `cargo deny` `[bans] deny` with `wrappers` per crate (works on workspace crates; checked by `make deny`) | step 4a below, plan 04 step 6a, plan 06 step 7 |
  | 2. No `sqyre_capture::linux` outside capture | I10 | Visibility: `linux` is private behind the `desktop` façade | plan 06 step 5 |
  | 3. No global wiring registries | I9 | **Test** (`architecture.rs`): any `static` holding `dyn Fn` / `dyn Trait` outside a listed FFI entry point fails. Types cannot forbid a new global. | step 4 below, after plan 05 |
  | 4. `commit` only via `LibraryHandle`; no `Database` outside persist | I1, I3 | Visibility: `Library::commit` and `Database` are `pub(crate)` in persist | plan 01 steps 5, 7 |
  | 5. No `eq_ignore_ascii_case` on user names | I6 | Type: private names (`Macro::name`, `EntityName<K>`, `VarName`), `NameKey` lookups | plan 03 step 5a |
  | 6. No blur / prepare / peaks outside search | I8 | `cargo deny` (only vision uses match) + `pub(crate)` primitives | plan 04 step 6a |
  | 7. Help and icon for every editable key | I15 | Type: the derive's `FieldKey` enums; `help` / `icon` are exhaustive matches | plan 11 step 4 |
  | 8. CRUD labels in their homes; empty layout baseline | I14, I16 | Visibility for CRUD homes (`SearchRow`, `RowMenu`, `UpdatePanel`); **test** for the layout baseline and the accessible-name walk (backstop) | plan 10 step 7, plan 11 step 21 |
  | 9. No literal spacing or size outside the theme | I16 | Type: `Space` / `Size` built only in the theme, `Measured` only in `layout/`, egui sizes only as `Points`, tuning numbers in unit types; clippy for raw sizing calls, the style setters and `Margin`; **test** (`architecture.rs` source scan) for bare float constants and literals that `layout/` and `widgets/` hand egui, which types cannot forbid | plan 11 steps 18g, 18j |
  | 10. One surface type | I18 | Type: exhaustive kind matches, `Keys` only for the key owner; clippy for raw window / area / popup constructors, egui's tooltip calls and key-consume calls outside `layout::surface`; **test** for the kind table and the map table matching `SurfaceKind` | plan 11 steps 26, 27, 31 |
  | 11. One look | I19 | Type: `Color` / `Line` / `Radius` built only in the theme, `Pen` takes only theme types; clippy for colour, stroke, text-style, painter and allocate calls outside `theme/`, `text/` and `widgets/drawn.rs` until plan 11 Phase 11; **test** for tint contrast and the role table | plan 11 steps 18l–18p |
  | 12. egui only in the renderer | I20 | `cargo deny` wrappers for `egui`, `eframe`, `egui-phosphor`, `egui_ltreeview`, `egui_kittest` (`sqyre-ui`, `sqyre-overlay`); type: the app only implements `sqyre_ui::App`; **test** (`architecture.rs`) that no public `sqyre-ui` item names an egui type | plan 11 step 46 |

  `crates/sqyre-app/tests/architecture.rs` therefore holds only checks 3,
  9 and 12's boundary scan, and the JNI contract check if it stays a test (below). It reads source
  files only; no `cargo metadata`.
- **Crate rules that can land early (step 4a).** These edges are already
  what the target allows, so their rules need no exception: `sqyre-overlay`,
  `sqyre-executor`, `sqyre-input`, `sqyre-probe`, `sqyre-update` (each
  wrappers `sqyre-app`); `sqyre-vision` (`sqyre-app`, `sqyre-executor`);
  `sqyre-capture` (`sqyre-app`, `sqyre-hotkeys`, `sqyre-overlay`,
  `sqyre-probe`); `sqyre-android` (`sqyre-app`, `sqyre-capture`,
  `sqyre-input`, `sqyre-overlay`); `sqyre-persist` (`sqyre-app`,
  `sqyre-ui`, `sqyre-overlay`). `sqyre-match` gets its rule with plan 04
  step 6a. `sqyre-ui` and `sqyre-hotkeys` get theirs only with plan 06 step 7
  (owner, 2026-12-10: no exception list for edges plan 06 removes). Lower
  crates (`domain`, `ports`, `validate`, `serialize`) have no rule: any
  crate may depend on them.
- **Per-crate clippy configs.** Clippy reads the nearest `clippy.toml` and
  does not merge it with the root one. `crates/sqyre-ui/clippy.toml` (plan
  01 step 12, plan 05 step 6) therefore repeats the root bans, and
  diff-quality fails if any root `disallowed-*` entry is missing from it.
- **Environment reads (step 6b).** Clippy bans `std::env::var` and
  `std::env::var_os` workspace-wide. Each crate that reads the environment
  keeps its reads in one `env` module of named accessors (the only place
  with the inner `#[expect]`), and build scripts read through
  `build.rs`-local helpers in the same way. Session variables
  (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`) have accessors only in capture's
  session module, so another crate cannot read them without adding an
  accessor in review-visible code (plan 03 S22).
- **JNI contract, generated rather than parsed.** One contract table in
  `sqyre-android` (each native method: Kotlin class, name, JNI signature;
  each Kotlin method Rust calls: name, signature). A `build.rs` step
  writes the Kotlin `external fun` declarations into the Android shell's
  generated sources, and the Rust side takes its method-name and signature
  strings from the same table, so a rename on either side fails the build
  (`make android-check` or the Gradle build) instead of on a device. If
  generating Kotlin from the Rust build turns out not to fit the Gradle
  setup, fall back to a headless test that parses the Kotlin sources and
  compares them with the table, and record why.
- **Coverage floors** for the logic plans create: `NameKey`,
  `WindowBinding`, `RunnableMacro`, `sqyre_vision::search`, `LibraryHandle`,
  `ui::crud`, `widgets::form` (the walk's placement, grouping and hiding).
  No floor on egui painting.
- **diff-quality** flags new `map_err(|e| …(e.to_string()))` (plan 08), new
  `#[cfg(target_arch = "wasm32")]`, and a per-crate `clippy.toml` missing a
  root ban. These stay greps because neither types nor clippy can express
  them; plan 08's typed variants make the first rare.

## Steps

1. Delete `overlay-buttons` (Cargo feature, 28 gates, Android scripts and
   docs).
2. Make `native-runtime` unconditional: dependencies, the overlay `runtime`
   feature, the gates and editor-only stubs, the Android editor-only check
   and APK option, docs. One commit per crate (overlay, then app, then
   scripts and docs). Then turn `hooks` into a target `cfg`.
3. JNI contract table and generated Kotlin declarations.
4. `architecture.rs` with check 3 (global wiring statics), after plan 05.
   The other former fitness checks land in their plans as types,
   visibility or crate rules (table above).
4a. Crate rules for the edges that are already right (list above), one
   commit, any time; `make deny` proves them.
5. Coverage floors added as each plan lands its types.
6. diff-quality rules.
6b. Environment reads behind per-crate `env` accessors, then the clippy ban
   (one commit per crate, the ban last).
7. Close the owed items from `structural-duplication.md`: Windows CI job for
   `sqyre-app` (install the MinGW C compiler for `ring` in the Windows image),
   and the live checks, recorded in that plan's status line.

## Done when

- Every branch that merges has been built and tested on all three targets
  (I13).
- Each invariant that can be checked mechanically has a failing test when it
  is broken.

