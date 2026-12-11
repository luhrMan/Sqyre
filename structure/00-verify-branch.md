# Plan 00: get the branch building everywhere

**End state:** the branch tip passes `make fmt && make check && make test`,
`make windows` and `make android-check`, and is merged into `main`. Later
plans branch from `main` and land through PRs, which CI builds (I13).

## Steps

1. Fix the Android `RunKit` field (`app/run/mod.rs`,
   `refresh_android_overlay_kit`): `library.macros().to_vec()`.
2. Run all three targets; fix each failure in its own commit, naming the
   commit that broke it. The owner runs CI on the branch and reports
   failures until the merge.
3. Merge to `main`.
