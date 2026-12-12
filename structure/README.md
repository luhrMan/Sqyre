# Structure: the whole-codebase refactor

Scope: every crate, the Android shell, build and CI, on `refactor/sqyre-ui`
until the owner merges it into `main`. This file is the target, its
invariants and the steps that reach it; history lives in git.

**Done:** the Android `RunKit` fix (`86c4f88f`); the library door —
`BrokenEntry` for programs, `Library::load` / `save` with `Database`
`pub(crate)`, `LibraryHandle` with `LiveHolders`, `RuntimeCatalog<'_>`,
the process icon as `SetImage`, `save_screen_cap`, no file writers in
`sqyre-ui`; rules on types — `wire_default!`, `ignores`, closed sets as
enums, type facts and placement from the field tables, `EntryCheck`,
bounded macro delays; the loop shell; clippy bans on raw `DragValue` and
`ComboBox` (`841af1e2`).

## Rules

For every step:

1. **Final form only.** A step writes code in its end shape. If a later
   step would edit what it writes, merge the two or order this one after.
2. **No consequence steps.** Deleting what a step makes dead, the check
   that locks it, its coverage floor, a dropped dependency or a test lock
   belong to that step. Whichever step removes an item's last use deletes
   the item.
3. **One owner.** Every file, check and type is written by one step.
4. **A reason.** A step names the invariant it makes true or the finding
   it fixes.

For every commit (one step is one commit unless it says otherwise):

- One concern; `make fmt && make check && make test` pass; moves never
  share a commit with behaviour changes.
- A behaviour change cites its Example Map rule and adds a headless test.
- No backwards compatibility.
- Hand-drawn screens change only as far as a type change forces.
- Windows code is checked by `make windows`, Android by
  `make android-check`.

**Order.** Sections group steps by area; **After** gives the order. A step
whose **After** steps are done can start. **Touches** names what a step
edits: two open steps touching the same code are merged or ordered.

## Target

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

