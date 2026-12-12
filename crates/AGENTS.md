# Crate agent guide

Apply these constraints throughout `crates/`. Use the `cross-platform` skill for platform/FFI/target-specific work and `crate-boundaries` for detailed hub-extraction guidance.

## Two trees until switch-over (`structure/README.md`)

- **Old frozen:** `sqyre-domain`, `sqyre-serialize`, `sqyre-validate`, `sqyre-persist`, `sqyre-ports`, `sqyre-executor`, `sqyre-ui`, `sqyre-app`, `sqyre-overlay`. Real bug fixes only, each with an Example Map example the new tree must pass; no rewrite changes.
- **New:** `crates/next/sqyre-next-*`; `sqyre-next-domain`, `-fields-derive`, `-serialize`, `-validate`, `-persist`, `-ports`, `-bridges`, `-executor`, `-adapters`, `-theme`, `-ui`, `-app`, `-overlay`; binary `sqyre-next`. Final form; no backwards compatibility inside the new tree. `make next`. `sqyre_next_domain::__private` holds the support paths `#[derive(Fields)]`'s generated code names; nothing else uses it (diff-quality flags it elsewhere in `crates/next/`).
- **Kept:** `sqyre-capture`, `sqyre-input`, `sqyre-hotkeys`, `sqyre-android`, `sqyre-match`, `sqyre-vision`, `sqyre-update`, `sqyre-probe`. Only additive API the adapters need; nothing old-tree uses changes.
- **I24:** no new crate depends directly on an old one; no new crate except `sqyre-next-adapters` depends on a kept one; `sqyre-next-adapters` maps kept types and never an old one; no old or kept crate depends on a new one. `sqyre-next-adapters` is the only new crate naming kept crates. egui only in `sqyre-next-ui` / `sqyre-next-overlay`. Cargo deny, clippy, `architecture.rs`, diff-quality, tests, `make check` / `make test`, `make windows`, `make android-check`, CI, Windows MinGW, both trees. New `#![forbid(unsafe_code)]` unless FFI; only `test-support` / `sandbox`; no normal `test-support`.
- Layer order for new crates follows `structure/README.md` `Target`; per milestone **After** order; one owner; a reason; locks on from first commit; no interim. Copy-only commits separate from behavior; Example Map rule + headless test for behavior.

## Dependency boundaries

Keep dependency arrows downward:

```text
sqyre-app / sqyre-overlay
        ↓
sqyre-executor / sqyre-hotkeys / …
        ↓
sqyre-ports  ← traits, errors, geometry, shared diag façade
        ↑
sqyre-capture / platform adapters implement ports
        ↑
sqyre-domain ← sqyre-persist, -serialize, -validate, -ui
```

- `sqyre-domain` never imports app, capture, executor, or overlay. `sqyre-ports` never imports app, executor, capture, or overlay.
- Platform crates implement ports traits; they do not become the app's public capture API. UI/editor/executor capture goes through `ScreenCapturer`, `OsCapturer`, or shared capturer helpers—not platform modules.
- Use `sqyre_ports` for `note`, `event_log`, `cap_log`, `mark_site`, and log-dir helpers. Do not add a `sqyre-capture` dependency for diagnostics alone. Legitimate app→capture wiring belongs at the native shell boundary and should stay narrow.
- Entities (macros, programs, their points, search areas, items, masks, atlases, overlay buttons, icon variants) change only through `Library::commit` with `EntityOp`s: one commit applies the change, follows it through every reference (passing live holders as `extra`), moves the files and saves, or changes nothing. Preview the same ops with `Library::preview` for a confirm. Views follow a commit by implementing `ChangeObserver`, not by invalidating by hand. Outside `sqyre-persist`, tests build catalogs with `ProgramCatalog::with` / `apply` or from YAML. Only a macro's body edits in place (`Library::macros_mut`).
- Give paint-only UI narrow read views (`CatalogView`) or slices. Partition settings by ownership instead of growing `UserSettings` indiscriminately.
- Prefer extracting subsystem types over adding fields or `impl` blocks to `SqyreApp`, `DataEditor`, catalog/settings hubs, or multi-thousand-line platform files. Update all call sites in the same structural change.

## Action fields

