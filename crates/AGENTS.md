# Rust practices

Write code a reviewer can follow in one read. Prefer the plain solution. These rules bind all new and touched code; a frozen-tree bug fix does not reshape the old code around it.

## Design

- Make invalid states unrepresentable: enums and newtypes over bool flags, nested `Option`s and stringly values.
- One purpose per module and type; private by default (`pub(crate)` before `pub`). Split a file or type that takes on a second concern instead of growing it.
- Functions take the narrowest input they need (`&str`, `&[T]`, a read view), not a `&mut` hub.
- An abstraction (trait, generic, macro) needs a reason: a second implementation (test fakes count), a crate-layer seam, a compile-time rule, or code generated from one table.
- Match exhaustively on the workspace's own enums: no `_ =>` arm and no `#[non_exhaustive]`, so a new variant shows every call site.
- Names say what a thing is; comments say why, not what. No dead or commented-out code.

## Errors

- Library errors are `thiserror` enums: no `anyhow`, `Box<dyn Error>`, `Result<_, String>` or `String` payload variants; a `Message` variant holds `&'static str`. The one exception, until the switch-over: a kept crate's error travels as `Backend { op, source: BackendCause }` ([`structure/README.md`](../structure/README.md), `next-run`).
- Keep causes with `#[from]` / `#[source]`; never flatten one with `.to_string()`. Callers never match on message text.
- Cancellation and control flow (`Stopped`, `Break`) are not errors.
- `unwrap` / `expect` only in tests or truly unreachable code, with an `expect` message saying why. Never swallow an error silently; never panic across FFI.

## Lints and unsafe

- Clippy denies warnings: fix the cause. If unavoidable, `#[expect(clippy::…, reason = "…")]` on the smallest item, never a broad `#[allow]`.
- `unsafe` only for FFI: a `// SAFETY:` comment on every block, raw handles owned by a type whose `Drop` releases them.

## Platform code

- `#[cfg(...)]` modules, never platform APIs inside `if cfg!(...)`; platform imports live inside the cfg'd module. One OS-neutral public API; shared logic sits beside the platform files, not copied into each.
- Features only add code; none are mutually exclusive.

## Concurrency

- `parking_lot` locks; drop a guard before blocking I/O or taking another lock.
- No async runtime (async stays in portal code). Never block the UI frame: spawn work and poll.

## Logging

- Diagnostics go through the ports crate's diag façade; no `tracing`, `log` or `println!` outside CLI output.
- Never log restore tokens, typed text or clipboard contents.

## Tests

- Test the behavior at the layer that changed. Tests run headless (no display, portal or `/dev/input`) and deterministic (no real sleeps, seeded randomness, no retries hiding a flake).
