# Plan 09: keep the structure from drifting back

Status: planned. Findings: S27, S28. Invariants: I10, I13, and a check for
each invariant that can be checked mechanically. Scope:
`.github/workflows/main.yml`, `Makefile`, `scripts/diff-quality.sh`,
`scripts/coverage-floors.json`, `crates/sqyre-app/Cargo.toml` features,
`crates/sqyre-android/src/bridge.rs`, `android/app/src/main/java/com/sqyre/app/`,
a new test crate or test file for architecture checks.

The feature removals can ship early. The fitness tests ship after the plan
whose invariant they check.

## Why

The last round of structural plans (`docs/plans/`) fixed real duplication,
and some of it came back (S5 overlay gate, S17 run limits, S22 session
detection) because nothing fails when it does. Specific gaps:

### S28 — what CI does not see

- **Branches.** CI runs on pushes to `main`, PRs into `main`, nightly and
  manual. A long branch (this one: 921 commits) is never built for Android or
  Windows until its PR; S6 is the result.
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
  on the branch and reports failures.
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
- **Architecture fitness tests** in `crates/sqyre-app/tests/architecture.rs`
  (reads `cargo metadata` output and the source tree; no network, headless):
  1. Allowed internal edges (the layer table in `architecture.md`); any other
     edge fails with the edge named. (I10)
  2. No `use sqyre_capture::linux` outside capture. (I10)
  3. No new global wiring registries: a list of allowed `static … Fn` hook
     sites (FFI entry points only); any other `static` holding a
     `dyn Fn`/`dyn Trait` fails. (I9)
  4. No `Library::commit` call outside `LibraryHandle`; no `Database` outside
     persist. (I1, I3)
  5. No `eq_ignore_ascii_case` on macro names outside `MacroKey`. (I6)
  6. No `blur_image` / `prepare_search` / `find_peaks_for_method` outside
     `sqyre-vision::search` and `sqyre-match`. (I8)
  7. Every `Visit` type used as a form has help and an icon for each
     editable key; outside `widgets/` nothing names a leaf control (the
     visibility makes it a compile error; the check names the rule). (I15)
  8. `crates/sqyre-app/tests/layout_baseline.txt` is empty, and the
     kittest accessible-name walk (plan 10 step 22, plan 11 step 21) passes:
     each CRUD label only in its home (plan 10 decision 3), every control named by
     a spec or button label. (I14, I16)
- **JNI contract test:** a test that parses the Kotlin sources for
  `external fun` and `@JvmStatic fun` names and compares them with the Rust
  export list and the method-name strings in `bridge.rs`. Headless; runs on
  Linux CI.
- **Coverage floors** for the logic plans create: `MacroKey`,
  `WindowBinding`, `RunnableMacro`, `sqyre_vision::search`, `LibraryHandle`,
  `ui::crud`, `widgets::form` (the walk's placement, grouping and hiding).
  No floor on egui painting.
- **diff-quality** flags new `map_err(|e| …(e.to_string()))` (plan 08) and
  new `#[cfg(target_arch = "wasm32")]`.

## Steps

1. Delete `overlay-buttons` (Cargo feature, 28 gates, Android scripts and
   docs).
2. Make `native-runtime` unconditional: dependencies, the overlay `runtime`
   feature, the gates and editor-only stubs, the Android editor-only check
   and APK option, docs. One commit per crate (overlay, then app, then
   scripts and docs). Then turn `hooks` into a target `cfg`.
3. JNI contract test.
4. Architecture test file with checks 1–2 (after plan 06), then 3 (after
   plan 05), 4 (after plan 01), 5 (after plan 03), 6 (after plan 04), 7 and
   8 (after plan 11 Phase 7 and plan 10 Phase 4). Each check is its own
   commit.
5. Coverage floors added as each plan lands its types.
6. diff-quality rules.
7. Close the owed items from `structural-duplication.md`: Windows CI job for
   `sqyre-app` (install the MinGW C compiler for `ring` in the Windows image),
   and the live checks, recorded in that plan's status line.

## Done when

- Every branch that merges has been built and tested on all three targets
  (I13).
- Each invariant that can be checked mechanically has a failing test when it
  is broken.

