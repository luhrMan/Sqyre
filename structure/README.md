# Structure: whole-codebase plans

Status: in progress on `refactor/sqyre-ui` (plan 0 step 1, plan 1 steps
1–3 and 5, and plan 4's clippy bans done). Scope: every crate, the Android shell,
build and CI.

[`architecture.md`](architecture.md) is the target and its invariants. Each
plan states its end state, the findings it fixes and the fewest steps that
reach it (one step = one commit unless it says otherwise). History lives
in [`docs/plans/`](../docs/plans/).

| # | Plan | End state |
|---|------|-----------|
| 0 | [Verify the branch](#0-verify-the-branch) | Branch green on Linux, Windows, Android |
| 1 | [Model and library](1-model-and-library.md) | Each model rule once, on its type; derived field specs; one `NameKey`; one load and commit door; nothing lost on save; every change a commit with one undo |
| 2 | [Run](2-run.md) | One `RunnableMacro` gate, `RunOptions`, kit, running macro, loop shell and `search` |
| 3 | [Services, crates and checks](3-services-crates-checks.md) | Services passed down; crate graph held by `cargo deny`; error causes kept; dead features gone |
| 4 | [UI from types](4-ui.md) | One renderer walking the root value; screens are not code; every problem an icon at its path |

## 0. Verify the branch

1. ~~Android `RunKit` field~~ (done: `86c4f88f`).
2. `make fmt && make check && make test` (green), `make windows` (green),
   `make android-check` (Android devcontainer); fix each failure in its
   own commit naming the commit that broke it.

Plans continue on this branch until the owner merges it into `main`.

## Order

```text
0 ─┬─► 1.1–1.5 (door) ─┬─► 1.9–1.14 (derive, names) ─► 1.15–1.19 (commits)
   │                   └─► 2.2–2.11 (run)
   ├─► 1.6–1.7 (rules on types) ─► 1.9
   ├─► 2.1 (loop shell) ─► 1.8 (fewer action types) ─► 1.9
   ├─► 1.20–1.22, any time
   └─► 3.1–3.15 (services, crates) ─┬─► 1.23–1.26 (program entities)
                                    └─► 4.2–4.5 (renderer)
1.11, 3.3 ─► 4.1
1.15–1.19, 4.1–4.5 ─► 4.6–4.10 (pages) ─► 4.11, 1.27 ─► 4.12–4.13
3.16–3.22 alongside, each after the step it names
```

## Rules for every commit

- One concern; `make fmt && make check && make test` pass; moves never
  share a commit with behaviour changes.
- A behaviour change cites its Example Map rule and adds a headless test.
- No backwards compatibility.
- Each invariant is enforced by the strongest mechanism that can express
  it, in the commit that makes it true.
- **No interim work.** Hand-drawn screens change only as far as a type
  change forces; nothing a later step replaces is built.
- Windows code is checked by `make windows`, Android by
  `make android-check`.

## Not covered

Algorithm internals of `sqyre-match` / `sqyre-vision`; live behaviour on
each desktop; the overlay button hosts
([`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md)).
