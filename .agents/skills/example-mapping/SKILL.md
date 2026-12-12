---
name: example-mapping
description: >-
  Use Sqyre Example Maps as the behavioral source of truth for features and UI.
  Use when adding or changing user-visible behavior, runtime search/detection,
  domain actions, seeded programs, or docs/examples maps; when resolving map
  Questions or red cards; or when attaching real regression tests to examples.
---

# Example Mapping

Behavioral source of truth: [`docs/examples/README.md`](../../../docs/examples/README.md) and maps under `docs/examples/ui/` / `docs/examples/runtime/`. The same maps govern frozen old and `crates/next` new trees until switch-over; new citations target tests in `crates/next/`. Old real bug fixes add an example that the new tree must also pass. Kept-crate additive API changes do not create map rules unless new adapters rely on them. `structure/README.md` milestones say which tree/file owns each map; `map_citations.rs` runs over `crates/next/` at the `next-maps` parity gate. I24 blocks implementing a new-tree rule by depending on old/kept internals.

## Before coding (UI / feature work)

1. Open or create the relevant map (story / rules / examples / questions / out of scope).
2. Unresolved **Questions** are red cards—batch-ask according to root `AGENTS.md`; do not silently invent consequential behavior.
3. Every new or changed **Example** cites a real `Test: path::fn`, and that test is added or updated in the same change (enforced by `crates/sqyre-app/tests/map_citations.rs`).
4. Prefer widget-local `#[cfg(test)]`; use the full-app harness only when shell wiring is required (`egui-interaction-testing`).

## Do not

- Duplicate scenario prose into rules or skills—keep thin pointers to maps.
- Ship greens without tests.
- Grow hub types to “make the map easier” when a narrower module works (`crate-boundaries`).
