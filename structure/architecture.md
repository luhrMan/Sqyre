# Architecture: the target

The plans in this folder move the workspace to this design. Each invariant
names the plans that make it true and the mechanism that keeps it true.

## Crates

```text
app (root value, view state, intent dispatcher, builds Services; no UI code)
 ├─ ui (the renderer; the only egui crate besides overlay) ─ theme (look as data)
 ├─ persist ─ serialize ─ validate ─────────────────────────────┐
 ├─ bridges (pure hook↔UI state)                                │
 ├─ overlay ─ theme, persist, ports                             ├─ domain ─ fields-derive
 ├─ executor ─ vision ─ match                                   │
 │            └─ ports, bridges                                 │
 ├─ capture ─ ports (no `pub mod linux`)                        │
 ├─ input ─ ports ; hotkeys (OS hooks) ─ bridges, capture       │
 └─ update, probe, android ─────────────────────────────────────┘
```

New crates: `sqyre-bridges`, `sqyre-theme` (plan 4), `sqyre-fields-derive`
(plan 1).

## Invariants

| ID | Invariant | Plans | Enforced by |
|----|-----------|-------|-------------|
| I1 | Every library change goes through `LibraryHandle::commit`; nothing edits the library in place. | 2 | Type: `commit` takes only a `Checked` from `preview`; a read-only library has no `Writer`; `macros_mut` deleted |
| I2 | A save never holds less than was loaded unless an op deleted it; unreadable entries survive unchanged. | 2, 1 | Test: load → save round-trip with broken entries |
| I3 | One load path, one commit door, one save-failure report. | 2, 4 | Type: `Database` `pub(crate)`; `Library::load` the only constructor |
| I4 | A macro runs only through one validating gate, from any origin. | 3 | Type: `RunnableMacro` has a private field; executor and `MacroLookup` use it |
| I5 | Each run tunable has one definition and type. | 3 | Type: one `RunOptions` |
| I6 | No two names in one scope share a `NameKey`; every lookup uses it. | 1 | Type: private names; lookups take `&NameKey` |
| I7 | Window membership has one answer on every OS. | 4 | Type: `WindowFocuser` only lists and activates |
| I8 | Every template search runs the same code. | 3 | `cargo deny`: only vision depends on match |
| I9 | No crate installs wiring into a global another crate reads. | 4 | Type: no `host::install`; test: no `static` `dyn` outside FFI slots |
| I10 | Crate edges follow the layers; no crate imports another's platform modules. | 4 | `cargo deny` wrappers; capture's `linux` private |
| I11 | Every persisted type has a typed wire format, schema check and round-trip test. | 1 | Type: `#[derive(Fields)]` gives the wire-check table |
| I12 | Error causes are kept, never flattened to strings across crates. | 6 | Type: no `String` payload variants except a reviewed `Message` |
| I13 | Every commit is built on Linux, Windows and Android before it merges. | 0, 6 | CI on PRs into `main` |
| I14 | An op exists only for what its kind allows; every change is one undo step, except a confirmed delete that removes files, which clears the history. | 2 | Type: capability-bounded `Op` constructors from `entity_kind!`; private `History`; irreversible commits need `Confirmed`. Test: inverse-op property test |
| I15 | The UI is one walk over the root value: a node's type picks its view, its depth its panel, its path its identity; every interaction is an intent; each field kind has one widget; each command shows only where its node's type puts it. | 5 | Type: exhaustive kind matches; search row, row menu and Update strip built only by the renderer; `sqyre-app` cannot name egui |
| I16 | Every size, space, colour, stroke, radius and text style is a theme type only the theme constructs. | 5 | Type: private constructors in `sqyre-theme` |
| I17 | Every error and warning is a `Problem` shown as an icon at its path and at every reference to it. | 4, 5 | Type: `Problems` is the only report API |
| I18 | Every surface is a `Surface` whose kind, derived from what opened it, decides opening, keys, closing and size. | 5 | Type: exhaustive matches over `SurfaceKind`; raw windows only in `surface/` |
| I19 | egui is a dependency only of `sqyre-ui` and `sqyre-overlay`. | 5 | `cargo deny` wrappers on the egui crates |
| I20 | A field's `Default`, wire default and skip predicate are one value; every value round-trips, an emptied one included. | 1 | `wire_default!`; test per `Fields` type that `T::default()` writes only required keys; round-trip property test |
| I21 | Whether a field is used in its value's mode has one answer, `ignores`; an ignored field is unread, unchecked, hidden and kept. | 1 | Type: `ActionKind::ignores` generated from the per-type rules; the walk hides by it. Test: editor shows a field exactly when it is not ignored |
| I22 | A field holding one of a fixed list of words is an enum; an unknown word is a decode error; option lists come only from the enum. | 1 | Type: `string_enum!`; `combo_str` deleted |
| I23 | Facts about an action type (branch, else, children, metadata, where it may go) are read from its field table or one exhaustive match. | 1 | Type: `const fn` over `ActionType::fields()`, no wildcard arms |
