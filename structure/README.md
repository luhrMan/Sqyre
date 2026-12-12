# Structure: whole-codebase plans

Status: planned (2026-12-10, `refactor/sqyre-ui`); plan 5 has begun.
Scope: every crate, the Android shell, build and CI.

[`architecture.md`](architecture.md) is the target and its invariants. Each
plan below states its end state, the findings it fixes, then the fewest
steps that reach it (one step = one commit unless it says otherwise).
History lives in [`docs/plans/`](../docs/plans/).

## Plans

| # | Plan | End state |
|---|------|-----------|
| 0 | [Verify the branch](#0-verify-the-branch) | Branch green on Linux, Windows, Android; merged to `main` |
| 1 | [The model states its own rules](1-model.md) | Each model rule stated once, on its type (defaults, `ignores`, enums, type facts, one action type per behaviour); the field spec derived from the type; one `NameKey`; typed program entities |
| 2 | [One door into the library](2-library.md) | `Library` is the only model; one load, one commit door; nothing is lost on save; every change is a commit; one library-wide undo; one `Command` set |
| 3 | [One run path](3-run.md) | Every run goes through `RunnableMacro`; one `RunOptions`; one running-macro owner; one loop shell; one `sqyre_vision::search` |
| 4 | [Services and crates](4-services-and-crates.md) | Services passed down, no wiring globals; `Jobs`; one `Problems` store; one window matcher and session detector; crate graph matches the layers |
| 5 | [UI from types](5-ui.md) | The UI is one renderer walking the app's root value; screens are not code; every problem an icon at its path |
| 6 | [Error causes and checks](6-checks.md) | No flattened error causes; fewer features; JNI contract generated; the remaining checks |

## 0. Verify the branch

**End state** (I13): the branch tip passes `make fmt && make check && make
test`, `make windows` and `make android-check`, and is merged into `main`.
Later plans branch from `main` and land through PRs, which CI builds.

Fixes **S6** (High: the Android `RunKit` copy does not compile; plan 3 makes
one kit) and **S28** (Med: CI never built this branch; plan 6 removes the
dead feature sets).

Landed ahead of the plans: S1's guard (a `programs:` that does not parse
fails the load, and a library that did not load is never saved over) and
S3's check (Run Macro validates its target). Plan 2 step 1 and plan 3
step 7 replace them with `BrokenEntry` / `LibraryHandle::ReadOnly` and
`RunnableMacro`.

1. Fix the Android `RunKit` field (`app/run/mod.rs`,
   `refresh_android_overlay_kit`): `library.macros().to_vec()`.
2. Run all three targets; fix each failure in its own commit, naming the
   commit that broke it. The owner runs CI on the branch and reports
   failures until the merge.
3. Merge to `main`.

## Order

```text
0 ─┬─► 2.1–2.5 (one door) ─┬─► 1.5–1.7 (derive) ─► 1.8–1.10 (names) ─► 2.6–2.10 (commits)
   │                       └─► 3.2–3.11 (run gate, search)
   ├─► 1.1–1.4 (rules on types) ─► 1.5
   ├─► 3.1 (loop shell) ─► 1.4 (action merges)
   ├─► 1.11–1.13 (enums, type facts), any time
   └─► 4 (services, crates) ─┬─► 1.14–1.17 (program entities)
                             └─► 5.3–5.6 (renderer)
2.6–2.10, 5.2 ─► 5.7–5.12 (pages, each with its commands) ─► 2.11
6: alongside; each error-cause commit right after the plan that churns its
   crate most; each check with the step it guards
```

- Plan 0 first: nothing later can be shown correct on a branch CI has never
  built.
- Plan 2's one door (steps 1–5) next: S1 loses data, and the rules of the
  names, the run gate and the commits are enforced inside the door.
- Plan 1's rules on types (steps 1–4) before its derive, so the derive
  carries one rule of each over and is never written for a type about to
  go. The derive comes right after the door: names, program entities and
  plan 2's commits use it.
- Plan 5's renderer needs plan 4's `Services` and `sqyre-theme`; its pages
  move with plan 2's commands, Settings after plan 3's `RunOptions`, the
  Data Editor after plan 1's program entities.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass;
  moves never share a commit with behavior changes.
- A behavior change cites its Example Map rule
  ([`docs/examples/`](../docs/examples/)) and adds a headless test.
- No backwards compatibility: change APIs, call sites and on-disk schemas
  directly.
- Each invariant is enforced by the strongest mechanism that can express it
  (type or visibility, then `cargo deny`, then clippy, then a test), in the
  same commit that makes it true.
- Windows code is checked by `make windows`, Android by `make
  android-check` (Android devcontainer; until plan 0 merges, the owner runs
  CI on the branch and reports failures).

## Not covered

Algorithm internals of `sqyre-match` / `sqyre-vision`; live behavior on
each desktop; the overlay button hosts, which stay with
[`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md).