- An action's fields are listed once, in its kind's `action_fields!` entry (or its struct's `field_list!`) in `sqyre-domain/src/action/fields.rs`: wire key, label, `FieldKind`, required/needed, where it shows, unit. Add, rename or drop a field there; the visits, the YAML check and completions, bindings, the reference walk, validate, the pills and tip follow from it.
- Code outside `sqyre-domain` does not match on `ActionKind` to find fields: it visits them (`ActionKind::visit` / `visit_mut`) or looks a spec up with `field_spec!`. Per-kind code is for the editor's layout and for rules that span fields (composite summaries, cross-field checks), not for listing fields.
- A field an action's mode leaves unused is named in `ActionKind::ignores`, not skipped in each consumer.
- **New tree:** every saved type derives its fields with `#[derive(Fields)]` on the type itself, every action included (`ActionKind::Wait(Wait)`); there is no hand-written field list. Each field has an id the derive emits (`Wait::MESSAGE`); code names fields by id, never by wire key. A type's unused-field rule is its `impl Unused` over those ids (empty when it has none). A field flattened through a serde `with` module is one field written under other keys (a `OneOf` or `Toggle`); an enum of one-value variants derives a `OneOf`'s alternatives.

## Errors and API shape

Follow the Rust API Guidelines. Library crates use `thiserror` enums.

- **No `anyhow`, no `Box<dyn Error>`, no `Result<_, String>`, no stringly `pub struct X(pub String)` error wrappers.** A per-crate `Result<T>` alias is fine. These rules apply to new and touched APIs.
- **Preserve causes.** Use `#[from]` / `#[source]`; add context with `X::Y(#[source] E, context)`. Do **not** `.map_err(|e| X::Y(e.to_string()))` or `format!("...{e}")` when `e` is a typed error; `Display` is not `source()`. A downward crate cannot `#[source]` an upper-crate error type (no cycle); use an owned detail or its own error type.
- **Typed `Message` fallback is allowed.** A `Message(String)` (not `Other`/`Backend`/`Platform`/...) variant inside a typed enum is the last resort. Prefer a real variant. **Callers must not match on a string.** `Message` only when no typed source exists; still `#[from]`/`#[source]` real sources. Keep `CaptureError::Message`-style docs.
- **`Clone` / `PartialEq` / `Eq`.** Keep small semantic enums `Clone + Eq` where consumers match. Preserving `#[source]` (`io::Error`, `zbus`, `jni`, `serde_*`, `image`, `regex`, ...) may require dropping `Clone` / `Eq`; decide per type and document it. Do not claim both. A stringly `Message` fallback can stay `Clone + Eq` by not preserving source.
- **Shared vocabulary.** Prefer `sqyre_ports::PortError::{NotFound, NotConfigured, Invalid, Stopped, Message}`; `NotReady` + `CaptureError::is_retryable`; `Unsupported` / `NotConfigured` over re-spelling in `Message`. Preserve `ValidateError`, `ResolveError`, `SerializeError`, `PersistError`, `CaptureError`, `MatchError`, `AutomationError`, `MatchCheckError`, etc.; don't stringify them.
- **Control flow is not an error.** `Break` / `Continue` / `Stopped` / cancellation / retryable-`NotReady` do **not** implement `std::error::Error`, are not `source()`, and are not `Result::Err` failure variants at the boundary; transport internally only; unwrap at boundaries; one `Stopped` mapping.
- Use `unwrap`/`expect` only in tests or truly unreachable paths with a reason. Do not swallow errors without a one-line reason. Never panic out of FFI callbacks.
- No `#[non_exhaustive]` on workspace types; exhaustive matches should surface call sites on breaking changes.
- No backwards compatibility (root `AGENTS.md`): change APIs, call sites, schemas, and migrations directly; do not add compatibility shims such as `#[deprecated]`, alias re-exports, `_legacy`/`_v2` functions, or serde aliases/defaults solely to read old formats. Update `sqyre-validate` and serde round-trip tests when on-disk formats change.

## Clippy and unsafe

- CI runs Clippy with warnings denied. Fix at the source; if unavoidable, use `#[expect(clippy::…, reason = "…")]` on the smallest item, never broad `#[allow]` or weaker workspace lints.
- Use `unsafe` only for FFI or proven invariants, never to dodge the borrow checker. Wrap raw handles in owned types with `Drop`.
- Put `// SAFETY:` on every `unsafe` block and `unsafe impl Send/Sync`, `# Safety` docs on every `unsafe fn`, and explicit `unsafe {}` around operations inside unsafe functions.

## Concurrency

- Prefer `parking_lot` locks. Bind and drop guards before blocking I/O, capture, or calls that take other locks; edition 2021 `if let`/`match` temporaries can otherwise live through all arms.
- Async is confined to portal-related code (`ashpd` plus `pollster::block_on` on a dedicated thread). No tokio/async-std; never block the egui frame—spawn work and poll.

## Logging

- Use the `sqyre_ports` diag façade for native diagnostics, executor run logging through `Executor::log` / `log_timing`, and `sqyre_ui::host::log::warn` for app user-facing stderr.
- Lower crates return errors; a detached thread with no caller may use `eprintln!("sqyre-<crate>: …")`. `println!` belongs only in CLI bins, `--version`/`--help`, and `build.rs`. No `tracing`, `env_logger`, or `log`.
- Never log restore tokens, typed text, or clipboard contents. Do not add per-frame or per-action hot-path diag spam.
