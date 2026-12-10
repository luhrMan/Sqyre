# Plan 00: get the branch building everywhere

Status: planned. Findings: S6 (compile part), S28 (CI trigger part).
Invariants: I13. Scope: `crates/sqyre-app/src/app/run/mod.rs`,
`.github/workflows/main.yml`.

## Why

`refactor/sqyre-ui` is 921 commits ahead of `main`. CI runs only on pushes to
`main` and on PRs into it, so none of those commits has been built for
Android or Windows by CI. At least one Android-only error is already in:

```rust
// crates/sqyre-app/src/app/run/mod.rs, refresh_android_overlay_kit (~line 644)
macros: app.workspace.library.macros().clone(),   // &[Macro], field is Vec<Macro>
```

It came from commit `069a2f4d` ("persist: the macros and catalog live in one
Library"), which changed `workspace.macros` (a `Vec`) to `library.macros()`
(a slice). The same types, compiled on their own, give
`E0308: expected Vec<Macro>, found &[Macro]`. The desktop copy of the same
struct uses `.to_vec()` and is fine.

The Desktop devcontainer has no NDK, so `make android-check` cannot run
there. Until the branch passes the Android and Windows checks, no later plan
can show that each of its commits is correct.

## Steps

1. **Fix the Android `RunKit` field.** `macros: app.workspace.library.macros().to_vec()`.
   One-line fix only; plan 02 removes the duplicate construction.
   Check: `make android-check` in the Android devcontainer.
2. **Run every target once.** In the Android devcontainer: `make android-check`.
   In the Desktop devcontainer: `make windows` (or the Windows CI job) and
   `make fmt && make check && make test`. Fix each error in its own commit,
   named after the commit that broke it.
3. **Build branches in CI.** Add `push` for all branches (keeping
   `paths-ignore`) or open a draft PR from this branch into `main` so the
   existing `pull_request` trigger runs. Prefer the draft PR: it needs no
   workflow change and shows the result on the PR. Decide this with the owner
   (see Questions).

## Tests

No new tests. The proof is `make android-check`, `make windows` and the Linux
gate passing on the branch tip.

## Done when

- The branch tip passes the Linux gate, `make android-check` and the Windows
  build.
- Every later commit in these plans is built by CI before it merges.

## Questions

- Should CI run on every branch push (costs runner minutes, especially the
  Android image and Windows), or only through draft PRs into `main`?
  Recommended: draft PRs, plus a `workflow_dispatch` input to pick the branch.
