# Structure: whole-codebase plans

Status: planned (2026-12-10, `refactor/sqyre-ui`). Scope: every crate, the
Android shell, build and CI.

[`architecture.md`](architecture.md) is the target and its invariants. Each
plan below states its end state, then the fewest steps that reach it (one
step = one commit unless it says otherwise). History lives in
[`docs/plans/`](../docs/plans/).

## Plans

| # | Plan | End state | Findings |
|---|------|-----------|----------|
| 00 | [Verify the branch](00-verify-branch.md) | Branch green on Linux, Windows, Android; merged to `main` | S6, S28 |
| 01 | [One door into the library](01-library-integrity.md) | `Library` is the only model; one load, one commit door; nothing is lost on save | S1, S9, S10, S11, S29 |
| 02 | [One run path](02-run-path.md) | Every run goes through `RunnableMacro`; one `RunOptions`; one running-macro owner | S3, S6, S8, S17, S18 |
| 03 | [Identity rules](03-identity-rules.md) | One `NameKey`, one window matcher, one session detector | S4, S7, S22, S34 |
| 04 | [Detection pipeline](04-detection-pipeline.md) | One `sqyre_vision::search` for runs, Match Check and the overlay gate | S5 |
| 05 | [Services and problems](05-services-and-state.md) | Services passed down, no wiring globals; `Jobs`; every error a `Problem` icon | S12, S20, S21 |
| 06 | [Crate boundaries](06-crate-boundaries.md) | Crate graph matches the layers; `sqyre-bridges`, `sqyre-theme` | S13–S15, S23–S26 |
| 07 | [Wire formats](07-wire-formats.md) | Program entities are typed domain values with a wire check; counts are types | S16, S47, S48 |
| 08 | [Error causes](08-error-causes.md) | No flattened error causes | S19 |
| 09 | [Build and checks](09-build-and-verification.md) | Fewer features; JNI contract generated; the remaining checks | S27, S28 |
| 10 | [Undoable commits](10-one-crud-surface.md) | Every change is a commit; one library-wide undo; one `Command` set | S2, S30 |
| 11 | [UI from types](11-ui-from-types.md) | The UI is one renderer walking the app's root value; screens are not code | S31–S33, S35–S40, S49 |
| 12 | [One rule per model fact](12-model-rules.md) | One default per field, one relevance rule, enums for closed sets, type facts from the field table, one action type per behaviour | S41–S46, S50–S53 |

## Order

```text
00 ─► 01 ─┬─► 02 ─► 04
          ├─► 03 ─┐
          └─► 11.1 (derive) ─► 03 step 3, 07, 10
00 ─► 12 steps 1–4 ─► 11.1; 12 steps 5–7 any time after 00
05 ─► 06 ─► 07
10 ─► 11.4 (pages; each page carries its commands)
08: per crate, right after the plan that churns that crate most
09: feature removal and early crate rules any time; other checks land with
    the step they guard
```

- 00 first: nothing later can be shown correct on a branch CI has never
  built.
- 01 before 02, 03 and 10: their rules are enforced inside the one commit
  door.
- Plan 11's derive (11.1) right after 01: plans 03, 07 and 10 use it.
- Plan 12's defaults, relevance rule and action merges (steps 1–4) before
  11.1, so the derive carries one rule of each over and is never written
  for a type about to go.
