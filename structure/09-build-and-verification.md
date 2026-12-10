# Plan 09: keep the structure from drifting back

Status: planned. Findings: S27, S28. Invariants: I10, I13, and a check for
each invariant that can be checked mechanically. Scope:
`.github/workflows/main.yml`, `Makefile`, `scripts/diff-quality.sh`,
`scripts/coverage-floors.json`, `crates/sqyre-app/Cargo.toml` features,
`crates/sqyre-android/src/bridge.rs`, `android/app/src/main/java/com/sqyre/app/`,
a new test crate or test file for architecture checks.

The CI trigger change ships with plan 00. The fitness tests ship after the
plan whose invariant they check.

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

- **CI on branches** through draft PRs (plan 00 Question); add
  `workflow_dispatch` with a `ref` input for one-off runs.
- **Desktop editor-only:** either add `cargo check -p sqyre-app
  --no-default-features` to `make check`, or remove the desktop editor-only
  build and the gates that serve only it. Owner's call (Questions).
- **`overlay-buttons`:** delete the feature; the buttons are a runtime
  setting (Settings → Overlay), and `native-runtime` already gates the OS
  hosts. If a build without buttons is needed, keep the feature and build it
  in CI. Removing it also updates `scripts/android/build-apk.sh`
  (`ANDROID_FEATURES` default `native-runtime,overlay-buttons`) and
  `scripts/android/check.sh`.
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
- **JNI contract test:** a test that parses the Kotlin sources for
  `external fun` and `@JvmStatic fun` names and compares them with the Rust
  export list and the method-name strings in `bridge.rs`. Headless; runs on
  Linux CI.
- **Coverage floors** for the logic plans create: `MacroKey`,
  `WindowBinding`, `RunnableMacro`, `sqyre_vision::search`, `LibraryHandle`.
  No floor on egui painting.
- **diff-quality** flags new `map_err(|e| …(e.to_string()))` (plan 08) and
  new `#[cfg(target_arch = "wasm32")]`.

## Steps

1. CI: draft-PR flow documented in `docs/DEVELOPING.md`; `workflow_dispatch`
   `ref` input. (With plan 00.)
2. Editor-only desktop decision applied (check added, or gates removed).
3. `overlay-buttons` feature removed (or built off in CI).
4. JNI contract test.
5. Architecture test file with checks 1–2 (after plan 06), then 3 (after
   plan 05), 4 (after plan 01), 5 (after plan 03), 6 (after plan 04). Each
   check is its own commit.
6. Coverage floors added as each plan lands its types.
7. diff-quality rules.
8. Close the owed items from `structural-duplication.md`: Windows CI job for
   `sqyre-app` (install the MinGW C compiler for `ring` in the Windows image),
   and the live checks, recorded in that plan's status line.

## Done when

- Every branch that merges has been built and tested on all three targets
  (I13).
- Each invariant that can be checked mechanically has a failing test when it
  is broken.

## Questions

1. Keep a desktop editor-only build (`--no-default-features`) and check it in
   CI, or drop it and its gates? Recommended: drop it on desktop; keep the
   Android editor-only check that already exists if the APK still ships that
   way.
2. Is a build without overlay buttons needed anywhere? Recommended: no;
   delete the feature.
