---
name: crate-boundaries
description: >-
  Review Sqyre crate layering, capture/diag boundaries, catalog/settings read
  models, and hub extraction. Use when changing crate dependencies, adding app
  or DataEditor state, threading catalogs/settings through UI, splitting large
  modules, or reviewing wrong-layer and hub-growth risks.
---

# Crate boundaries

The universal invariants live in [`crates/AGENTS.md`](../../../crates/AGENTS.md). Use this skill for detailed extraction and wrong-layer decisions; do not duplicate that policy here.

## Two trees and I24

`structure/README.md` defines frozen old (`sqyre-*` shipping crates), new (`crates/next/sqyre-next-*`; binary `sqyre-next`), and kept crates. Old real bug fixes must add an Example Map example for the new tree; kept additions are only for `sqyre-next-adapters`. New `sqyre-next-*` are final-form and cannot depend on old; only `sqyre-next-adapters` can depend on kept; `sqyre-next-adapters` cannot depend on old; no old or kept crate can depend on new. Follow Target layer arrows, I1–I24, and one-milestone ownership. egui in new only `sqyre-next-ui` / `sqyre-next-overlay`. Apply this alongside current old-tree `Library::commit`, `SqyreApp`, etc.; the sideloaded rewrite is the only dual tree.

## Capture and diag decisions

- UI/editor/executor capture goes through `ScreenCapturer`, `OsCapturer`, or shared capturer helpers—not `sqyre_capture::linux::*` (including `linux::x11`), `win::capture`, or portal modules.
- Use `sqyre_ports` for diagnostics. Do not add or deepen app→capture edges for logging alone; capture code may use the ports façade internally.
- Legitimate app→capture wiring is limited to the native shell/session boundary or `native-runtime` code that must call OS capture entry points. Prefer shrinking that set.

## Catalog and settings

- Create, rename, update and delete entities only through `Library::commit`; see the entity rule in [`crates/AGENTS.md`](../../../crates/AGENTS.md). The persist crate offers no other public way to change a catalog map or the macro list. UI takes a narrow read view (`CatalogView`) or snapshot; do not thread the whole catalog into paint, tooltips, or palettes.
- Partition runtime preferences and UI layout chrome by owner. Defaults live on the partition that owns them; see [`settings-preferences.md`](../../../docs/examples/ui/settings-preferences.md).

## Action fields

- Finding an action's fields is a domain job: visit them or look a spec up with `field_spec!`; don't match on `ActionKind` in UI, validate, serialize or executor code to list them. See "Action fields" in [`crates/AGENTS.md`](../../../crates/AGENTS.md).

## Hub extraction inventory

| Hub | Prefer |
|-----|--------|
| `SqyreApp` | New subsystem types/modules and `impl` blocks on extracted types—not more `SqyreApp` fields |
| `DataEditor` | Owned sub-states (`EditorNav`, `FormDrafts`, `EditorPrompts`, `PreviewState`, `BackgroundJobs`, `MatchCheckTool`); paint/list take `CatalogView` / `CatalogPaint`; `DataEditorCtx` remains the mutable persist/jobs host |
| `ProgramCatalog` / `Library` | Read-only views for UI; changes are `EntityOp`s through `Library::commit` |
| `UserSettings` / settings UI | Partitioned structs and smaller settings panels |
| Overlay `linux/x11/` / `win.rs` / large portal files | Shared OS-neutral modules beside platform files (`cross-platform`) |

Already-extracted app hosts—compose these rather than flattening them back onto `SqyreApp`:

| Type | Owns |
|------|------|
| `MacroListPanel` | Left macro-list open/filter/delete-confirm |
| `layout::sync_viewport_scale` | Main-viewport size tracker on the egui context; dialogs read the one-frame scale event there, not through parameters |
| `paint_metrics` | Shared row/pill sizing used by `tree_chrome` and `var_pills` without a cycle |

Treat a multi-thousand-line file or a type imported by unrelated modules as a signal to extract before adding. A hub split is one concern: update all call sites in that change and leave no shims.

## Wrong-layer examples

```text
❌ sqyre-app imports portal_pipewire / win::capture for a frame
✅ sqyre-app uses ScreenCapturer / shared_capturer

❌ New UI module uses sqyre_capture::note and adds a capture dependency
✅ UI uses sqyre_ports::note without a capture dependency

❌ Pass &mut ProgramCatalog into a paint-only helper
✅ Pass a CatalogView or only the needed slice

❌ Rename an entity, then fix up its references and files by hand
✅ Commit one EntityOp::Rename; references and files follow

❌ Add another field to SqyreApp for a self-contained panel
✅ Own state on the panel type; SqyreApp only holds/composes it
```
