---
name: commit-quality-review
description: >-
  Analyze every git commit and staged/unstaged diff for code smells, refactoring
  opportunities, and project best-practice violations. Use when committing,
  creating a commit, reviewing commits, drafting or updating a PR, inspecting
  git diffs, finishing a code change that will be committed, or when the user
  mentions commit quality or code smells.
---

# Commit quality review

Review **every commit** in scope before treating work as done, even unasked and even for small changes. Green Clippy/tests are not a review.

## Scope

| Situation | Patch |
|-----------|-------|
| About to commit / just implemented | `git status --short`, `git diff`, `git diff --cached` |
| One commit | `git show --format=fuller --stat -p <sha>` |
| Branch / PR / range | `git log --oneline <base>..HEAD`, then `git show` **each** sha (a clean squash can hide a bad intermediate) |

Read the full diff. Ignore lockfile-only noise unless inconsistent with the manifest.

## Commit sequencing

- Commit during the change, without waiting to be asked. Each independently correct unit, surface, or concern gets its own commit; do not accumulate a multi-topic uncommitted tree.
- A structural hub split is one concern even across many call sites. Do not create broken intermediates or shims merely to make the diff smaller.
- For each code commit, run `make fmt` plus a compile check for what changed. The full `make check && make test` gate still applies before declaring the batch done; use the verification skill.
- Match `git log`: `<crate-or-area>: <lowercase what it does>`. Keep one concern per message, with no AI attribution or trailers.
- Regression fixes get their own commit even when tiny. Rule, skill, and documentation changes commit separately from code changes.

## What to check (in the hunks only)

Apply root `AGENTS.md`, `crates/AGENTS.md`, local `git-identity` guidance, and the relevant skills: `cross-platform`, `example-mapping`, `ui-usability`, `egui-layout-gotchas`, and `search-timing-consistency`.

Beyond those sources, flag:

- Duplication that can be extracted without speculation
- A function/type that gained a second responsibility
- Magic values / stringly modes that should be an enum or newtype
- Dead code, unused params, commented-out remnants, debug prints
- Hub growth you introduced (new field/impl on `SqyreApp` / whole-catalog pass-through / settings mega-struct field) when a narrower type was practical
- Visibility widened by accident
- Behavior change without a test when the crate already tests that layer (no display-dependent tests in headless CI; see `testing`)
- Commit shape: one purpose, no generated junk or secrets, message says *why*
- `Cargo.lock` changed without regenerated Flatpak `cargo-sources.json`

Skip drive-by refactors of untouched code and naming/format nits that match surroundings.

## Act

- **Your uncommitted work:** fix Block and Should items, then commit that unit before starting the next one.
- **Existing commits:** report only; do not rewrite history unless asked (except `git-identity` author/trailer fixes on unpushed commits).

## Verdict

- **Block** — correctness, safety, shims, `cfg!` platform APIs, unexplained `unsafe`, swallowed errors, secrets, attribution, weakened test gates (lowered coverage floor, loosened `perf_budget_secs`, unjustified new `#[ignore]`/nextest retries, deleted assertions without replacement), **and new wrong-layer edges** from `crates/AGENTS.md` (e.g. app importing platform capture modules for frames; new non-capture `use sqyre_capture::{note,…}` / capture dep for diag alone; domain/ports importing app/executor/capture). Reasoned `#[ignore = "…"]` for session-dependent checks and the documented nextest `gpu` exception are not violations.
- **Should** — smell or missed local refactor you introduced (including avoidable hub growth on `SqyreApp` / catalog / settings / dual mega platform files).
- **Note** — optional / pre-existing / follow-up.

```
Commit quality <sha|uncommitted>: pass
```

```
Commit quality <sha|uncommitted>: issues found
Block:
- path:line — issue — concrete fix
Should:
- path:line — issue — concrete fix
Note:
- path:line — optional
```

Silence is not a pass. Never approve an undiffed commit or block solely on pre-existing issues.