| ID | Invariant | Enforced by | Steps |
|----|-----------|-------------|-------|
| I1 | Every library change goes through `LibraryHandle::commit`; nothing edits the library in place. | Type: only a `Checked<'_>` from `preview` commits, and it borrows the `Writer`, so it cannot go stale; a read-only library has no `Writer`; `macros_mut` banned now, deleted at `page-macros` | `commit-ratchet`, `checked-commit`, the page steps |
| I2 | A save never holds less than was loaded unless an op deleted it; unreadable entries survive unchanged. | Test: load → save round-trip with broken entries | done |
| I3 | One load path, one commit door, one save-failure report. | Type: `Database` `pub(crate)`; `Library::load` the only constructor | done; `walk` (the report) |
| I4 | A macro runs only through one validating gate, from any origin. Sub-macro cycle and depth limits stay runtime checks (they depend on the lookup). | Type: `RunnableMacro(Arc<Macro>)` has a private field and is read-only; executor and `MacroLookup` use it | `runnable-macro` |
| I5 | Each run tunable has one definition and type. | Type: one `RunOptions` | `run-options` |
| I6 | No two names in one scope share a `NameKey`; every lookup uses it. | Type: private names; lookups take `&NameKey` | `name-key`, `unique-names`, `lookups-by-key` |
| I7 | Window membership has one answer on every OS. | Type: `WindowFocuser` only lists and activates | `window-binding` |
| I8 | Every template search runs the same code. | `cargo deny`: only vision depends on match | `vision-search` |
| I9 | No crate installs wiring into a global another crate reads. | Type: no `host::install`; test: no `static` `dyn` outside FFI slots | services steps, `egui-out-of-app` |
| I10 | Crate edges follow the layers; no crate imports another's platform modules. | `cargo deny` wrappers; capture's `linux` private | `crate-rules`, crate steps |
| I11 | Every persisted type has a typed wire format, schema check and round-trip test. | Type: `#[derive(Fields)]` gives the wire-check table | `derive-everywhere`, `program-entities` |
| I12 | Error causes are kept, never flattened to strings across crates. | Type: no `String` payload variants; the reviewed `Message` holds `&'static str` | `error-causes` |
| I13 | Every commit is built on Linux, Windows and Android before it merges. | CI on PRs into `main` | `verify-branch`, `windows-ci` |
| I14 | An op exists only for what its kind allows; every change is one undo step, a delete that removes files included (its files go to the trash). Placement under a parent stays a runtime check in `preview` (the tree is built at runtime). | Type: sealed capability traits from `entity_kind!` bound the `Op` constructors; private `History`, read only as `UndoState`. Test: inverse-op property test | `entity-kinds` → `history` |
| I15 | The UI is one walk over the root value: a node's type picks its view, its depth its panel, its path its identity; every interaction is an intent; each field kind has one widget; each command shows only where its node's type puts it. | Type: exhaustive kind matches (`deny(clippy::wildcard_enum_match_arm)` in the walk's match modules); search row, row menu and Update strip built only by the renderer; `sqyre-app` cannot name egui | `intents`, `walk`, the page steps |
| I16 | Every size, space, colour, stroke, radius and text style is a theme type only the theme constructs. | Type: private constructors in `sqyre-theme` | `theme` |
| I17 | Every error and warning is a `Problem` shown as an icon at its path and at every reference to it. | Type: `Problems` is the only report API | `walk` |
| I18 | Every surface is a `Surface` whose kind, derived from what opened it, decides opening, keys, closing and size. | Type: exhaustive matches over `SurfaceKind` (`deny(clippy::wildcard_enum_match_arm)` in `surface/`); raw windows only in `surface/` | `surfaces` |
| I19 | egui is a dependency only of `sqyre-ui` and `sqyre-overlay`. | `cargo deny` wrappers on the egui crates | `egui-out-of-app` |
| I20 | A field's `Default`, wire default and skip predicate are one value; every value round-trips, an emptied one included. | `wire_default!`; omitted-defaults and round-trip tests | done |
| I21 | Whether a field is used in its value's mode has one answer, `ignores`; an ignored field is unread, unchecked, hidden and kept. | Type: `ActionKind::ignores(FieldId)` over ids the derive emits, so a misspelled field does not compile; test: the walk shows a field exactly when it is not ignored | `fields-derive`, `derive-everywhere` (typed ids); `walk` (hiding) |
| I22 | A field holding one of a fixed list of words is an enum; an unknown word is a decode error; option lists come only from the enum. | Type: `string_enum!`; option lists only from `ALL` | done |
| I23 | Facts about an action type are read from its field table or one exhaustive match. | Type: `const fn` over `ActionType::fields()`; `deny(clippy::wildcard_enum_match_arm)` in `action/fields.rs` and `action/meta` | done; `crate-rules` (the lint) |

**Not covered:** algorithm internals of `sqyre-match` / `sqyre-vision`;
the overlay button hosts
([`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md)).
Deferred, each waiting on the owner:

- **Merge** on a rename onto a taken name (programs, items, macros): the
  entity taking over gains the belongings it lacks (per resolution bucket
  for points and search areas; overlay buttons per program for macros).
  Today a rename onto a taken name offers Overwrite or Clear. It would add
  a third resolution path to every kind.
- **Action icons:** whether the hand-painted icons in `icons/action.rs`
  (image-search lens, mouse drag, grid) become Phosphor glyphs, leaving
  the keycap and perhaps the mouse button custom-drawn.
- More list sort keys (created, modified, per-kind fields); created and
  modified would need timestamps stamped by `commit`.

## Steps

### Verify

#### `verify-branch`
**After** — · **Makes true** I13 (part) · **Fixes** S28 (CI never built
this branch)

`make fmt && make check && make test`, `make windows`, `make
android-check` (Android devcontainer). Each failure is fixed in its own
commit naming the commit that broke it.

**Enforced by** the three builds green on the tip. **Touches** whatever
fails.

#### `windows-ci`
**After** `verify-branch` · **Makes true** I13

Windows CI job (MinGW for `ring`) on PRs into `main`, and the live checks
owed by work already landed, by hand on X11, Wayland and Windows: native
input in place of rustautogui (Windows `SendInput`, X11 XTest); the marks
surface (search-area outline, point markers, click flash); Wayland client
state; overlay faces at 24-bit depth on X11 without a compositor.

**Enforced by** CI. **Touches** CI config, `Makefile`.

### Model

#### `fields-derive`
**After** `verify-branch` · **Makes true** I11 (part)

Crate `sqyre-fields-derive`: `#[derive(Fields)]` replaces `field_list!`,
`action_fields!` and the `f(...)` rows. Wire key from serde (the drift
test stays), default from `wire_default!`, kind from the field type's
`FieldType`, label from the name, help from the doc comment (required),
order from declaration, group from a flattened nested struct. Closed
attribute set: `kind`, `output`, `label`, `advanced`, `summary`, `skip`.
`#[derive(Fields)]` is for saved types only. View types with no wire
format (the root `Sqyre<'a>`, `Page<'a>`) use `#[derive(View)]`, whose only
attribute is `place`; each derive rejects the other's attributes.

- **Typed field ids:** the derive emits one `FieldId<T>` constant per field
  (`Wait::MESSAGE`); `ignores`, validate, the executor and the walk take
  `FieldId`, never a wire string.
- **Diagnostics:** a missing doc comment is a `compile_error!` at the
  field's span ("field `tolerance` needs a doc comment; it becomes the help
  text"); `FieldType` carries `#[diagnostic::on_unimplemented]` naming
  `FieldType` and `#[field(skip)]`; blanket impls (`Option<T>`, `Vec<T>`)
  carry `#[diagnostic::do_not_recommend]`.
- **Support paths:** generated code uses `#[doc(hidden)] pub mod __private`
  in domain; `crates/AGENTS.md` says only the derive uses it and
  diff-quality flags `__private` outside generated code.
- **Build cost:** `syn` with `default-features = false` (`derive`,
  `parsing`, `printing`, `proc-macro`; `full` only if needed); a clean
  build is measured before and after.

**Deletes** `ignores(&self, key: &str)`. **Enforced by** `trybuild` cases
with our messages (the derive's own messages only, for both derives). **Touches** new crate,
workspace `Cargo.toml`, domain `action/fields.rs`.

#### `fewer-action-types`
**After** `fields-derive` · **Fixes** S51 (a press written three times,
two state enums), S52 (Loop and While differ only in their stop test),
S54 (only Loop and Image Search require a name)

One action type per behaviour, one commit each with its maps and golden
fixtures; each merged type is written with `#[derive(Fields)]`:

- `Press { input: Key | Button, state }` for Click, Key and Navigate
  Select's select.
- `Scroll { direction }`.
- `Loop { name, count: Option<NonZeroU32>, condition, subactions }`
  absorbs While.
- `delay_class` from the value; `search_area` in `DetectionBranch`;
  `name` an optional field of each action.

Old wire forms load as broken entries.

**Deletes** the merged types and their field rows. **Enforced by** golden
fixtures; map tests. **Touches** domain `action/`, serialize, validate,
executor `actions/`, ui `tree/`, `docs/examples/`.

#### `field-newtypes`
**After** `fields-derive` · **Fixes** S49 (coordinate refs are reparsed
strings whose kind is an attribute)

`CoordRef<K>`, `Rgb` / `ColorSource`, each a `FieldType`.

**Deletes** the string fields and their reparsing. **Enforced by** type.
**Touches** domain, validate, executor.

#### `derive-everywhere`
**After** `fewer-action-types`, `field-newtypes`, `name-key` · **Makes
true** I11 (actions, settings)

Rows, nested structs and `ActionKind` derive `Fields`; golden YAML
re-blessed once.

**Deletes** `field_list!`, `action_fields!`, the `f(...)` rows. **Enforced
by** type; the wire-check table from the derive. **Touches** domain,
serialize, ui field specs.

### Names

#### `name-key`
**After** `verify-branch` · **Makes true** I6 (part) · **Fixes** S34
(names compared differently per kind)

`NameKey::of(&str)` (`caseless`, trimmed, no locale) is the only name
comparison. `EntityName<K>` and `VarName` hold their name privately and
give its key. `NameKey` implements only `Eq`, `Ord` and `Hash` (no
`From<&str>`, `PartialEq<str>` or `Deref<Target = str>`). Keys are built
once at load and commit and indexed, not per comparison on hot paths (run
lookups, the walk's name sort). `EntityName::new` cannot fail: a bad
name on load decodes verbatim and `validate_name` reports it.
`EntityName`'s `==` compares by key, so `a.name == b.name` cannot bypass
I6; round-trip tests compare YAML bytes, as the golden fixtures do.

**Deletes** ad hoc comparisons on the types it wraps. **Enforced by**
private names; table test (ASCII, `ß`/`ss`, composed `é`, Turkish `İ`,
whitespace); coverage floor on `NameKey`. **Touches** domain.

#### `unique-names`
**After** `name-key` · **Makes true** I6 (part)

Uniqueness by key in `commit` and at load: a taken key is refused naming
its holder; a duplicate on load is a broken entry.

**Deletes** exact-match uniqueness checks. **Enforced by** tests at commit
and load. **Touches** persist `library/`, validate.

#### `lookups-by-key`
**After** `unique-names` · **Makes true** I6 · **Fixes** S4 (names unique
exactly but looked up case-insensitively in places)

Every lookup takes `&NameKey`, one family per commit.

**Deletes** string lookups. **Enforced by** lookup signatures; `Foo` / `foo`
table test. **Touches** persist, executor, ui, app.

### Commits

#### `entity-kinds`
**After** `lookups-by-key`, `derive-everywhere` · **Makes true** I14
(part) · **Fixes** S30 (CRUD over a dozen surfaces with different rules)

Measure `commit` on a large library first. `entity_kind!`, capabilities
and `COMMANDS`; macro-scoped targets.

```rust
entity_kind!(Macro:         New, Duplicate, Rename, Delete);
entity_kind!(Action:        New, Duplicate, Delete, Move);
entity_kind!(Variable:      New, Rename, Delete);
entity_kind!(Program:       New, Duplicate, Rename, Delete(files));
entity_kind!(Item:          New, Duplicate, Rename, Delete(files));
entity_kind!(Variant:       New, Duplicate, Rename, Delete(files));
entity_kind!(Point:         New, Duplicate, Rename, Delete);
entity_kind!(SearchArea:    New, Duplicate, Rename, Delete(files));
entity_kind!(Mask:          New, Duplicate, Rename, Delete(files));
entity_kind!(Atlas:         New, Duplicate, Rename, Delete);
entity_kind!(OverlayButton: New, Delete);   // its name is its macro's
```

Every saved kind is `Entity` (updatable). An action's `name` is a field:
changing it is an `Update`, so `Action` has no `Rename`. Per-value refusals
stay runtime checks in `preview`: General (and its hub) cannot be renamed or
deleted; Original, General and the hub variants cannot be renamed.

**Deletes** per-kind capability checks. **Enforced by** type. **Touches**
persist `library/`, domain.

#### `commit-ratchet`
**After** `verify-branch` · **Makes true** I1 (part: no new bypass)

`clippy.toml` `disallowed-methods` bans `LibraryHandle::macros_mut` and
`macros_mut_and_catalog`; today's call sites carry
`#[expect(clippy::disallowed_methods, reason = "until page-macros")]`.
A named, temporary exception the owner approved (2026-12-11); the page
step that removes each call site removes its `expect`, and `page-macros`
deletes the methods and the ban.

**Enforced by** clippy. **Touches** `clippy.toml`, app call sites.

#### `typed-ops`
**After** `entity-kinds` · **Makes true** I14 (part)

`Op` (`#[must_use]`) has private fields and a constructor only for what a
kind allows; action and variable ops; `MacroMeta`. `entity_kind!` stays a
table that emits marker types and sealed impls; the constructors are
written by hand. Each capability trait is sealed and says why it fails:

```rust
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be renamed",
    note = "capabilities are declared in `entity_kind!` (persist/library/kinds.rs)")]
pub trait Renamable: sealed::Sealed + Kind {}

impl Op {
    pub fn rename<K: Renamable>(t: Target<K>, to: Name<K>) -> Op;
    pub fn delete<K: Deletable>(t: Target<K>) -> Op;
    pub fn update<E: Entity>(d: Draft<E>) -> Op;   // sealed, one per kind
    pub fn move_action(t: Target<Action>, parent: ActionId, index: usize) -> Op;
}
```

**Deletes** `EntityOp`'s public variants. **Enforced by** type; one
`compile_fail,E0277` doctest per missing capability and one for
`Op::update` on a non-entity (error codes always pinned). **Touches**
persist `library/`, app callers of `commit`.

#### `checked-commit`
**After** `typed-ops` · **Makes true** I1, I14 (part)

`Writer::preview(ops) -> Result<Checked<'_>, CommitError>`; `Checked<'w>`
(`#[must_use]`) borrows the `Writer` mutably, shows its `PreviewReport`,
and `Checked::commit(self, LiveHolders) -> ChangeReport` consumes it, so
a second preview while one is held is E0499 and a stale `Checked` cannot
commit. A preview shown across frames (a delete confirm) keeps its ops and
previews again on Confirm; drafts stay the cross-frame value. `ChangeReport`
is `#[must_use = "save settings when live_changed is true"]`. `commit`
records inverse ops. Placement under a parent stays a runtime check in
`preview`. A delete
moves its files to `trash/` (the inverse brings them back), pruned at
startup after `TRASH_KEEP_DAYS` (30).

**Deletes** `commit(&[EntityOp], …)`. **Enforced by** type; a
`compile_fail,E0499` doctest for a held preview; inverse-op property test; coverage floor on `LibraryHandle`. **Touches** persist
`library/handle.rs`, `library/mod.rs`, app callers.

#### `history`
**After** `checked-commit` · **Makes true** I14 · **Fixes** S2 (undo
restores a macro's name in place, outside `commit`)

Private `History`: undo and redo commit inverse ops; reload, import and
move clear it; outside persist it is only `UndoState`. `undo`, `redo`,
`undo_state` on `Writer`.

**Deletes** — (`TreeHistory` goes with `page-macros`, its last user).
**Enforced by** type; coverage floor on the history. **Touches** persist
`library/`.

#### `commands`
**After** `history`, `intents` · **Fixes** S30, S33 (each Data Editor tab
writes its own form lifecycle)

`Command` (`New`, `Duplicate`, `Rename`, `Delete`, `Move`, `Save`,
`Revert`, `Undo`, `Redo`) dispatched from `Intent::Run`. Forms edit a
`Draft<T>`; Save is one `Update` commit; a draft whose target changed is
rebased or shown stale.

**Enforced by** enablement table test. **Touches** persist, app dispatcher.

### Program entities

#### `program-fixtures`
**After** `verify-branch`

Golden `db.yaml` fixtures for every entity kind, byte-stable, blessed from
today's code (some exist in `sqyre-persist/tests/fixtures/db/`).

**Enforced by** golden tests. **Touches** persist `tests/`.

#### `program-entities`
**After** `program-fixtures`, `derive-everywhere`, `bridges`,
`capture-desktop`, `theme` · **Makes true** I11 · **Fixes** S16 (program
entities hand-parsed with no schema check), S47 (about 40 `.max(1)`
calls), S48 (atlas `disabled` ⊆ `members`; three resolution maps)

One commit per kind (program, item, point, search area, mask, atlas): a
serde domain type with the derive and `wire_check`, its walk in
`parse.rs` and its merge in `encode.rs` deleted. `MonitorSlot`,
`GridSize` (`NonZeroU32`), one atlas member list with `enabled`,
coordinates as `Resolution → { scale, points, search_areas }`.
`ProgramCatalog` keeps only indexing and files.

**Deletes** `programs/parse.rs`, `encode.rs`'s merge, the `.max(1)` calls.
**Enforced by** type; golden fixtures stay byte-stable. **Touches** domain,
persist `programs/`, ui `data_editor/`.

#### `program-import-check`
**After** `program-entities` · **Fixes** S16

The YAML Builder and import check programs like macros.

**Enforced by** tests on a broken program in import and the builder.
**Touches** persist `macro_yaml_draft.rs`, import.

### Run

#### `running-mark`
**After** `verify-branch` · **Fixes** S8 (the overlay's running mark
follows the list selection)

The overlay reads the run session's `running_macro`.

**Deletes** `RunKit.running_macro`, the overlay's running slot. **Enforced
by** test: selecting another macro mid-run keeps the mark. **Touches**
overlay, app `run/mod.rs`.

#### `run-options`
**After** `verify-branch` · **Makes true** I5 · **Fixes** S17 (run limits
defined twice)

`RunOptions` (domain, `Bounded`), stored in settings, replaces the run
scalars in settings, `RunKit` and `ExecDeps`. No sentinels: "use the
default" is `None` of an `Option<NonZeroU32>` (`while_max_iterations`,
`close_matches_distance`, `Bounded::MAX_ITERATIONS`), never 0 or ≤0.
`Bounded::new` asserts `min <= max` and a `const` forces every range to
evaluate; `BoundedNum::from_f64` documents that it saturates.

**Deletes** the eight scalar fields on `RunKit` and `ExecDeps`. **Enforced
by** type. **Touches** domain, settings, executor `ctx.rs`, app
`run/mod.rs`.

#### `run-kit`
**After** `run-options`, `services` · **Fixes** S6 (`RunKit` built twice),
S17 (`ExecDeps` mixes tunables and services)

`RunServices` from `Services` replaces `ExecDeps`; `RunKit::new` takes
values (`RunOptions`, `RunServices`, the library), not `&SqyreApp`; both
launch sites call it.

**Deletes** `ExecDeps`, both `RunKit` literals. **Enforced by** type.
**Touches** executor `ctx.rs`, app `run/mod.rs`.

#### `android-kit-refresh`
**After** `shell-events` · **Fixes** S6 (the Android kit clones the
library every frame)

The Android kit is refreshed through `ShellEvents` on change reports and
settings changes, never per frame.

**Deletes** the per-frame refresh. **Enforced by** test: no rebuild on a
frame without a change. **Touches** app `run/mod.rs`, android.

#### `runnable-macro`
**After** `run-kit`, `lookups-by-key` · **Makes true** I4 · **Fixes** S3 (sub-macros never
validated), S18 (`validate_macro` called from six places)

`RunnableMacro(Arc<Macro>)` (validate; private field; read-only `Deref`,
cheap `Clone`; only `RunnableMacro::check(&Macro)` builds it) is the only
thing the executor runs; `MacroLookup::get(&NameKey) -> Option<RunnableMacro>`
returns it (edge `ports → validate`). Run state leaves `Macro`: runtime
variables and monitor-scaled coordinates live in the executor, so
`execute_macro_with(&mut Macro, …)` becomes `run(&RunnableMacro, …)`.
Cycle and depth limits stay runtime checks. Run Macro errors: `NoRoot`,
`Cycle { stack }`, `DepthExceeded { max }`, `InvalidMacro { name, source }`.

**Deletes** the other `validate_macro` call sites, `Macro::init_runtime_variables`
and `apply_monitor_sizes` on `Macro`. **Enforced by** type; a
`compile_fail,E0308` doctest (a plain `&Macro` does not run);
table test (hotkey, toolbar, launch and Run Macro agree; the error names the
invalid sub-macro); coverage floor. **Touches** validate, ports, executor,
app, hotkeys.

#### `vision-search`
**After** `runnable-macro` · **Makes true** I8 · **Fixes** S5 (three
image-search orchestrations)

Three commits: `sqyre_vision::search(SearchInput) -> SearchOutput` and the
executor calls it; Match Check and the overlay gate call it; `ImageBuf` to
ports and vision's primitives `pub(crate)`. `make bench` before the first
and after the last.

**Deletes** the executor's, Match Check's and the gate's orchestration.
**Enforced by** parity test on a fixture; `cargo deny` row "only vision
depends on match"; coverage floor on `search`; the gate's tick cost does not
grow. **Touches** vision, match, executor `search/`, ui Match Check, overlay
gate, ports.

### Services

#### `capture-session`
**After** `verify-branch` · **Fixes** S12 (services reach the UI and
executor through six global registries)

`CaptureSession` port replaces the 19 `CaptureStatusHooks` closures;
callers move by group, one commit each.

**Deletes** the hook globals and any test lock that serialized them.
**Enforced by** type. **Touches** ports, capture, ui, app.

#### `overlay-detection`
**After** `capture-session` · **Fixes** S12

`OverlayDetection` replaces the detection-span and omit hooks; the overlay
takes it and `CaptureSession` by constructor and never names a `sqyre-ui`
type.

**Deletes** `set_overlay_omit_hook` and the omit test lock
(`overlay_omit.rs`). **Enforced by** type. **Touches** ports, capture
`overlay_omit.rs`, overlay.

#### `services`
**After** `overlay-detection` · **Makes true** I9 (part) · **Fixes** S12

`Services` (in `sqyre-ui`): ports traits built once by the app and handed
to the overlay (the executor's half is `run-kit`, the UI's `intents`).
`Option` only for a capability the platform may lack (capturer, OCR,
window focuser); sinks (logger, highlighter, click effects, runtime-var
sink, stop flag) are plain values with no-op implementations.
`Services::unavailable()` exists only under
`cfg(any(test, feature = "test-support"))`. Hand-drawn panels keep `host::get`
until their page moves.

**Deletes** the overlay's registry reads. **Enforced by** type. **Touches**
ui, app, overlay.

#### `shell-events`
**After** `services` · **Fixes** S12

Android's `ShellEvents`, one slot per FFI boundary, replaces the shell
handlers and `OVERLAY_KIT`.

**Deletes** the shell handler globals, `OVERLAY_KIT`. **Enforced by** type.
**Touches** android, app `run/mod.rs`.

#### `held-inputs`
**After** `services` · **Fixes** S12

`HeldInputs` replaces `PROCESS_INPUT`.

**Deletes** `PROCESS_INPUT`. **Enforced by** type. **Touches** input,
executor.

#### `jobs`
**After** `services` · **Fixes** S20 (nine bare `thread::spawn` sites)

`Jobs` (`spawn`, `drain`, wakes the UI) is the only way the UI starts
background work; non-panel spawn sites move. Panel sites and
`BackgroundTasks` move with their page.

**Deletes** the non-panel `thread::spawn` sites. **Enforced by** clippy ban
in `egui-out-of-app`, once the last site moves. **Touches** ui, app.

### Crates

#### `crate-rules`
**After** `verify-branch` · **Makes true** I10 (part)

`cargo deny` rules for every crate whose edges already match the target;
each crate step below adds its crate's rule. `crates/AGENTS.md` and the
`crate-boundaries` skill describe the target. `#![forbid(unsafe_code)]` in
`lib.rs` of every crate with no FFI (domain, validate, serialize, persist,
ports, executor; bridges, theme and fields-derive when their steps create
them). `#![deny(clippy::wildcard_enum_match_arm)]` in the modules that hold
type facts (`action/fields.rs`, `action/meta`); `surfaces` and `walk` add it
to theirs.

**Enforced by** `cargo deny`; the lint attributes. **Touches** `deny.toml`, `crates/AGENTS.md`,
`.agents/skills/`.

#### `leftovers`
**After** `verify-branch` · **Fixes** S24 (`demo_data` public), S25
(alias wrappers and re-exports), S26 (WASM leftovers)

One commit per crate: WASM cfgs, alias wrappers and cross-crate re-exports
go; demo data behind `test-support`.

**Deletes** the above. **Enforced by** diff-quality flags new `wasm32` cfgs.
**Touches** every crate, `scripts/` diff-quality.

#### `ports-linux`
**After** `verify-branch` · **Fixes** S23 (Linux-only types at the top of
ports)

Ports' Linux types under `sqyre_ports::linux` (move-only).

**Enforced by** module path. **Touches** ports and its users.

#### `bridges`
**After** `leftovers` · **Makes true** I10 (part) · **Fixes** S13
(hotkeys mixes OS hooks with pure bridges)

`sqyre-bridges` (move-only): pure hook↔UI bridges, `StopFlag`, chords
(`format_hotkey`), latches. `sqyre-hotkeys` keeps OS hooks.

**Deletes** the executor's dependency on `sqyre-hotkeys`. **Enforced by**
`cargo deny` rows for bridges and executor. **Touches** hotkeys, executor
`actions/flow.rs`, app.

#### `capture-desktop`
**After** `ports-linux` · **Makes true** I10 (part) · **Fixes** S14
(capture exposes `pub mod linux`)

Capture's `pub mod desktop` façade; `linux` private.

**Deletes** outside uses of `sqyre_capture::linux`. **Enforced by** privacy;
`cargo deny` row for capture. **Touches** capture and its users.

#### `theme`
**After** `verify-branch` · **Makes true** I16 · **Fixes** S15 (overlay
depends on all of `sqyre-ui`), S35 (spacing literals), S38 (styling per
call site)

Two commits. First (move-only): `sqyre-theme`, the overlay off
`sqyre-ui` (`make overlay-sandbox`). Then the types: `Space`, `Size`,
`Line`, `Radius`, `Color`, `TextRole`, `Tint` built only there, in
ordered scales from an inventory of today's values; unit types for
tuning; `sqyre-ui` installs spacing, visuals and fonts from the theme;
screenshots of every audit scene.

**Deletes** the overlay's `sqyre-ui` dependency; the moved literals.
**Enforced by** private constructors; contrast test; `cargo deny` row for
overlay. **Touches** ui, overlay, new crate.

### Platform

#### `window-binding`
**After** `verify-branch` · **Makes true** I7 · **Fixes** S7 (Windows
Focus Window matches differently)

`WindowBinding::matches` in ports; `WindowFocuser` only lists and
activates; `focus(&WindowBinding)` over it; Windows focus goes through it
(`make windows`).

**Deletes** the per-OS matching. **Enforced by** type; coverage floor on
`WindowBinding`. **Touches** ports, capture, executor.

#### `session-kind`
**After** `verify-branch` · **Fixes** S22 (hotkeys reads the session
environment)

Hotkeys takes the session kind from its caller; `LinuxSessionInfo::detect`
is the only session-env reader.

**Deletes** hotkeys' env reads. **Enforced by** `env-accessors`' ban.
**Touches** hotkeys, app.

### Checks

#### `features`
**After** `verify-branch` · **Fixes** S28 (dead feature sets)

`overlay-buttons`, `native-runtime` and the overlay's `runtime` go;
`hooks` becomes `cfg(not(target_os = "android"))`. Left:
`portal-capture`, `dhat-heap`, `test-support`, `sandbox`. `portal-capture`
off Linux is a `compile_error!` in `sqyre-capture/src/lib.rs`; a `make check`
script fails when a normal (non-dev) dependency turns on `test-support`
(`cargo tree -e features --edges normal`).

**Deletes** the features and their cfgs. **Enforced by** `Cargo.toml`;
the `compile_error!`; the `test-support` script.
**Touches** overlay, hotkeys, app, `Makefile`.

#### `jni-contract`
**After** `verify-branch` · **Fixes** S27 (JNI contract is unchecked
strings)

One table in `sqyre-android`; `build.rs` writes the Kotlin `external
fun`s (or a test compares them). Codes that cross into Kotlin are
`#[repr(i32)]` with `const _: () = assert!(Kind::X as i32 == 3)` per value.

**Deletes** the hand-written declarations. **Enforced by** build or test.
**Touches** android, `android/`.

#### `env-accessors`
**After** `session-kind`

Env reads through one accessor module per crate.

**Deletes** other `std::env::var*` calls. **Enforced by** clippy ban on
`std::env::var*` elsewhere. **Touches** every crate reading env.

#### `error-causes`
**After** per crate, below · **Makes true** I12 · **Fixes** S19 (~130
`map_err(… to_string())`)

No `String` payload variants; the documented `Message` holds
`&'static str`, so dynamic text becomes a typed variant (validate's
`Message(format!(…))` sites become `InvalidName { name, source }` and the
like); causes are `#[from]` / `#[source]`. One commit per crate, each after the step that
churns it most: capture after `capture-desktop`, persist after
`program-entities`, executor and vision after `vision-search`, hotkeys
after `bridges`, app and ui after the page steps, the rest any time.

**Deletes** the string-flattening sites and, with the last crate, the
diff-quality `map_err(… to_string())` flag. **Enforced by** type; one test
per crate walks `source()`.
**Touches** each crate's error types.

### UI

#### `intents`
**After** `derive-everywhere`, `services` · **Makes true** I15 (part)

`Path`, `Intent`, dispatcher, view state, presentations, `ViewCx` from
`Services`.

```rust
#[derive(View)]
struct Sqyre<'a> {
    #[field(place = Toolbar)] run: &'a RunState,
    #[field(place = Toolbar)] undo: UndoState,
    #[field(place = Status)]  problems: &'a Problems,
    #[field(place = Pages)]   page: Page<'a>,
}
#[derive(View)]
enum Page<'a> { Macros(MacroPage<'a>), Data(DataPage<'a>), Settings(&'a mut Settings) }

pub fn run(options: ShellOptions, app: impl App) -> Result<(), RunError>;
pub trait App {
    fn root(&mut self) -> Root<'_>;
    fn apply(&mut self, intents: Vec<Intent>);
    fn cx(&self) -> &dyn ViewCx;   // names of a kind, images, capture, Jobs
}
pub enum Intent { Select(Path), Open(Path), Close(Path), Run(Path, Command), Confirm(Path) }
```

- **Path → identity:** widget ids, renderer state, selection, drafts,
  surfaces and problem scopes are keyed by path; a rename moves state.
- **Intents** are applied after the frame; drafts edit in place; only the
  visible tree renders.

**Enforced by** dispatcher table test. **Touches** ui, app.

#### `drawing`
**After** `theme` · **Fixes** S39 (repaint and widget state per call
site), S38

`widgets::drawn` with a `Pen`; `Measured` and sealed `Points` for sizes;
units; `Repaint::{Tick, At}` and `Waker`; typed state by path; one
texture store.

**Enforced by** type. **Touches** ui.

#### `surfaces`
**After** `drawing` · **Makes true** I18 · **Fixes** S36 (each surface
implements dismissal, keys and sizing)

One `Surface`; its kind, from what opened it, decides keys, closing and
size in exhaustive matches:

| Opened by | Kind | Keys | Closes on | Sizes to |
|-----------|------|------|-----------|----------|
| Help or elided text | Hover tip | no | pointer leaves | content, held |
| A summary on hover (click pins) | Tip | when pinned | leave; pinned: outside press, Esc | content, held |
| An enum, suggestion or button popup | Popup | while open | outside the family, Esc, a pick | content, capped |
| A row menu | Menu | while open | outside press, Esc, a pick | content |
| A reference field | Picker | while on top | Esc, ✕, parent closing, page change | the right panel |
| A command that needs a confirm | Prompt | always | its buttons; Esc is Cancel | content, capped |
| A record button | Recorder | every key | its own Save / Cancel | content |
| A node deeper than the right panel | Floater | while on top | Esc, ✕ | content, capped |

Children keep their parent open and close with it; only the top surface
gets keys; Esc steps back once; a page change closes surfaces first.

**Deletes** nothing (each page deletes its own surfaces). **Enforced by**
exhaustive matches under `deny(clippy::wildcard_enum_match_arm)` in
`surface/`; one fixture per kind. **Touches** ui `surface/`.

#### `walk`
**After** `surfaces`, `intents` · **Makes true** I15 (part), I17, I21
(hiding) · **Fixes** S21 (three status surfaces), S31 (the call site
picks the widget)

- **Shape → view:** struct a block, enum a choice, `Vec` a list,
  `ActionTree` a tree, `Option` a toggle, reference a picker, primitive
  its widget; each type has a row, summary and form presentation.
- **Depth → place:** a page's first level is the left panel, the selected
  node the middle, its child the right, deeper nodes surfaces.
- **One widget per kind:** `edit(spec, FieldMut)` is one exhaustive match
  over `FieldKind` (`deny(clippy::wildcard_enum_match_arm)` in its module); leaf controls private to `widgets/`. The walk hides
  ignored fields, puts each group in a card and advanced groups in one
  Advanced block, and shows a field read-only with a reason when `ViewCx`
  lacks its service. One `List` for every growable list. The AI and YAML
  builders share `ui::suggest`, the specs and the Update strip.
- **Name sort** ([`lists.md`](../docs/examples/ui/lists.md)): every named
  `List` sorts by name, A–Z (default) or Z–A by `NameKey`, ties by key,
  chosen in its search row and saved per list in settings (a missing entry
  is A–Z). No caller sorts names itself. Groups reverse with the list;
  pinned rows (the macro list's trailing Untagged) stay at their end; the
  selected row stays selected and in view. The Data Editor's item sort
  adds its footprint and tag choices to these. Lists with their own order
  keep it and show no sort: the command palette, action logs, Add Action,
  Image Search targets, runtime variables, the window picker and the
  hotkey chooser.
- **Placement** ([`commands.md`](../docs/examples/ui/commands.md)): a
  collection's `New` in its list's search row; a row's commands in its
  row menu; a draft's Save / Revert in the Update strip of what shows it;
  Undo / Redo left of the right panel toggle; shortcuts and palette emit
  the same `Run`. Search row, row menu and Update strip are renderer
  types the app cannot name.
- **Problems.** One session-only `Problems` store of `Problem { severity,
  scope: Path, message, since }` is the only report API (save failures
  from `LibraryHandle`, run outcomes from the run). An icon at the path
  and at every reference to it; app-wide problems on one status icon;
  warnings dismiss, errors stay while their cause holds; a new problem
  pops its tooltip once.
- **Citations:** table-test rows are named, and an Example Map rule may
  cite a row as well as a test function.

**Deletes** nothing (the pages delete what it replaces). **Enforced by** table
tests (every blank action type, settings group and entity kind renders each
editable label once; a field shows exactly when it is not ignored;
reversing a list keeps groups, pinned rows and the selection; the choice
survives a restart); coverage floor on placement; the citation check
resolves row names. **Touches** ui, app `tests/map_citations.rs`.

#### Pages: `page-root`, `page-settings`, `page-macros`, `page-data`, `page-shell`
**After** `walk`, `commands` (`page-root` first; `page-settings` also
`run-options`; `page-data` also `program-entities`) · **Makes true** I1,
I15 · **Fixes** S2, S21, S30, S33

One page per commit with its commands; each deletes the hand-drawn code
it replaces and runs the layout audit with screenshots.

- `page-root`: `Sqyre`, `Page`, placement.
- `page-settings`: Settings.
- `page-macros`: list, meta, tree and action edit tip (one action family
  per commit), variables, builders, recorder. Tree edits, variables,
  macro meta, YAML Apply and recorder inserts commit.
- `page-data`: Data Editor.
- `page-shell`: toolbars, status, palette, logs, run prompt, permissions,
  startup.

**Deletes** whichever page removes an item's last use deletes it:
`TreeHistory`, `macros_mut`, `macros_mut_and_catalog` with their
`commit-ratchet` ban and `expect`s (and
`crates/AGENTS.md` says entities change only through `commit`), the leaf
type, `host`, `BackgroundTasks`, `StatusLine`, `StatusBanner`, `save_error`;
and each screen test that a row of the walk's table tests now covers.
**Enforced by** the layout audit; the deleted types. **Touches** ui, app
`shell/`, `edit/`.

#### `egui-out-of-app`
**After** the page steps · **Makes true** I9, I19 · **Fixes** S32 (layout
rules are conventions; 128 accepted audit findings), S40 (egui in every
UI crate)

`sqyre-app` tests through `sqyre_ui::test::Harness` and names no egui
type.

**Deletes** egui from `sqyre-app`'s dependencies. **Enforced by** `cargo
deny` wrappers on the egui crates; `trybuild`; `architecture.rs` (no
`static` `dyn` outside named FFI slots, no egui type in `sqyre-ui`'s public
items, every widget id a path); clippy bans raw egui outside `widgets/`,
`layout/`, `surface/` and `thread::spawn` outside `Jobs`; diff-quality flags
per-crate `clippy.toml` files missing a root ban; audit baseline empty;
accessible-name walk. **Touches** app, ui, `deny.toml`, `scripts/`.

#### `maps`
**After** `egui-out-of-app` · **Fixes** S37 (maps organized by history)

Maps in two tiers: general maps per building block (surfaces and problems
from the tables above among them), screen maps for the rest;
`map_citations.rs`. `crates/AGENTS.md`, `docs/DEVELOPING.md` and the UI
skills describe the tree.

**Deletes** the superseded maps. **Enforced by** `map_citations.rs`.
**Touches** `docs/examples/`, `crates/AGENTS.md`, `docs/DEVELOPING.md`,
`.agents/skills/`.
