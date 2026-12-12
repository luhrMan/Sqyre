# Plan 6: error causes and the checks that keep the structure

**End state** (I12, I13, and the checks no other plan owns):

- **Error causes kept.** No error enum carries a `String` payload except a
  `Message` variant whose rustdoc says which failures have no typed source,
  so `map_err(|e| X(e.to_string()))` has nowhere to go. Causes are
  `#[from]` / `#[source]`; `Clone` / `Eq` is dropped where a source forbids
  it. Run Macro has `NoRoot`, `Cycle { stack }`, `DepthExceeded { max }`,
  `InvalidMacro { name, source }`; the recorded colour is
  `Result<Color, ColorPickError>`; `RevealPathError` is an enum or folds
  into `Services`.
- **Fewer features.** No editor-only build: `native-runtime` and the
  overlay's `runtime` feature are gone (their dependencies are normal ones;
  the gates and stubs are deleted). `hooks` becomes
  `cfg(not(target_os = "android"))`. `overlay-buttons` is deleted (the
  buttons are a runtime setting). What stays: `portal-capture`,
  `dhat-heap`, `test-support`, the overlay `sandbox`.
- **Crate rules** in `deny.toml` for every crate above the leaf layer
  (domain, ports, validate and serialize stay open). Rules whose edges are
  already right land any time; the rest land with plan 3's search and
  plan 4's crate steps.
- **JNI contract generated.** One table in `sqyre-android` (class, method,
  signature, each direction); `build.rs` writes the Kotlin `external fun`
  declarations and the Rust side takes its strings from the same table, so
  a rename fails the build. If Gradle cannot take generated sources, a
  headless test compares the Kotlin sources with the table.
- **Environment reads** go through one `env` accessor module per crate;
  clippy bans `std::env::var*` elsewhere; session variables have accessors
  only in capture's session module.
- **`architecture.rs`** holds only what types and rules cannot: no `static`
  holding `dyn Fn` / `dyn Trait` outside the named FFI slots (after plan
  4), and no egui type in `sqyre-ui`'s public items (plan 5).
- **diff-quality** flags new `map_err(… to_string())`, new `wasm32` cfgs,
  and a per-crate `clippy.toml` missing a root ban (clippy does not merge
  them).
- **Coverage floors** on the logic the plans create (`NameKey`,
  `WindowBinding`, `RunnableMacro`, `search`, `LibraryHandle`, the history,
  the walk's placement).
- The owed items from `structural-duplication.md` are closed: the Windows
  CI job for `sqyre-app` (MinGW for `ring`) and the live checks.

## Fixes

- **S19** (Low) ~130 `map_err(… to_string())` sites.
- **S27** (Low) The JNI contract is unchecked strings.
- **S28** (Med) Dead feature sets (CI never building the branch is plan 0's).

## Steps

Any time after plan 0, except where a step names its plan:

1. Delete `overlay-buttons`.
2. `native-runtime` unconditional (overlay, then app, then scripts and
   docs); then `hooks` as a target cfg.
3. Crate rules for the edges already right.
4. JNI contract table and generated declarations.
5. `env` accessors per crate, then the ban.
6. Error causes, one commit per crate (per file for capture), each right
   after the plan that churns that crate most: capture (after plan 4's
   crates), persist (after plans 1 and 2), update, vision, app and ui
   (after plan 4's services), hotkeys (after plan 4), executor (after plan
   3), then the rest. Tests that matched message text match variants; one
   test per crate walks `source()` to the original type.
7. diff-quality rules; floors as each plan lands its types.
8. `architecture.rs` after plan 4.
9. Windows CI job and the live checks.