- 11's renderer (11.3) needs 05's `Services` and 06's `sqyre-theme`; its
  pages (11.4) move with plan 10's commands, Settings after 02's
  `RunOptions`, the Data Editor after 07.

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
  android-check` (Android devcontainer; until plan 00 merges, the owner runs
  CI on the branch and reports failures).

## Findings

| ID | Sev. | Finding | Plan |
|----|------|---------|------|
| S1 | High | An unparseable `programs:` loads as an empty catalog; the next save deletes every program. | 01 |
| S2 | High | Undo restores a macro's name in place, outside `commit`. | 10 |
| S3 | High | Sub-macros started by Run Macro are never validated. | 02 |
| S4 | High | Macro names are unique exactly but looked up case-insensitively in some places. | 03 |
| S5 | High | Three image-search orchestrations (executor, Match Check, overlay gate). | 04 |
| S6 | High | `RunKit` built twice; the Android copy does not compile and clones the library every frame. | 00, 02 |
| S7 | Med | Windows Focus Window matches windows differently from every other caller. | 03 |
| S8 | Med | The overlay's running mark follows the list selection, not the run. | 02 |
| S9 | Med | Two commit doors and two load paths. | 01 |
| S10 | Med | The UI writes and deletes entity files outside `commit`. | 01 |
| S11 | Med | `Database` and `Library` are two in-memory models. | 01 |
| S12 | Med | Services reach the UI and executor through six global registries. | 05 |
| S13 | Med | `sqyre-hotkeys` mixes OS hooks with pure bridges. | 06 |
| S14 | Med | `sqyre-capture` exposes `pub mod linux`. | 06 |
| S15 | Med | `sqyre-overlay` depends on all of `sqyre-ui`. | 06 |
| S16 | Med | Program entities are hand-parsed YAML with no schema check. | 07 |
| S17 | Med | Run limits defined twice; `ExecDeps` mixes tunables and services. | 02 |
| S18 | Med | No single "runnable" gate; `validate_macro` called from six places. | 02 |
| S19 | Low | ~130 `map_err(… to_string())` sites. | 08 |
| S20 | Low | Nine bare `thread::spawn` sites plus `BackgroundTasks`. | 05 |
| S21 | Low | Three status surfaces. | 05 |
| S22 | Low | Hotkeys reads the session environment itself. | 03 |
| S23 | Low | Linux-only types at the top of `sqyre-ports`. | 06 |
| S24 | Low | `demo_data` public and on the production icon path. | 06 |
| S25 | Low | Alias wrappers and cross-crate re-exports. | 06 |
| S26 | Low | WASM leftovers. | 06 |
| S27 | Low | The JNI contract is unchecked strings. | 09 |
| S28 | Med | CI never built this branch; dead feature sets. | 00, 09 |
| S29 | Low | Runtime catalog edits outside `commit`. | 01 |
| S30 | Med | CRUD spread over a dozen surfaces with different rules and undo. | 10, 11 |
| S31 | Med | The call site picks the widget for a value (~25 field helpers). | 11 |
| S32 | Low | Layout rules are conventions; 128 accepted audit findings. | 11 |
| S33 | Med | Each Data Editor tab writes its own form lifecycle over string drafts. | 11 |
| S34 | Med | Variables, programs and entities each compare names differently. | 03 |
| S35 | Low | Spacing and sizes are literals per call site. | 11 |
| S36 | Med | Each surface implements dismissal, keys and sizing itself. | 11 |
| S37 | Low | Example Maps organized by history, not building block. | 11 |
| S38 | Med | Colours, strokes, text and drawn widgets styled per call site. | 11 |
| S39 | Med | Repaint and widget state picked per call site. | 11 |
| S40 | Med | egui is a dependency of every UI crate. | 11 |
| S41 | Med | An emptied output variable reloads as its default name and starts writing it. | 12 |
| S42 | Low | `Default` disagrees with the wire default (Image Search blur, coordinate outputs). | 12 |
| S43 | Med | "Unused in this mode" is decided in three places; detection timing, sorting and Navigate Select's device only in the editor; a keyboard select without a key fails only at run time. | 12 |
| S44 | Med | Closed sets stored as strings (match order, hotkey trigger); unknown words act as the default; option lists repeated in the UI. | 12 |
| S45 | Low | Branch, else folder, children and type metadata are hand matches with wildcard arms and a row table. | 12 |
| S46 | Low | A Navigate Key can be placed anywhere and fails only at run time. | 12 |
| S47 | Med | Monitor slots and grid sizes kept valid by about 40 `.max(1)` calls; item grid checked as strings. | 07 |
| S48 | Low | Atlas `disabled` must be a subset of `members`; resolution buckets are three maps sharing one key set. | 07 |
| S49 | Low | Coordinate refs are reparsed strings whose kind is an attribute, not a type. | 11 |
| S50 | Low | Empty strings stand for "none" in validation outcomes; macro delays have no range. | 12 |
| S51 | Med | A press is written three times (Click, Key, Navigate Select's select) with two state enums; Navigate Select's Hold runs exactly like Down; Scroll is a Click button that reads its press state as a direction. | 12 |
| S52 | Low | Loop and While differ only in their stop test, and a count of 0 means "none" for one and "the settings budget" for the other. | 12 |
| S53 | Low | Six copies of the Break / Continue loop shell (Loop, While, For each row, For each cell, Navigate Select, detection repeats); only Loop and Image Search require a name. | 12 |

## Not covered

Algorithm internals of `sqyre-match` / `sqyre-vision`; live behavior on
each desktop; the overlay button hosts, which stay with
[`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md).
