# Plan 08: keep error causes

Status: planned. Findings: S19. Invariants: I12. Scope: every crate,
heaviest first. Rules: [`crates/AGENTS.md`](../crates/AGENTS.md) "Errors and
API shape".

Rolling plan: each crate's step runs right after the plan that restructures
that crate most (so a file is churned once), or on its own if no plan touches
it.

## Why

`crates/AGENTS.md` says: no `Result<_, String>`, no stringly error wrappers,
and preserve causes with `#[from]` / `#[source]` instead of
`map_err(|e| X(e.to_string()))`. The code mostly follows the first two and
mostly not the third:

- About 130 `map_err(|e| X(e.to_string()))` or `map_err(|e| X(format!(…)))`
  sites. By crate: capture 49, persist 15, ui 12, vision 11, app 11,
  update 9, hotkeys 6, executor 6, validate 4, input 3, and one each in
  serialize, overlay, match and domain.
- Worst files: `capture/src/linux/wayland/atspi_windows.rs` (15),
  `update/src/lib.rs` (9), `persist/src/backup.rs` (9),
  `vision/src/ocr_engine.rs` (7), `capture/.../portal_pipewire/pw_thread.rs`
  (7), `persist/src/programs/resolve.rs` (6), `app/src/android/screen_pick.rs`
  (6), `ui/src/tree/history.rs` (4).
- `Result<String, String>` for a recorded color
  (`ui/src/action_tooltip/session.rs:84`, `app/src/shell/action_sessions.rs:109`).
- `pub struct RevealPathError(pub String)` (`ui/src/host/mod.rs:37`).
- `ExecError::Message(format!(…))` for structured failures in Run Macro
  (`executor/src/actions/submacro.rs:20-36`): no root, cycle, depth.

Effects: diagnostics lose the underlying `io::Error`, `zbus::Error`,
`image::ImageError`; callers can only show text; tests match on strings.

## Decisions

- Each crate gets the variants it needs with `#[source]`; `Message` stays
  only where no typed source exists (as the rules allow).
- **Make flattening hard to write.** When a crate's step lands, its error
  enums keep no `String`-payload variant except a `Message` whose rustdoc
  says which failures have no typed source. With nowhere to put
  `e.to_string()`, `map_err(|e| X(e.to_string()))` stops compiling for
  every other variant; review of a new `Message` use is the remaining
  gate, and diff-quality (plan 09) flags new `map_err(… to_string())`.
- `Clone`/`Eq` is dropped where a source makes it impossible, and the type's
  rustdoc says so (per the rules).
- Run Macro gets real variants: `NoRoot`, `Cycle { stack }`,
  `DepthExceeded { max }`, `InvalidMacro { name, source }` (the last from
  plan 02 step 1).
- The recorded-color result becomes `Result<Color, ColorPickError>`.
- `RevealPathError` becomes an enum (`NotSupported`, `Io(#[source] io::Error)`,
  `Android(#[source] …)`), or disappears into `Services` (plan 05).

## Steps

One commit per crate (or per file for capture), in this order: capture
(after plan 06), persist (after plan 01/07), update, vision, app (after
plan 05), ui (after plan 05), hotkeys (after plan 06), executor (after
plan 02), the rest.

For each: replace stringification with `#[from]`/`#[source]` variants, fix
tests that matched on strings to match on variants, and keep `Display`
messages user-readable (`user_error_detail` already walks `source()`).

## Tests

- Tests that asserted message text assert the variant instead.
- One test per crate that walks `source()` of a representative error and
  finds the original type.

## Done when

- No error enum outside the reviewed `Message` variants carries a bare
  `String` payload (compile check: there is no variant to flatten into).

- No `map_err(|e| …e.to_string())` across a crate boundary remains (I12).
- `grep` for the patterns above returns only reviewed, commented exceptions
  inside a crate where the source type cannot be named (none expected).

## Follow-up

- A Clippy lint cannot catch `e.to_string()` inside `map_err`. Plan 09 adds a
  `diff-quality` check that flags new occurrences.
