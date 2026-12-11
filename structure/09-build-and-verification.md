# Plan 09: keep the structure from drifting back

**End state** (I13, and the checks no other plan owns):

- **Fewer features.** No editor-only build: `native-runtime` and the
  overlay's `runtime` feature are gone (their dependencies are normal ones;
  the gates and stubs are deleted). `hooks` becomes
  `cfg(not(target_os = "android"))`. `overlay-buttons` is deleted (the
  buttons are a runtime setting). What stays: `portal-capture`,
  `dhat-heap`, `test-support`, the overlay `sandbox`.
- **Crate rules** in `deny.toml` for every crate above the leaf layer
  (domain, ports, validate and serialize stay open). Rules whose edges are
  already right land any time; the rest land with plans 04 and 06.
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
  05), and no egui type in `sqyre-ui`'s public items (plan 11).
- **diff-quality** flags new `map_err(… to_string())`, new `wasm32` cfgs,
  and a per-crate `clippy.toml` missing a root ban (clippy does not merge
  them).
- **Coverage floors** on the logic the plans create (`NameKey`,
  `WindowBinding`, `RunnableMacro`, `search`, `LibraryHandle`, the history,
  the walk's placement).
- The owed items from `structural-duplication.md` are closed: the Windows
  CI job for `sqyre-app` (MinGW for `ring`) and the live checks.

## Steps

1. Delete `overlay-buttons`.
2. `native-runtime` unconditional (overlay, then app, then scripts and
   docs); then `hooks` as a target cfg.
3. Crate rules for the edges already right.
4. JNI contract table and generated declarations.
5. `env` accessors per crate, then the ban.
6. diff-quality rules; floors as each plan lands its types.
7. `architecture.rs` after plan 05.
8. Windows CI job and the live checks.
