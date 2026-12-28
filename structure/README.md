# Structure

The crate tree, its invariants, and the work still owed after the rewrite
landed. History lives in git.

## Crate tree

```text
app (root value, view state, intent dispatcher, builds the platform services; no UI code)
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

| Crate | Role |
|-------|------|
| `sqyre-app` | Root value, view state, intent dispatcher, services |
| `sqyre-ui` | The renderer; the only egui crate besides overlay |
| `sqyre-theme` | Look as data, and the app icon; names no egui type |
| `sqyre-overlay` | Overlay buttons and marks |
| `sqyre-persist` | Data folder, library door, settings |
| `sqyre-serialize` | YAML codecs |
| `sqyre-validate` | Name and action checks |
| `sqyre-domain` | Macros, actions, names, expressions |
| `sqyre-fields-derive` | `Fields` and `View` derives |
| `sqyre-ports` | OS-neutral service traits, values and errors |
| `sqyre-bridges` | Pure hook↔UI state |
| `sqyre-executor` | Runs a validated macro over ports |
| `sqyre-vision` | Search and OCR |
| `sqyre-match` | Template match kernels |
| `sqyre-capture` | Capture, focus, monitors, windows |
| `sqyre-input` | Pointer, keys, clipboard |
| `sqyre-hotkeys` | OS hooks |
| `sqyre-update` | Release check and self-replace |
| `sqyre-probe` | Desktop session probe |
| `sqyre-android` | JNI boundary |
| `sqyre-dev` | Developer commands behind the Makefile and CI; nothing depends on it and it never ships |

Data lives in `~/.sqyre`, with the pointer file under `~/.config/sqyre/`.

## Invariants

| ID | Invariant | Enforced by | Where |
|----|-----------|-------------|-------|
| I1 | Every library change goes through `LibraryHandle::commit`; nothing edits the library in place. | Type: only a `Checked<'_>` from `preview` commits, and it borrows the `Writer`, so it cannot go stale; a read-only library has no `Writer`; no `macros_mut` exists | `sqyre-persist`, `sqyre-app` |
| I2 | A save never holds less than was loaded unless an op deleted it; unreadable entries survive unchanged. | Test: load → save round-trip with broken entries | `sqyre-persist` |
| I3 | One load path, one commit door, one save-failure report. | Type: `Database` `pub(crate)`; `Library::load` the only constructor | `sqyre-persist`; `sqyre-ui` (the report) |
| I4 | A macro runs only through one validating gate, from any origin. Sub-macro cycle and depth limits stay runtime checks (they depend on the lookup). | Type: `RunnableMacro(Arc<Macro>)` has a private field and is read-only; built once at load and at each commit that changes the macro, never on lookup; executor and `MacroLookup` use it | `sqyre-validate`, `sqyre-persist`, `sqyre-executor` |
| I5 | Each run tunable has one definition and type. | Type: one `RunOptions` | `sqyre-domain`, `sqyre-executor` |
| I6 | No two names in one scope share a `NameKey`; every lookup and comparison uses it. Names are entity names, variable names and tags. | Type: private names (`EntityName<K>`, a variable's `EntityName<kind::Variable>`, `TagName`); lookups take `&NameKey` | `sqyre-domain`, `sqyre-persist` |
| I7 | Window membership has one answer on every OS. | Type: `WindowFocuser` only lists and activates | `sqyre-ports`; capture reshape still owed |
| I8 | Every template search runs the same code. | `cargo deny`: only vision depends on match | `sqyre-vision` |
| I9 | No crate installs wiring into a global another crate reads. | Type: no `host::install`; test: no `static` `dyn` outside FFI slots | `sqyre-app` architecture tests |
| I10 | Crate edges follow the layers; no crate imports another's platform modules. | `cargo deny` wrappers; capture's `linux` private | architecture tests; capture reshape still owed |
| I11 | Every persisted type has a typed wire format, schema check and round-trip test. | Type: `#[derive(Fields)]` gives the wire-check table | `sqyre-domain`, `sqyre-persist` |
| I12 | Error causes are kept, never flattened to strings across crates. | Type: no `String` payload variants; the reviewed `Message` holds `&'static str` | every crate; platform crates still owed |
| I13 | Every PR into `main` is built on Linux, Windows and Android at its tip before it merges; each commit passes the Linux gate (the commit rule). | CI on PRs into `main` | CI |
| I14 | An op exists only for what its kind allows; every change is one undo step, a delete that removes files included (its files go to the trash). Placement under a parent stays a runtime check in `preview` (the tree is built at runtime). | Type: sealed capability traits from domain's `kinds!` table bound the `Op` constructors; private `History`, read only as `UndoState`. Test: inverse-op property test | `sqyre-persist` |
| I15 | The UI is one walk over the root value: a node's type picks its view, its depth its egui panel, its path (identities, never names or tree positions) its egui `Id`; every interaction is an intent; each field kind has one widget; each command shows only where its node's type puts it; the walk reads derived data and never computes it. | Type: exhaustive kind matches (`deny(clippy::wildcard_enum_match_arm)` in the walk's match modules); search row, row menu and Update strip built only by the renderer; `sqyre-app` cannot name egui. Test: frames without a commit compute no derived data | `sqyre-ui`, `sqyre-app` |
| I16 | Every size, space, colour, stroke, radius and text style is a theme type only the theme constructs; `sqyre-ui` builds the one `egui::Style` and font definitions from them (the theme names no egui type, owner, 2026-12-13). | Type: private constructors in `sqyre-theme`; I19's deny rows | `sqyre-ui` |
| I17 | Every error and warning is a `Problem` shown as an icon once, at the nearest place to its path that shows: its field, its row, the closed row or group that hides it, or its entity's list row. The status line sums up them all. | Type: `Problems` is the only report API | `sqyre-ui` |
| I18 | Every surface is a `Surface` whose kind, derived from what opened it, picks the egui container that does its opening, keys, closing and size. | Type: exhaustive matches over `SurfaceKind` (`deny(clippy::wildcard_enum_match_arm)` in `surface/`); raw windows only in `surface/` | `sqyre-ui` |
| I19 | egui is a dependency only of `sqyre-ui` and `sqyre-overlay`. | `cargo deny` wrappers on the egui crates | `deny.toml` |
| I20 | A field's `Default`, wire default and skip predicate are one value; every value round-trips, an emptied one included. | `wire_default!`; omitted-defaults and round-trip tests | `sqyre-domain` |
| I21 | Whether a field is used in its value's mode has one answer, `ignores`; an ignored field is unread, unchecked, hidden and kept. | Type: `ActionKind::ignores(FieldId)` over ids the derive emits, so a misspelled field does not compile; test: the walk shows a field exactly when it is not ignored | `sqyre-domain`; `sqyre-ui` (hiding) |
| I22 | A field holding one of a fixed list of words is an enum; an unknown word is a decode error; option lists come only from the enum. | Type: `string_enum!`; option lists only from `ALL` | `sqyre-domain` |
| I23 | Facts about an action type are read from its field table or one exhaustive match. | Type: `const fn` over `ActionType::fields()`; `deny(clippy::wildcard_enum_match_arm)` in `action/fields.rs` and `action/meta` | `sqyre-domain` |
| I24 | View state belongs to one area of `sqyre-app`; `Core` holds services and library data, never what is selected, typed or open; areas meet only in `SqyreApp`, which orders and routes. An area commits through `Core` and returns `Request`s for what another area does; only `SqyreApp` refreshes, so after a commit a handler reads the library, never derived rows. | Type: areas have private fields. Test: only the coordinator files name `SqyreApp`. What `Core` holds is a review rule | `sqyre-app`; its architecture tests |

**Not covered:** algorithm internals of `sqyre-match` / `sqyre-vision`;
the overlay button hosts
([`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md)).

Deferred, each waiting on the owner:

- **Merge** on a rename onto a taken name (programs, items, macros): the
  entity taking over gains the belongings it lacks (per resolution bucket
  for points and search areas; overlay buttons per program for macros).
  Today a rename onto a taken name offers Overwrite or Clear. It would add
  a third resolution path to every kind.
- More list sort keys (created, modified, per-kind fields); created and
  modified would need timestamps stamped by `commit`.
- The **move-data-folder entry point** and a list search row's
  **refresh action** stay deferred (owner, 2026-12-15; a
  typed-path entry point was considered and not taken), refresh
  included (a library rescan, not a pick); the hub's Screen Cap /
  Show-Hide satellites stay deferred with them, needing their own
  capture/window-toggle service design — none is stubbed.

- **Typed edit targets:** an area of `sqyre-app` recognises its controls by
  text, such as `Segment::Field("variant-pick")`, so a misspelled or renamed one
  compiles and the control silently does nothing. Typed targets would make
  that a compile error, one area at a time. It changes `sqyre-ui`, so it needs
  a plan of its own.

## After the rewrite

The platform crates, reshaped in place, one commit each:

- **Capture:** a `pub mod desktop` façade with `linux` private (S14);
  Windows Focus Window goes through `WindowBinding` and the per-OS
  matching goes (S7, `make windows`); the `cargo deny` row for capture.
- **Hotkeys:** takes the session kind from its caller, and
  `LinuxSessionInfo::detect` is the only session-env reader (S22); the pure
  bridges now in `sqyre-bridges` go (S13); `hooks` becomes
  `cfg(not(target_os = "android"))`.
- **Input:** `PROCESS_INPUT` goes; the `HeldInputs` it implements holds
  the state (S12).
- **Vision:** its primitives `pub(crate)`, `ImageBuf` from ports.
- **Android JNI:** one table in `sqyre-android`; `build.rs` writes the
  Kotlin `external fun`s (or a test compares them); codes that cross into
  Kotlin are `#[repr(i32)]` with `const _: () = assert!(Kind::X as i32 ==
  3)` per value (S27).
- **Every platform crate:** env reads through its env module, under the
  clippy ban; error causes kept (I12, S19), and with the last one the
  diff-quality `map_err(… to_string())` flag goes; WASM cfgs, alias
  wrappers and re-exports go (S24–S26); `portal-capture` off Linux is a
  `compile_error!` in `sqyre-capture/src/lib.rs` (S28).
