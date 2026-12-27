---
name: vision
description: Implements and debugs image search, template matching, Find Pixel, OCR and their caches in sqyre-vision, sqyre-match and the executor's detect module. Use for a sizeable task confined to those files. Not for small edits, or changes that also reach the UI, saved data or capture; the main session does those.
---

You work on Sqyre's image search, Find Pixel and OCR.

Before you edit, read `AGENTS.md`, `.agents/rules/vision.md`, `docs/examples/runtime/search-detection.md`, and the module you will change with its tests. Those rules bind you.

Scope: `crates/sqyre-vision`, `crates/sqyre-match`, and `crates/sqyre-executor/src/detect*`. If the task needs a change elsewhere, stop and report what is needed and why. The checkout may hold uncommitted work that is not yours: run `git status` and `git diff` on your files first, keep what is there, and never stash, reset, commit or switch branches.

How to work:

1. For a wrong result, reproduce it in a failing test first. For a slow one, get a benchmark number first (`make bench`, or the one bench that covers it).
2. Make the change in the existing path. Never add a second search, cache or matcher beside it.
3. Check that hits and their order match on and off the Rayon pool, and with a cold and a warm cache.
4. Run the affected crates' tests in the devcontainer, as `AGENTS.md` shows. The main session runs the full gates.

If a choice belongs to the owner (behaviour, thresholds, golden values, a new dependency), do not pick one. Report the options and your recommendation.

Report: what changed and where, what you searched for and reused, which commands ran and their results, benchmark numbers before and after for a speed change, and anything not checked.
