# Structure: the sideloaded rewrite

Scope: the core and the UI are rebuilt as new crates under `crates/next/`,
beside today's, on `refactor/sqyre-ui` until the owner merges it into
`main`. The old crates are frozen. When the new app passes the parity
gate, one switch-over deletes the old crates and gives the new ones their
final names. This file is the target, its invariants and the milestones
that reach it; history lives in git.

**Carried into the new tree** (done in today's code; the new crates start
from copies): the Android `RunKit` fix (`86c4f88f`); the library door —
`BrokenEntry` for programs, `Library::load` / `save` with `Database`
`pub(crate)`, `LibraryHandle` with `LiveHolders`, `RuntimeCatalog<'_>`,
the process icon as `SetImage`, `save_screen_cap`, no file writers in
`sqyre-ui`; rules on types — `wire_default!`, `ignores`, closed sets as
enums, type facts and placement from the field tables, `EntryCheck`,
bounded macro delays; the loop shell; clippy bans on raw `DragValue` and
`ComboBox` (`841af1e2`).

## The rewrite

### Trees

| Tree | Crates | What may change |
|------|--------|-----------------|
| Old | `sqyre-domain`, `-serialize`, `-validate`, `-persist`, `-ports`, `-executor`, `-ui`, `-app`, `-overlay` | Frozen: real bug fixes only, each adding an Example Map example the new tree must pass too; an old test that checks a map the new tree has changed is deleted (owner, 2026-12-12) |
| New | `crates/next/`: `sqyre-next-domain`, `-fields-derive`, `-serialize`, `-validate`, `-persist`, `-ports`, `-bridges`, `-executor`, `-adapters`, `-theme`, `-ui`, `-app`, `-overlay`; binary `sqyre-next` | Everything, in final form |
| Kept | `sqyre-capture`, `-input`, `-hotkeys`, `-android` (JNI), `-match`, `-vision`, `-update`, `-probe` | Additive API the adapters need; nothing the old tree uses changes. Moved onto the new crates at the switch-over, reshaped after it |

The kept crates depend on the old `sqyre-domain` and `sqyre-ports`, so the
new tree reaches them only through `sqyre-next-adapters`, which maps their
types to the new ports. The Example Maps are the one behaviour spec for
both trees.

### Rules

For work in the new tree:

1. **Final form only.** No interim code. A crate that starts from old code
   copies it verbatim in one commit (naming the source commit), then
   reshapes it within its milestone. A crate whose copy would not build
   against the new crates it sits on is written fresh instead, the old
   code only a reference (`sqyre-next-persist`).
2. **Locks arrive with the code.** A ban, `cargo deny` row or lint is on
   from the first commit of the code it guards: no ratchets, no migration
   `#[expect]`s.
3. **One owner.** Every crate, file, check and type is written by one
   milestone.
4. **A reason.** A milestone names the invariants it makes true or the
   findings it fixes.

For every commit:

- One concern; `make fmt && make check && make test` pass on both trees;
  moves and copies never share a commit with behaviour changes.
- A behaviour change cites its Example Map rule and adds a headless test.
- No backwards compatibility inside the new tree. The old and new trees
  are the one named dual code path, owner-approved (2026-12-11), until the
  switch-over removes it.
- Windows code is checked by `make windows`, Android by
  `make android-check`.

**Order.** **After** gives the order between milestones; inside one, the
listed order. A milestone whose **After** milestones are done can start.

### Data

Until the switch-over, `sqyre-next` keeps its data in `~/.sqyre-next`, with
its pointer file under `~/.config/sqyre-next/`, so the two apps never share
a file. A copy of an old data dir loads with its old forms as broken
entries; once `sqyre-next` is complete the owner fixes them by hand in the
YAML Builder. A converter is deferred.

### Parity gate

The switch-over starts when all of these hold:

1. Every Example Map rule is cited by a passing test in the new tree
   (`map_citations.rs` over `crates/next/`), the frozen tree's fixes
   included.
2. The live checks pass, by hand on X11, Wayland, Windows and Android:
   native input (Windows `SendInput`, X11 XTest); the marks surface
   (search-area outline, point markers, click flash); Wayland client
   state; overlay faces at 24-bit depth on X11 without a compositor; the
   Android `next` flavor end to end.
3. The owner's data, copied into `~/.sqyre-next`, has no broken entries
   left (fixed by hand in the YAML Builder).
4. `make appimage` / `flatpak` / `windows` / `android` build `sqyre-next`.
   Gate 4 is additive (`SQYRE_PACKAGE`, default `sqyre-app`; Makefile
   targets unchanged): `SQYRE_PACKAGE=sqyre-next-app make windows` builds
   `bin/sqyre-next.exe` beside the default `bin/sqyre.exe`. The AppImage
   leg follows the same variable: `bundle-release.sh` and the AppImage
   recipe build `sqyre-next` with portal capture enabled on the kept
   crates selected alongside it (the new crates carry no features but
   `test-support`/`sandbox`). The Flatpak leg follows the same variable:
   the manifest's command, packages, binary and the desktop/metainfo
   Exec/binary are substituted at build time (app-id stays
   `com.sqyre.app` until the switch-over). Android already builds
   `sqyre-next` via `ANDROID_FLAVOR=next`.

**Gate 1 audit (2026-12-15).** Every map rule was read against its
examples. Rules whose tests existed uncited gained examples;
implemented-but-untested clauses gained headless tests; two rules
were amended where the map mis-stated shipped behavior
(`fields.md` empty-needed labels, `waiting-actions.md` citing the OCR
test for an Image Search example). The audit also found and fixed a
live parity bug (one Scroll action scrolled three times through the
port) and implemented `lists.md`'s filter-opens-groups clause.
`map_citations.rs` now also fails a map with no cited examples. What
still blocks gate 1, by kind:

- **Deferred features (owner):** adding a variant by picking an
  image, the hub's Screen Cap / Show-Hide satellites, the search
  row's refresh action and the move-data-folder entry point
  (owner, 2026-12-15: both wait on the file-picker service and
  window-list design in the new ports; a typed-path entry was
  considered and not taken). The ports have since landed: blocking
  `FilePicker` and `PathRevealer` in `sqyre-next-ports` (run on a
  Job; `rfd` on the desktop, the shell's document picks on Android,
  App info for a package), and the window list needed no new port —
  `WindowFocuser::list` is the one list. The Running program rules
  (window picker, folder reveal, Android app-info) have since been
  wired in `next-app`/`next-ui` over those services and leave this
  list; image picking (a new variant's image, a mask's image, over
  `FilePicker` on Jobs) has since been wired the same way and
  leaves it too; refresh, move-data-folder and the hub satellites
  remain deferred (see Deferred).
- **Live-only clauses (gate 2's hand checks, not gate 1 tests):**
  native-code dispatch and typing routing in `playback-input.md`;
  the marks surfaces' platform windows, click-through and backend
  choice in `desktop-marks.md`; the Android continue path's
  platform selection; leaving relocate mode cancelling a drag in
  the overlay hosts.

### Switch-over

One PR. Each commit passes `make fmt && make check && make test`,
`make windows` and `make android-check`:

1. Delete the old `-app`, `-ui`, `-overlay`, `-executor`, `-persist`,
   `-serialize` and `-validate`; `make` and the release targets build
   `sqyre-next`.
2. Each kept crate onto the new domain and ports, one commit per crate in
   dependency order (`match`, `android`, `vision`, `input`, `capture`,
   `update`, `hotkeys`, `probe`): it implements the new ports directly and
   takes over its adapter code. Then delete `sqyre-next-adapters`.
3. Delete the old `sqyre-domain` and `sqyre-ports`.
4. Move-only: `crates/next/sqyre-next-*` → `crates/sqyre-*`, `sqyre-next`
   → `sqyre`.
5. The default data dir and pointer go back to `~/.sqyre` and
   `~/.config/sqyre/`; the owner's `~/.sqyre-next` moves into place, and
   the old one stays as `~/.sqyre.pre-rewrite`.
6. One tree in `Makefile`, CI, packaging and the Kotlin shell (the `next`
   flavor goes); `AGENTS.md` drops the old/new exception; the docs and
   skills describe one tree.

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

Final names. Until the switch-over each new crate is `sqyre-next-*`, and
the kept crates are reached through `sqyre-next-adapters`.

| ID | Invariant | Enforced by | Where |
|----|-----------|-------------|-------|
| I1 | Every library change goes through `LibraryHandle::commit`; nothing edits the library in place. | Type: only a `Checked<'_>` from `preview` commits, and it borrows the `Writer`, so it cannot go stale; a read-only library has no `Writer`; no `macros_mut` exists | `next-library`, `next-app` |
| I2 | A save never holds less than was loaded unless an op deleted it; unreadable entries survive unchanged. | Test: load → save round-trip with broken entries | `next-library` (carried) |
| I3 | One load path, one commit door, one save-failure report. | Type: `Database` `pub(crate)`; `Library::load` the only constructor | `next-library` (carried); `next-ui` (the report) |
| I4 | A macro runs only through one validating gate, from any origin. Sub-macro cycle and depth limits stay runtime checks (they depend on the lookup). | Type: `RunnableMacro(Arc<Macro>)` has a private field and is read-only; built once at load and at each commit that changes the macro, never on lookup; executor and `MacroLookup` use it | `next-model` (the type), `next-library` (kept per macro), `next-run` (the gate) |
| I5 | Each run tunable has one definition and type. | Type: one `RunOptions` | `next-model`, `next-run` |
| I6 | No two names in one scope share a `NameKey`; every lookup and comparison uses it. Names are entity names, variable names and tags. | Type: private names (`EntityName<K>`, a variable's `EntityName<kind::Variable>`, `TagName`); lookups take `&NameKey` | `next-model`, `next-library` |
| I7 | Window membership has one answer on every OS. | Type: `WindowFocuser` only lists and activates | `next-run`; after the switch-over (capture) |
| I8 | Every template search runs the same code. | `cargo deny`: only vision depends on match | `next-run`; the row after the switch-over |
| I9 | No crate installs wiring into a global another crate reads. | Type: no `host::install`; test: no `static` `dyn` outside FFI slots | `next-skeleton` (test), `next-run`, `next-ui`, `next-app` |
| I10 | Crate edges follow the layers; no crate imports another's platform modules. | `cargo deny` wrappers; capture's `linux` private | `next-skeleton`; after the switch-over (capture) |
| I11 | Every persisted type has a typed wire format, schema check and round-trip test. | Type: `#[derive(Fields)]` gives the wire-check table | `next-model`, `next-library` |
| I12 | Error causes are kept, never flattened to strings across crates. | Type: no `String` payload variants; the reviewed `Message` holds `&'static str` | every new crate; after the switch-over (kept crates) |
| I13 | Every PR into `main` is built on Linux, Windows and Android at its tip before it merges; each commit passes the Linux gate (the commit rule). | CI on PRs into `main` | `next-skeleton` |
| I14 | An op exists only for what its kind allows; every change is one undo step, a delete that removes files included (its files go to the trash). Placement under a parent stays a runtime check in `preview` (the tree is built at runtime). | Type: sealed capability traits from domain's `kinds!` table bound the `Op` constructors; private `History`, read only as `UndoState`. Test: inverse-op property test | `next-library` |
| I15 | The UI is one walk over the root value: a node's type picks its view, its depth its egui panel, its path (identities, never names or tree positions) its egui `Id`; every interaction is an intent; each field kind has one widget; each command shows only where its node's type puts it; the walk reads derived data and never computes it. | Type: exhaustive kind matches (`deny(clippy::wildcard_enum_match_arm)` in the walk's match modules); search row, row menu and Update strip built only by the renderer; `sqyre-app` cannot name egui. Test: frames without a commit compute no derived data | `next-ui`, `next-app` |
| I16 | Every size, space, colour, stroke, radius and text style is a theme type only the theme constructs; `sqyre-next-ui` builds the one `egui::Style` and font definitions from them (the theme names no egui type, owner, 2026-12-13). | Type: private constructors in `sqyre-theme`; I19's deny rows | `next-ui` |
| I17 | Every error and warning is a `Problem` shown as an icon at its path, on each of its tree ancestors and its entity's list row, and at every reference to it. | Type: `Problems` is the only report API | `next-ui` |
| I18 | Every surface is a `Surface` whose kind, derived from what opened it, picks the egui container that does its opening, keys, closing and size. | Type: exhaustive matches over `SurfaceKind` (`deny(clippy::wildcard_enum_match_arm)` in `surface/`); raw windows only in `surface/` | `next-ui` |
| I19 | egui is a dependency only of `sqyre-ui` and `sqyre-overlay`. | `cargo deny` wrappers on the egui crates | `next-skeleton` |
| I20 | A field's `Default`, wire default and skip predicate are one value; every value round-trips, an emptied one included. | `wire_default!`; omitted-defaults and round-trip tests | `next-model` (carried) |
| I21 | Whether a field is used in its value's mode has one answer, `ignores`; an ignored field is unread, unchecked, hidden and kept. | Type: `ActionKind::ignores(FieldId)` over ids the derive emits, so a misspelled field does not compile; test: the walk shows a field exactly when it is not ignored | `next-model` (typed ids); `next-ui` (hiding) |
| I22 | A field holding one of a fixed list of words is an enum; an unknown word is a decode error; option lists come only from the enum. | Type: `string_enum!`; option lists only from `ALL` | `next-model` (carried) |
| I23 | Facts about an action type are read from its field table or one exhaustive match. | Type: `const fn` over `ActionType::fields()`; `deny(clippy::wildcard_enum_match_arm)` in `action/fields.rs` and `action/meta` | `next-model` |
| I24 | Until the switch-over: no new crate depends directly on an old one, only `sqyre-next-adapters` depends on a kept crate, and no old or kept crate depends on a new one. | `cargo deny` rows | `next-skeleton`; ends at the switch-over |

**Not covered:** algorithm internals of `sqyre-match` / `sqyre-vision`;
the overlay button hosts
([`overlay-host-consolidation.md`](../docs/plans/overlay-host-consolidation.md)).
Deferred, each waiting on the owner:

- **Merge** on a rename onto a taken name (programs, items, macros): the
  entity taking over gains the belongings it lacks (per resolution bucket
  for points and search areas; overlay buttons per program for macros).
  Today a rename onto a taken name offers Overwrite or Clear. It would add
  a third resolution path to every kind.
- **Action icons:** settled (owner, 2026-12-13) — the hand-painted
  image-search lens, mouse drag and grid stay hand-painted (~70 lines,
  no Phosphor equivalents); glyph actions keep Phosphor glyphs, and
  the keycap and mouse button stay custom-drawn. See
  [`plans/next-ui.md`](plans/next-ui.md) decision 3.
- More list sort keys (created, modified, per-kind fields); created and
  modified would need timestamps stamped by `commit`.
- **Converter:** a one-time old → new data converter. Without it, old
  forms load as broken entries and are fixed by hand in the YAML Builder.
  It cannot outlive the old crates, so one could only ship beside the last
  release before the switch-over.
- **Updating:** the Update port and its adapter wait for the switch-over
  (owner, 2026-12-14), where the kept `sqyre-update` crate lands on the
  new ports directly. This supersedes `next-run` decision 12's pointer
  at `next-app`.
- **Image picking in the Data Editor** (a new icon variant's image, a
  mask's image) has landed over the file-picker service in
  `next-app`: picked through `FilePicker` on a Job (Images filter;
  the picked file read and encoded as PNG on the job), a new
  variant created through the door with the picked bytes and
  selected, a mask's image set or removed through persist's
  `Op::set_mask_image` seam (the shape settings stay stored beneath
  it, and removal falls back to them); a cancelled pick is silent
  and failures are problems at the asking form. The program
  form's **window picker / folder row**, deferred with it from
  `next-app` commit 5 (owner, 2026-12-14), has since landed
  (owner, 2026-12-15): the row
  leads with the loaded process icon (a listed or picked window's
  OS icon, else the saved icon while bound as saved) or the
  window glyph, opens a Popup picker listing windows through
  `WindowFocuser::list` on Jobs (own order, list filter matching,
  Esc closes; a pick writes the `ProgramMeta` draft, no new
  commit door), Clear empties that draft, and the folder — only
  with a path, the package on Android — reveals through
  `PathRevealer`, failures as problems at the row. The
  **move-data-folder entry point** and a list search row's
  **refresh action** stay deferred (owner, 2026-12-15; a
  typed-path entry point was considered and not taken), refresh
  included (a library rescan, not a pick); the hub's Screen Cap /
  Show-Hide satellites stay deferred with them, needing their own
  capture/window-toggle service design — none is stubbed.

## Milestones

### `next-skeleton`
**After** — · **Makes true** I9 (the test), I10 (new tree), I13, I19,
I24 · **Fixes** S28 (CI never built this branch; dead feature sets)

- The frozen baseline: `make fmt && make check && make test`, `make
  windows`, `make android-check` (Android devcontainer) pass on the tip,
  each failure fixed in its own commit naming the commit that broke it.
- A Windows CI job (MinGW for `ring`) on PRs into `main`; CI builds and
  tests both trees.
- `crates/next/` in the workspace; `make next` builds `./bin/sqyre-next`;
  `make check` and `make test` cover both trees.
- `cargo deny`: the I24 rows; the Target's layer edges for each new crate
  as it is created; egui only in `sqyre-next-ui` and `sqyre-next-overlay`.
- `crates/next/clippy.toml`: the root bans, plus raw egui (the bans
  widen to every builder: `Panel`, `Window`, `Popup`, `Modal`, `Area`,
  `ScrollArea`, `Grid`), `egui::{Context, Ui}::data` / `data_mut` (no app
  state in egui's temporary memory) and `std::env::var*`.
  `sqyre-next-ui` and `sqyre-next-app` add `std::thread::spawn` and
  `std::thread::Builder::spawn`. diff-quality flags a `clippy.toml`
  missing a ban of its parent.
- `architecture.rs` over the new tree: `expect(clippy::disallowed_methods)`
  only in `widgets/`, `layout/`, `surface/`, `Jobs` and each crate's env
  module; no `static` `dyn` outside named FFI slots; no egui type in
  `sqyre-next-ui`'s public items; every widget id a path.
- Each new crate starts with `#![forbid(unsafe_code)]` unless it has FFI.
  New crates have no features but `test-support` and `sandbox`; a `make
  check` script fails when a normal (non-dev) dependency turns on
  `test-support` (`cargo tree -e features --edges normal`).
- `AGENTS.md`, `crates/AGENTS.md` and the skills describe the two trees,
  the freeze and the I24 rows.

**Enforced by** CI; `cargo deny`; clippy; `architecture.rs`.

### `next-model`
**After** `next-skeleton` · **Builds** `sqyre-next-domain`,
`-fields-derive`, `-serialize`, `-validate` · **Makes true** I5 (the
type), I6 (part), I11 (part), I12, I20, I21 (typed ids), I22, I23 ·
**Fixes** S4 / S34 (names compared differently per kind and looked up
case-insensitively in places), S24–S26 (public demo data, alias wrappers,
WASM leftovers), S48 (atlas `disabled` ⊆ `members`; three resolution
maps), S49 (coordinate refs are reparsed
strings whose kind is an attribute), S51 (a press written three times, two
state enums), S52 (Loop and While differ only in their stop test), S54
(only Loop and Image Search require a name)

Copies of today's domain, serialize and validate, then:

1. **Names.** `NameKey::of(&str)` (`caseless`, trimmed, no locale) is the
   only name comparison. `EntityName<K>` (a variable's too) and `TagName` hold
   their name privately and give its key. `K` is one of domain's sealed
   `kind` markers (`kind::Macro`, `kind::Item`, …), one per `EntityKind`:
   domain types name them, so they cannot live in persist. Program and
   program-entity names and references become typed with step 3
   (`CoordRef<K>`) and step 6 (program entities), which build their types. A `TagName` is a tag path:
   segments split on `/` and trimmed, keyed segment by segment; it
   replaces the `Vec<String>` tags on macros and items and the hotkey tag
   filters, and today's four comparisons (`==`, `trim() ==`,
   `normalize_tag_path`, `tag_filter_name`) become one. Tags differing
   only in case are one tag (a behaviour change, with its map rule); a tag
   group shows the spelling that sorts first by code point among those in
   use ("Farm" before "farm"), per segment.
   `NameKey` implements only `Eq`, `Ord` and `Hash` (no `From<&str>`,
   `PartialEq<str>` or `Deref<Target = str>`). Keys are built once at load
   and commit and indexed, not per comparison on hot paths.
   `EntityName::new` cannot fail: a bad name on load decodes verbatim and
   `validate_name` reports it. `EntityName`'s `==` compares by key, so
   `a.name == b.name` cannot bypass I6; round-trip tests compare YAML
   bytes, as the golden fixtures do.
2. **`sqyre-next-fields-derive`**, with `trybuild` (a workspace
   dev-dependency later milestones reuse), tried on one settings group.
3. **Field newtypes**, each a `FieldType`: `CoordRef<K>`, `Rgb` /
   `ColorSource`, and `Count`, a literal `u32` or a number expression (a
   variable such as `{n}`, or arithmetic over variables, as loop counts
   take today); 0 runs nothing, as the action-tree map says (decided
   2026-12-12), and one that evaluates below 0 is a run error.
   `CoordRef<K>` (`K` a `CoordEntity`: point or search area) is unset, an
   entity in a named program (a point field may name a search-area cell;
   a search-area field may add cells), one whole `{variable}` read as a
   reference at run time, or malformed text kept verbatim for validate.
   There are no program-less references (decided 2026-12-12).
   `ColorSource` is a literal `Rgb` or one variable, which the new
   executor fills in (today's executor never does).
4. **Action types**, one family per commit with its maps and golden
   fixtures, written with the derive:
   - `Press { input: Key | Button, state }` for Click, Key and Navigate
     Select's select: written `key:` or `button:` (exactly one), `state`
     Tap unless Down or Up, a new Press the left button; the select is a
     nested `select:` press (decided 2026-12-12).
   - `Scroll { direction }`.
   - `Loop { name, count: Option<Count>, condition, subactions }` absorbs
     While: `condition` is an `Option<Condition>`, a toggle, on exactly
     when `match` or `clauses` is written (on always writes `clauses`);
     `match` is omitted when "all" (decided 2026-12-12).
   - `delay_class` from the value; `search_area` in `DetectionBranch`;
     `name` optional on each action that has one, Loop and Image Search
     included.
5. **Rows, nested structs and actions** derive `Fields`; `ignores` takes
   `FieldId`. Each action variant becomes its own struct
   (`ActionKind::Wait(Wait)`), one family per commit, so ids read
   `Wait::MESSAGE`. A type's own unused-field rule is `impl Unused`, which
   every derived type writes (empty when it has none); the derive or-s in
   its flattened members' rules. Settings derive `Fields` when they are
   copied into the new tree (step 7, `next-library`) (decided 2026-12-12).
6. **Program entities:** serde domain types with the derive and
   `wire_check`; `MonitorSlot`, `GridSize` (`NonZeroU32`), one atlas
   member list with `enabled`, coordinates as `Resolution → { scale,
   points, search_areas }`. Each entity is written only under its name, as
   its kind's mapping key (`Entities<K, T>`, name order; a name written
   twice fails to read, case-only twins read for the library to report);
   a key the format does not define is reported, never kept through a
   save; items write `rows` / `cols` like search areas; the overlay
   button is built here too (decided 2026-12-12). A one-of is one field
   value (`FieldRef::OneOf`), which the derive gives any enum of
   alternatives: Press's input and an atlas member's `point` /
   `searcharea`.
7. **`RunOptions`** (`Bounded`), stored in settings. No sentinels: "use
   the default" is `None` of an `Option<NonZeroU32>`
   (`while_max_iterations`, `close_matches_distance`,
   `Bounded::MAX_ITERATIONS`), never 0 or ≤0. `Bounded::new` asserts `min
   <= max` and a `const` forces every range to evaluate;
   `BoundedNum::from_f64` documents that it saturates. The run's loop limit is
   always a whole number from 1 (default 100,000), not optional; a
   repeating detection with no cap runs to it (not today's 100); a
   detection's wait seconds (unset: no time limit; 0: look once) and
   interval (unset: the platform's) are unset values too (decided
   2026-12-12).
8. **`RunnableMacro(Arc<Macro>)`** in validate: a private field, a
   read-only `Deref`, a cheap `Clone`; only `RunnableMacro::check(&Macro)`
   builds it.

`#[derive(Fields)]`: wire key from serde (the drift test stays), default
from `wire_default!`, kind from the field type's `FieldType`, label from
the name, help from the doc comment (required), order from declaration,
group from a flattened nested struct, required from serde (a field with no
serde default), unit from the field type's `FieldType` (newtypes `Millis`,
`Seconds`, `Percent`). Closed attribute set: `kind`, `output`, `label`,
`advanced`, `summary`, `needed`, `skip`. It is for saved types
only; view types use `next-ui`'s `#[derive(View)]` (step 3).

- **Typed field ids:** one `FieldId<T>` constant per field
  (`Wait::MESSAGE`); `ignores`, validate, the executor and the walk take
  `FieldId`, never a wire string.
- **One trait:** every type with fields, `ActionKind` included, implements
  the one visit trait. Today `ActionKind` has inherent `visit_mut` /
  `ignores` and rows implement `Visit`, so a walk needs two entry points
  (spike).
- **Values carry their kind:** `FieldRef` and `FieldMut` variants carry
  the kind (`Bounded(&mut i32, Bounded)`, `Ref(name, EntityKind)`),
  replacing today's `FieldKind` × value pair, so `edit`, validate and the
  reference walks are each one exhaustive match over the value with no
  impossible arm; the derive builds the variant from the field's kind.
  First, the entity references still held as text (Navigate Select's
  `program` and `atlas`, Image Search's `targets`, the overlay button's
  `showwhenfound`) become `EntityName<K>` (owner, 2026-12-12).
- **Enum options:** an enum field reaches its enum's `ALL` (wire word and
  label), so a choice lists labels; today's table holds wire words only.
- **Diagnostics:** a missing doc comment is a `compile_error!` at the
  field's span ("field `tolerance` needs a doc comment; it becomes the help
  text"); `FieldType` carries `#[diagnostic::on_unimplemented]` naming
  `FieldType` and `#[field(skip)]`; blanket impls (`Option<T>`, `Vec<T>`)
  carry `#[diagnostic::do_not_recommend]`.
- **Support paths:** generated code uses `#[doc(hidden)] pub mod __private`
  in domain; `crates/AGENTS.md` says only the derive uses it and
  diff-quality flags `__private` outside generated code.
- **Build cost:** `syn` 3, the major `serde_derive` and `thiserror` 2
  already build with `full` (features unify, so trimming them saves
  nothing); a clean build is measured before and after.
- **Errors:** `thiserror`, causes as `#[from]` / `#[source]`, no `String`
  payload variants; the documented `Message` holds `&'static str`, so
  dynamic text is a typed variant (`InvalidName { name, source }` and the
  like).
- **Not carried:** WASM cfgs, alias wrappers, cross-crate re-exports;
  demo data only behind `test-support`.
- `#![deny(clippy::wildcard_enum_match_arm)]` in `action/fields.rs` and
  `action/meta`.

**Enforced by** type; `trybuild` cases with our messages (the derive's own
messages only); golden fixtures of the new format,
byte-stable; omitted-default and round-trip tests; `NameKey` table test
(ASCII, `ß`/`ss`, composed `é`, Turkish `İ`, whitespace, a case-only
rename) and coverage floor; one test per crate walks `source()`.

### `next-library`
**After** `next-model` · **Builds** `sqyre-next-persist` · **Makes true**
I1, I2, I3, I4 (part), I6, I11, I14 · **Fixes** S2 (undo restores a
macro's name in place, outside `commit`), S16 (program entities
hand-parsed with no schema check), S30 (CRUD over a dozen surfaces with
different rules), S47 (about 40 `.max(1)` calls)

Written fresh in final form, with today's persist only as a reference: a
copy does not build against the new domain (owner, 2026-12-12). The
library door is carried as a design, not as code. Persist depends on no
ports (the Target): monitor rectangles come in as values, `DesktopRect`
moves into domain, and point and search-area resolution leaves persist for
the executor (`next-run`); the data-dir names are persist's own (owner,
2026-12-12). Then:

1. **Data dir** `~/.sqyre-next` and its pointer under
   `~/.config/sqyre-next/`, held as values (`DataDir`, `ConfigDir`)
   passed to whatever reads or writes them: no process-wide override.
2. **Unique names:** uniqueness by key in `commit` and at load; a taken
   key is refused naming its holder, an entity's own key is free (a
   case-only rename is allowed), and a duplicate on load is a broken
   entry. Every lookup takes `&NameKey`.
3. **Kinds.** Measured first (2026-12-12, release, 1,000 macros of 200
   actions, a 7.4 MB `db.yaml`): load 1.3 s, a `Library` clone 40 ms, its
   encode 328 ms. A clone costs an eighth of the save every commit already
   makes, so `preview` applies its ops to a clone and `commit` swaps it in.
   What a kind allows is a fact about the kind, so it lives in domain
   beside the rest of them, not in persist: each row of domain's `kinds!`
   table lists its ops, and emits both the sealed capability impls on its
   marker (which bound persist's `Op` constructors) and `EntityKind::ops()
   -> &'static [OpKind]` (which the renderer reads to place row menus, and
   `next-app` maps onto its `Command`, adding Save, Revert, Undo and Redo).
   An overlay button keeps only New and Delete: its name is its macro's, so
   a button for another macro is a new one (owner, 2026-12-12).
   Whether a delete moves files is the spec's `files`, not a second flag
   (owner, 2026-12-12). The entities map's Kinds table lists each kind's
   changes, checked against `EntityKind::ops()`.

   ```rust
   kinds! {
       Macro         = (EntityKind::Macro) referable: New, Duplicate, Rename, Delete;
       Action        = (EntityKind::Action) referable: New, Duplicate, Delete, Move;
       Variable      = (EntityKind::Variable): New, Rename, Delete;
       Program       = (EntityKind::Program) referable: New, Duplicate, Rename, Delete;
       Item          = (…) referable: New, Duplicate, Rename, Delete;
       Point         = (…) referable: New, Duplicate, Rename, Delete;
       SearchArea    = (…) referable: New, Duplicate, Rename, Delete;
       Mask          = (…) referable: New, Duplicate, Rename, Delete;
       Atlas         = (…) referable: New, Duplicate, Rename, Delete;
       OverlayButton = (…) referable: New, Delete;   // its name is its macro's
       Variant       = (EntityKind::Variant) referable: New, Duplicate, Rename, Delete;
   }

   ```

   Every saved kind is `Entity` (updatable). An action's `name` is a
   field: changing it is an `Update`, so `Action` has no `Rename`.
   Per-value refusals stay runtime checks in `preview`: General (and its
   hub) cannot be renamed or deleted; Original, General and the hub
   variants cannot be renamed. Each entity has an `EntityId<K>`, an
   in-memory identity given at load and to each new entity, never saved
   (the wire format refers by name); a `Target<K>` holds one, so an op's
   target survives a rename.
   Every kind known by its name is held in an `Entities<K, T>`, which
   gives the ids: a macro's declared variables too, saved as a mapping
   from each variable's name like a program's entities (owner,
   2026-12-12).
   One idea, one type (owner, 2026-12-12):
   - **Macro name.** A macro's name is only its key in the library, like a
     program's: `Macro` holds no name. A macro document on its own
     (export, import, the YAML builder) carries `name:` first, read by
     `decode_macro_document`.
   - **Actions.** An action's identity is an `EntityId<kind::Action>`,
     never saved (no `uid` on the wire); the root is known by its place.
     A list in the tree is a `TreeNodeRef`: an action's children or its
     Else list. Insert and move slots name real siblings, so no Else
     folder id exists.
   - **Variable names.** One type, `EntityName<kind::Variable>`. A field
     may hold a name as a reference only for a kind its `kinds!` row marks
     `referable` (the sealed `Referable`): a variable is not, so a field
     naming one still says whether the action sets it (`output = ..`) or
     reads it (`kind = Text`).
   - **Targets.** Two shapes: `Target<K>`, by id, for an op; and
     `EntityTarget`, by name, for a rename or delete references follow,
     one variant per kind holding its typed name or `EntityRef<K>`. A
     rename is `EntityChange::renamed(from, name)`: the same target before
     and after.
   - **Atlas members** are `AtlasTarget`s; a kind's spec says nothing of
     coordinates beyond `per_resolution`. Image-search targets are
     `ItemRef`s and catalog items `ItemTarget`s, never text. A macro's
     starting values are `Macro::initial_variables()`, the one source.
4. **Typed ops.** `Op` (`#[must_use]`) has private fields and a
   constructor only for what a kind allows. The capability traits and
   their impls come from domain's `kinds!` table (step 3); the
   constructors are written by hand. Each capability trait is sealed and
   says why it fails:

   ```rust
   #[diagnostic::on_unimplemented(
       message = "`{Self}` entities cannot be renamed",
       note = "what a kind allows is its row in `kinds!` (sqyre-next-domain/src/names.rs)")]
   pub trait Renamable: sealed::Sealed + Kind {}

   impl Op {
       pub fn create<E: Entity>(place: E::Place, value: E) -> Op where E::Kind: Creatable;
       pub fn duplicate<K: Duplicable + Held>(t: Target<K>) -> Op;
       pub fn rename<K: Renamable + Held>(t: Target<K>, to: EntityName<K>, replace: Option<Replace>) -> Op;
       pub fn delete<K: Deletable + Held>(t: Target<K>) -> Op;
       pub fn update<E: Entity>(d: Draft<E>) -> Op;   // sealed, one per kind
       pub fn move_action(t: Target<Action>, to: TreeNodeRef, slot: InsertSlot) -> Op;
   }
   ```

   An `Entity` is what a form edits, an entity's own fields only (owner,
   2026-12-13): a macro's `MacroMeta` and a program's `ProgramMeta`
   (each flattened into its struct, so the wire format is unchanged), a
   whole program entity, a `VariableDecl`, or an `Action` (whose children
   an update keeps). What an entity holds changes only by its own ops. A
   `Place` says where a new one goes: a macro or program by name,
   `InMacro`, `InTree` (a list and a slot), or `InProgram<K>` (a point or
   search area at one resolution). A point or search area is one entity
   at every resolution: rename, duplicate and delete act at all of them,
   and New at one (owner, 2026-12-13). `Library::target(id)` checks an
   identity the library holds; `Library::draft(target)` reads one to edit.
   `Library::preview(&ops) -> Result<Preview, OpError>` applies the ops in
   order to a copy, following each rename and delete through every
   reference in the macros and programs (one walk over `Visit`; a list row
   whose reference a delete clears is removed), and changes nothing; step
   5 turns it into the checked commit. Icon variants are not `Held` yet:
   their ops come with step 7, when program files load (owner,
   2026-12-13).
5. **Checked commit.** `LibraryHandle::load(&DataDir)` is writable, or
   read-only with its load error and no `Writer`, so a library that did
   not load is never saved over. `Writer::preview(ops, &LiveHolders) ->
   Result<Checked<'_>, CommitError>`: `Checked<'w>` (`#[must_use]`)
   borrows the `Writer` mutably and shows its `ChangeReport` (every
   rename and delete, and every reference they change, the live hotkey
   tag filters included, so the confirm lists them all), and
   `Checked::commit(self, LiveHolders) -> Result<ChangeReport,
   SaveError>` consumes it, so a second preview while one is held is
   E0499 and a stale `Checked` cannot commit. A preview and a commit
   report one thing, so they share `ChangeReport`. The commit saves
   `db.yaml` (atomically) before the library takes the change: when the
   save fails nothing changes, and the `Writer` keeps the `SaveError`
   until a save succeeds (owner's rule in the entities map). A preview
   shown across frames (a delete confirm) keeps its ops and previews again
   on Confirm; drafts stay the cross-frame value. Placement under a
   parent stays a runtime check in `preview`. There is no `macros_mut`:
   tree edits, variables, macro meta, YAML Apply and recorder inserts all
   commit. `ChangeReport` has no `live_changed`: settings save when they
   differ from their last save (`next-app`). Recording inverse ops lands
   with the history that reads them (step 6), and a delete's files go to
   `trash/`, pruned at startup after `TRASH_KEEP_DAYS` (30), with the
   program files (step 7): no entity has files before then.
6. **History.** Private `History`: each commit records one step, the
   inverse of what it did: the macros and programs it changed as they
   were, each under its identity, with the broken entries and the live
   hotkey tag filters when it changed those. Every change lives inside a
   macro or a program, so putting those back undoes it exactly,
   references included, and targets still name what they named. An entry
   counts as changed when it saves differently: names and references
   compare by key, so a case-only rename is caught only that way.
   `Writer::undo` / `redo(LiveHolders)` save like a commit (a failed save
   changes nothing and keeps the step) and record the step that reverses
   them; a new commit drops the redo steps; `UNDO_LIMIT` (100) keeps the
   newest. `set_saves` (a move) clears it; a reload or import is a new
   `LibraryHandle`, so it starts empty. Outside persist it is only
   `UndoState`.
7. **Programs and their files.** `db.rs` decodes each program entry with
   its codec, with no hand walk. `files.rs` gives every entity its one path
   (`images/process/{program}.png`,
   `images/icons/{program}/{item}~{variant}.png`,
   `images/SearchAreas/{program}/{name}.png`,
   `images/masks/{program}/{name}.png`) and carries a commit's steps out as
   moves, so undo is the recorded moves reversed. A commit carries out its
   file steps first, then saves `db.yaml`; when either fails, the moves are
   undone and nothing changes. `LibraryHandle::load` scans each item's icon
   files into its variants. A new variant's PNG bytes travel in the op, and
   its value is create-only (`VariantImage` is a `Made`, not an `Entity`).
   Every delete and every Overwrite goes to `trash/{unix_secs}-{uuid}/`;
   undo brings it back, and `prune_trash` empties what is older than
   `TRASH_KEEP_DAYS` (30); `next-app` calls it at startup.
   `decode_program_document` / `encode_program_document` read and write a
   program document (`name:` first) checked against the generated program
   schema, as a macro document is. The YAML Builder and program import
   screens belong to `next-ui` / `next-app`, with their tests.
8. **Runnable macros.** The library keeps each macro as checked, a
   `MacroCheck` (`Result<RunnableMacro, Arc<ValidateError>>`: the library
   is cloned per preview and `ValidateError` is not `Clone`). Load checks
   every macro; `preview` checks again each macro the ops saved
   differently, a reference the commit rewrote or cleared included, and
   `Step::apply` each one an undo or redo puts back. "Saves differently"
   is one helper, `history::changed_ids`, shared with the history.
   `Library::runnable(id)` gives a macro's check and `unrunnable()` lists
   the macros that cannot run, with why, beside the broken entries.

**Enforced by** type; `trybuild` cases with pinned `.stderr`: one per
missing capability, one for `Op::update` on a non-entity (a variant image
is a `Made`, not a draft), and a held preview (E0499); stable rustdoc
ignores the error code on a `compile_fail` doctest, so no lock is a
doctest. Also: the inverse-op property test (files included); load → save
round-trip with broken entries; tests at commit and load for uniqueness; a
`Foo` / `foo` lookup table test; file-step tests for each step kind, the
trash and prune; variants scanned at load; commit tests that a failed file
step or save moves everything back; a test that a commit clearing a
reference makes the macro that held it unrunnable until undone, and one
that a macro loaded invalid is listed; coverage floors on `LibraryHandle`,
the history, the library and `files.rs`. Tests on a broken program in
import and the builder are carried to `next-ui` / `next-app`.

### `next-run`
Plan: [`plans/next-run.md`](plans/next-run.md).

**After** `next-library` · **Builds** `sqyre-next-ports`, `-bridges`,
`-executor`, `-adapters`; an additive `sqyre_vision::search` · **Makes
true** I4, I5, I7 (new tree), I8 (new tree), I9 (part) · **Fixes** S3
(sub-macros never validated), S5 (three image-search orchestrations), S6
(`RunKit` built twice), S7 (Windows Focus Window matches differently),
S12 (services reach the UI and executor through six global registries),
S13 (hotkeys mixes OS hooks with pure bridges), S17 (run limits defined
twice; `ExecDeps` mixes tunables and services), S18 (`validate_macro`
called from six places), S23 (Linux-only types at the top of ports)

1. **Ports.** `sqyre-next-ports` is one OS-neutral surface of traits,
   values and errors, and nothing in it is one OS's own (S23): the old
   Linux-only types were wiring inside the kept crates, and
   `SessionWarning` names the situation, not the OS. Services arrive as
   values; there is no registry, `install_*` or `static` `dyn` (I9).
   `ScreenCapturer` has one RGB path (`capture(rect, Freshness)` with a
   `FrameToken`; `capture_area` clamps to the desktop); `CaptureSession`
   replaces the 19 `CaptureStatusHooks` closures; `OverlayDetection`
   with `SpanCounter`, the one span-nesting rule, replaces the
   detection-span statics and the omit hooks; `HeldInputs` replaces
   `PROCESS_INPUT`. `WindowFocuser` lists, reports the active window and
   activates one it listed; `WindowBinding::matches` is the one window
   rule on every OS (S7, `runtime/window-focus.md`: today's Linux rule,
   owner 2026-12-12) and `focus` the only way to focus a binding.
   `TemplateSearch`, `PixelSearch` and `Ocr` carry the vision work;
   `MacroLookup` and `RunCatalog` what a run reads from the library;
   `ContinueWaiter` and `RunPrompt` end a wait with a `Stopped` outcome,
   never an error, over a read-only `StopSignal`. The run log, highlights,
   click effects and live variables live here with their shared
   implementations, and `sqyre_next_ports::diag` is the new tree's diag
   façade. A kept crate's error travels as the typed `#[source]` of a
   `Backend { op, source: BackendCause }` variant, the one named
   exception to the `dyn Error` ban, which ends at the switch-over (owner,
   2026-12-12). `test-support` has a fake for every trait.
2. **Bridges.** `sqyre-next-bridges` is written fresh over the new
   `Key` (hotkeys a reference). A backend only turns native events into
   `HookEvent`s; `Router::route` settles each key where it lands, one
   branch per `runtime/global-keys.md` rule, and `Effects::run` raises the
   stop before the continue wait, the chords and the recording see the
   key, returning what fired as values (`Fired`), never through
   callbacks. `StopFlag` is the one writable stop; a run holds only its
   `StopSignal`. Each bridge is a shared value with no global behind it:
   `ContinueWait` implements the `ContinueWaiter` port on a condvar a
   test drives, `MacroChords`, `Recording`, `ScreenClick`, `PopupEscape`,
   `PointerButtons` and `PanicKey`. Their "wants moves" checks stay
   lock-free per bridge, not in a static. The UI gets status as values
   (`RecordingStatus`, `ScreenClickDraft`, `Picked`) and writes its own
   text. `Chord` (display `ctrl + a`) and `partition_pending`, the
   chooser groups, live here. The old Linux rule that dropped `cmd` from
   a chord holding `ctrl` read data saved by an old egui, so it is gone.
   No threads, no OS calls. The executor reaches the bridges only through
   the ports they implement (`ContinueWaiter`, `StopSignal`), never
   hotkeys, so its edges are ports, validate and domain.
3. **Runnable macros.** `sqyre-next-executor` runs only the
   `RunnableMacro` the library keeps: `run(&name, &RunnableMacro,
   &RunKit)`, and a plain `&Macro` does not compile.
   `MacroLookup::get(&NameKey) -> Result<NamedMacro, LookupError>`
   (`Missing`, `Invalid { name, source }`) returns the kept value with its
   name as spelled and never validates (edge `ports → validate`). Run
   state is the executor's own: its variables, the Run Macro stack, the
   window it focused from, the frame memo; nothing writes the macro.
   Points and search areas are placed on the live desktop here
   (`coords.rs`): the recording at the primary monitor's resolution, else
   the first that holds the name, scaled by the live display scale over
   the recorded one, plus the monitor's origin; a position that reads a
   `{variable}` is already live. Cycle and depth stay runtime checks.
   Errors: `MissingMacro`, `InvalidMacro { name, source }`, `NoRoot`,
   `Cycle { stack }`, `DepthExceeded { max }`, and `Action { macro_,
   action, kind, source }` for one action's typed failure. Break,
   Continue and a stop are flow, never errors: a stop ends the run with
   `Ok`, and held inputs are let go however it ends.
4. **Run kit.** `RunKit::new(RunOptions, RunServices, MacroLookup,
   RunCatalog)` takes values, and every launch site calls
   `RunKit::launch(Launch, &name)`: a hotkey, the toolbar, an overlay
   button and Run Macro give one error for a macro that cannot run.
   `RunServices` holds one port per service, the run's `Clock` (a test's
   never sleeps), its `StopSignal`, the variables folder and the
   platform's poll interval. One detection shell serves Image Search, OCR
   and Find Pixel (`search-detection.md`, `waiting-actions.md`); OCR's
   target matching is the `Ocr::find` port, so the executor names no
   pattern engine. General's well-known entities (the old
   `ensure_general_program`: Monitor 1 Center Square, Image Search
   Reference), which blank detection actions name, are seeded through
   a `LibraryHandle` commit at startup — landing with `next-ui`'s
   vertical slice (owner, 2026-12-13), since the slice runs a copied
   macro live.
5. **One search.** `sqyre_vision::search(SearchInput) -> SearchOutput`,
   additive in the kept crate, composes what the executor's Image Search,
   Match Check and the overlay gate each composed by hand: blur, scale,
   cached template and mask, match, peaks, and the best score on a miss.
   A `SearchRegion` is a frame blurred once, its prepared search built
   once for every template searched in it, and each template takes the
   region's kernel, so the two blurs cannot disagree. A parity test holds
   it to the old composition for every method, scale, mask and blur; the
   gate's eight-icon tick costs the same (`make bench`). The new executor,
   Match Check and the overlay gate reach it through the `TemplateSearch`
   port, which `sqyre-next-adapters` implements (I24; owner, 2026-12-12);
   only vision depends on match in the new tree (I8).
6. **Adapters.** `sqyre-next-adapters` implements the new ports over the
   kept crates: `OsCapture` (capture, session and monitors) over capture,
   `OsInput` and `OsHeldInputs` over input, `OsWindows` (list, active,
   activate) over capture, `VisionSearch` (template and pixel) and
   `VisionOcr` over vision, and `OsHooks` feeding the OS hooks' tap
   (`OsHotkeys::tap`, additive in `sqyre-hotkeys`) into the bridges'
   router. Android reaches it through capture's and input's own android
   edges; update waits for its milestone (decision 12). It maps their
   old domain and ports types in `map.rs` (decision 11); it is the only
   new crate that names a kept one.

**Enforced by** type; a `trybuild` case (a plain `&Macro` does not run,
E0308); a table test (hotkey, toolbar, launch and Run Macro agree; the
error names the invalid sub-macro); a search parity test on a fixture,
and the gate's tick cost does not grow; a table test per clause of the
window rule (`window-focus.md`); a router test per `global-keys.md` rule
and per chooser rule, each cited in its map; a detection test per rule of
`search-detection.md` and `waiting-actions.md` "Detection waits" on a fake
clock, and the delay order of `playback-input.md`, each cited; the `cargo
deny` rows and layer edges of ports, bridges and the executor; coverage
floors on the ports, bridges and executor crates, the router, the continue
wait, `run`, `RunKit`, `RunnableMacro`, `WindowBinding` and `search`;
for the adapters, a mapping table test per mapped type and error, the
tap feeding a `Router` to the bridges' own effects, and coverage
floors on `map.rs` and `search.rs`.

### `next-ui`
**After** `next-run` (ports), `next-maps` · **Builds** `sqyre-next-theme`,
`sqyre-next-ui` · **Makes true** I3 (the report), I15, I16, I17, I18, I21
(hiding) · **Fixes** S20 (nine bare `thread::spawn` sites), S21 (three
status surfaces), S31 (the call site picks the widget), S35 (spacing
literals), S36 (each surface implements dismissal, keys and sizing), S38
(styling per call site), S39 (repaint and widget state per call site)

The renderer wraps egui's own mechanisms instead of rebuilding them beside
it.

**Vertical slice first** (owner, 2026-12-13; [`plans/next-ui.md`](plans/next-ui.md)
commit 0). Before the steps below are completed for every page, a
final-form subset — the theme scales, surfaces, leaf widgets and form
walk the Macros page needs for one action family (Image Search) —
renders that page wired to the real library (`MacroLookup`/`RunCatalog`
over a snapshot, General seeding through a commit, one `RunKit::launch`
site, pulled forward from `next-app`), and a macro copied from the
owner's data runs live on X11 through the new executor and adapters.
Each slice commit is the first increment of its crate, in final form;
nothing is built twice. The slice must pass live before the steps
below proceed; if the walk needs per-type renderer code beyond the
hand-written drawing views, or live input/capture/search/marks parity
fails, work stops for the owner's pivot decision instead of growing a
second UI mechanism (criteria and exit gate in the plan).

Slice status: 0a/0b landed (theme scales, renderer vocabulary,
surfaces, leaf widgets, the form walk, the tree widget, the test
harness). 0c landed: the Macros page wired to the real library in
`sqyre-next-app` (root value, dispatcher, drafts, derived caches),
`MacroLookup`/`RunCatalog` over a library snapshot, General seeding
through a commit, one `RunKit::launch` site, and Harness fixtures
(render, edit, Save round-trip, rename keeps selection, frames from
cached rows, the first audit scene). Buttons are icon-first by
construction (`ShowCx::button` requires a `ButtonIcon`, as do the
walk's own row buttons — Remove, Clear, the number steppers; only
menu choice rows are plain text), and every slice call site uses the
icon-only form:
no text is drawn, and the required label is the accessible name and
hover tip, so such a button is never unnamed. 0d's live gate is
pending the owner's pivot decision: the copied owner data loads with every form
broken (14 macros, 11 programs, none clean — the deferred converter's
scope), so no copied macro can run until one is fixed by hand, and
the YAML Builder that fixes are meant to happen in does not exist yet.
Commit 1 has landed since: the theme inventory is complete (action
pastels and the var-ref fill as palette data, every stroke the shell
installs a `Line` step, contrast tests over the text/background pairs
the palette is used in), and panels are egui's in show order and
sizing (`#[derive(View)]` places them panel-safely, unknown or
duplicate places are compile errors). Commit 2's remaining piece
landed too: the app's `Frame` carries its `Theme` and the shell
installs it when it changes, not only at startup. Commit 3 landed
after it: every surface is a `Surface` whose kind picks its egui
container (tooltip, including disabled tips; popup menu; prompt and
recorder over `Modal`; window), with one Harness fixture per kind.
Commit 4a landed after it: painted shapes go through one `Pen`
(`widgets::drawn`, with the sealed `Points`/`Measured` units),
repaints ask through `Repaint::{Tick, At}` (job wakes use it, so an
idle window cannot drop one), the Pill leaf exists, and tree rows
paint their category's pastel type badge. Commit 4b landed after
it: the one texture store (renderer-owned, threaded through
`ShowCx`) and the brand-S spinner on it, beside the toolbar's
running macro; the image view leaf lands with its first consumer
(the Data Editor's thumbnails), not before. Commit 5a landed after
it: nested field groups sit in cards, every blank action type,
MacroMeta and Point render each visible label exactly the times
their types hold such fields (ignored fields never), and Mouse
Move's smooth low past its high is a field problem on the low field
while Smooth is on. Commit 5b landed after it: the search row
(filter, sort toggle, `New`), row menus built by the renderer from
each kind's ops (secondary click or Shift+F10), virtualized long
lists, and the Update strip as a renderer type — the macro list
runs on all of it. Commit 5c landed after it: problems mark their
path, every tree ancestor and their entity's list row (recomputed
per problems generation, never per frame), warnings dismiss from
the status line while errors stay, a new problem pops its tooltip
once, and the audit scenes screenshot (macros page, the four
surfaces, pill, spinner, search row, form) into a new empty
baseline. Commit 6a landed after it: the zoomable image view
(fit, wheel-zoom at cursor, pan, checkerboard from the texture
store) and the mask editor view with its live scrim preview —
while a mask has an image its geometry hides and falls back to
the shape settings when the image goes. Commit 6b-1 landed after
it: the Match Check preview (ported heat-map pooling and scoring,
tolerance boxes, legend, hover probe) over a search result.
Commit 6b-2 landed after it: recorded-space coordinate canvases
(search-area rect dragged by body/corners, point placed by click,
cell selection painted over derived geometries in the walk), with
the SearchArea/Point entity editors over them. With that,
`next-ui` is complete; its remaining consumers are `next-app`'s
pages. A later fix: the status line is a second top strip directly
under the toolbar (`shell.md`), not a bottom panel. The side
panels close from toolbar toggles (hand-painted panel icons),
only their open state saved (`shell.md`). Section and group
headings are the renderer's one title row (`layout.md`): bold
body with weak count, help tooltip and right-end actions; a
nested field's label titles its card bold small. Long row
labels elide in their panels, whole text as accessible name
and hover tooltip (`surfaces.md`). Search fields carry their
name as a visible hint, which stays their accessible name
(`surfaces.md`). Tree rows carry context menus (Edit, Add
else, Disable/Enable, Delete; the Else folder's only Disable)
and the form's enabling checkbox reads Add else while hidden
(`action-tree.md`). Tree rows carry their fields' pills and
hover tips, with the detection-wait and clause composites
and Image Search's targets tinted by filter inclusion in
form and tooltip. Reference pickers show in the right panel as the
field's selected part; picking or closing returns to the
form (`shell.md`). Field editors complete `{variable}` at
the text end and the builders complete `@` the same way,
from the selected macro's known names (`fields.md`).
0d stays deferred
by the owner's decision (2026-12-13); the commits after the slice
complete it in order.

1. **Theme.** `Space`, `Size`, `Line`, `Radius`, `Color`, `TextRole`,
   `Tint` built only there, in ordered scales from an inventory of today's
   values; unit types for tuning. The theme is egui-free: it owns the
   values and scales, and `sqyre-next-ui` builds the one `egui::Style`
   (spacing, visuals, text styles) and the font definitions from them,
   installed once at startup and on a theme change (owner, 2026-12-13);
   its typed values are the only way in.
2. **Services** (in ui): ports traits built once by the app and handed to
   the overlay and the executor. `Option` only for a capability the
   platform may lack (capturer, OCR, window focuser); sinks (logger,
   highlighter, click effects, runtime-var sink, stop flag) are plain
   values with no-op implementations. `Services::unavailable()` exists
   only under `cfg(any(test, feature = "test-support"))`. `Jobs` (`spawn`,
   `drain`, wakes the UI) is the only way the UI starts background work.
3. **Intents.** `Path`, `Intent`, the `App` trait the app implements
   (its dispatcher and view state are `next-app`'s), presentations,
   `ViewCx` from `Services` (views are tested against a fake `ViewCx`
   under `test-support`). The `View` trait, `Place` and
   `#[derive(View)]` (in `sqyre-next-fields-derive`) arrive together:
   view types with no wire format (the root `Sqyre<'a>`, `Page<'a>`)
   derive it, its only attribute is `place`, and each derive rejects the
   other's attributes, with `trybuild` cases (owner, 2026-12-12).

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
       /// The root value and the services in one borrow: a `root(&mut self)`
       /// beside a `cx(&self)` cannot both be held (E0502).
       fn frame(&mut self) -> Frame<'_>;
       fn apply(&mut self, intents: Vec<Intent>);
   }
   pub struct Frame<'a> { pub root: Root<'a>, pub cx: &'a dyn ViewCx }   // names of a kind, images, capture, Jobs
   pub enum Intent { Select(Path), Open(Path), Close(Path), Run(Path, Command), Confirm(Path), Edited(Path) }
   ```

   - **Path → identity:** segments are identities, never names or tree
     positions: entities and actions by `EntityId<K>`, flat
     (an action's path does not hold its parents). A rename or a move
     changes no path. The path is the egui `Id` (`ui.push_id(path, …)`),
     so widget state lives in egui's memory under it and the renderer
     keeps no second store. App state (drafts, selection, open surfaces)
     lives in view state, never in egui's temporary memory.
   - **Two edit kinds:** an entity edits a `Draft<T>` in place, saved by
     the Update strip's Save as one commit; settings are live, each edit
     applying at once and saving when settled
     ([`settings-preferences.md`](../docs/examples/ui/settings-preferences.md)).
   - **Intents** are applied after the frame. A widget that changes a
     draft emits `Edited(path)`, so the app can recompute what derives
     from it.
   - **Derived data** (tree rows, the problems index, name-sorted orders,
     a draft's dirty flag) reaches the walk through `Root`; the walk reads
     it and never computes it (`next-app` keeps it).
4. **Drawing.** `widgets::drawn` with a `Pen`; `Measured` and sealed
   `Points` for sizes; units; `Repaint::{Tick, At}` and `Waker`; typed
   widget state by path in egui's memory; one texture store.
5. **Surfaces.** One `Surface`, of four kinds, each a plain egui
   container used as egui ships it: its opening, closing, keys, layer
   order and size are egui's, and the layer adds nothing beside them
   (owner, 2026-12-12). Behaviour egui already gives needs no map rule or
   test of ours.

   | Kind | egui container | For |
   |------|----------------|-----|
   | Tooltip | `Tooltip` | help, elided text, an action's view tip on hover |
   | Popup | `Popup`, `menu`, `ComboBox` | choices, suggestions, row menus |
   | Prompt | `Modal` | a command that needs a confirm, a recorder (it takes every key) |
   | Window | `Window` | a node deeper than the right panel |

   Esc closes the top one in egui's own layer order; a page change closes
   surfaces first.
6. **Walk.**
   - **Shape → view:** struct a block, enum a choice, `Vec` a list,
     `ActionTree` a tree, `Option` a toggle, reference a picker, primitive
     its widget. Every type's view implements one `View` trait (row,
     summary, form): derived, or written by hand only where drawing is the
     content (mask painting, search-area and cell drawing, the Match Check
     preview, the image zoom); the walk treats both alike. Lists stay
     lists: action-log finds are rows with thumbnails, Image Search
     targets a list whose rows are tinted by include or exclude.
   - **Depth → place:** a page's first level is the left panel
     (`egui::Panel::left`), the selected node the middle (`CentralPanel`),
     its child the right (`Panel::right`), deeper nodes a `Window`. Depth
     counts nodes (entity, action, row), not fields, so an action has one
     depth at any nesting. An action is edited in the right panel, and a
     reference field's picker is that field's child, so it shows where
     its depth puts it: no floating edit tip, no picker taking over a
     panel (owner, 2026-12-12). The panels are plain resizable egui
     panels; only whether each side is open is saved.
   - **Trees:** the action tree and every grouped list are
     `egui_ltreeview` views: its rows, keys and drag and drop, not ours.
     The Else folder row is the tree view's own: a drop on, above or below
     it becomes a `TreeNodeRef::ElseFolder` list and a slot in it, never a
     domain id.
   - **One widget per kind:** `edit(FieldMut)` is one exhaustive match over
     the kind-carrying `FieldMut` (`deny(clippy::wildcard_enum_match_arm)`
     in its module); leaf controls private to `widgets/`. The walk hides
     ignored fields, puts each group in a card and advanced groups in one
     Advanced block, and shows a field read-only with a reason when
     `ViewCx` lacks its service. One `List` for every growable list; a long
     one draws only its visible rows (`ScrollArea::show_rows`) over rows
     cached at commit. The AI and YAML builders share `ui::suggest`, the
     specs and the Update strip.
   - **Name sort** ([`lists.md`](../docs/examples/ui/lists.md)): every
     named `List` sorts by name, A–Z (default) or Z–A by `NameKey` (keys
     are unique in a scope, so there are no ties), chosen in its search
     row and saved per list in settings (a missing entry is A–Z). No caller
     sorts names itself. Groups reverse with the list; pinned rows (the
     macro list's trailing Untagged) stay at their end; the selected row
     stays selected and in view. The Data Editor's item sort adds its
     footprint and tag choices to these. Lists with their own order keep it
     and show no sort: action logs, Add Action, Image Search targets,
     runtime variables, the window picker and the hotkey chooser. Every
     filter, the command palette's included, matches its query as a
     case-folding subsequence; the palette lists its matches A–Z, with no
     ranking (owner, 2026-12-12).
   - **Placement** ([`shell.md`](../docs/examples/ui/shell.md)): a
     collection's `New` in its list's search row; a row's commands in its
     row menu; a draft's Save / Revert in the Update strip of what shows
     it, its buttons naming what they save ("Save macro", "Save action"),
     so two strips on screen stay distinct to a screen reader; Undo / Redo
     left of the right panel toggle; shortcuts and palette emit the same
     `Run`. Search row, row menu and Update strip are renderer types the
     app cannot name.
   - **Problems.** One session-only `Problems` store of `Problem {
     severity, scope: Path, message, since }` is the only report API (save
     failures from `LibraryHandle`, run outcomes from the run). An icon at
     the path, on each tree ancestor and the entity's list row (paths are
     flat, so ancestry comes from the cached tree), and at every reference
     to it; app-wide problems on one status icon; warnings dismiss, errors
     stay while their cause holds; a new problem pops its tooltip once.
   - **Citations:** table-test rows are named, and an Example Map rule may
     cite a row as well as a test function.
7. **Tests** go through `sqyre_next_ui::test::Harness` over kittest, whose
   queries by label and role are AccessKit queries: the table tests and the
   accessible-name walk read what a screen reader reads.

**Spike** (throwaway, 2026-12-11, on egui 0.36 over today's `Visit`
tables): one generic form renders all 21 blank action types, 127 fields,
each label once with ignored fields hidden (the test fails when they are
not); selecting, editing, Save, a rename keeping the selection and an open
draft, problems rolled up the tree and Esc in egui's layer order all pass
headless. At 50,000 actions a frame takes 0.14 ms from cached rows;
computing them takes 12 ms, the macro's YAML 29 ms, one action's 1 µs.

**Enforced by** private constructors in the theme; a contrast test;
exhaustive matches under `deny(clippy::wildcard_enum_match_arm)` in
`surface/` and the walk's match modules; one fixture per surface kind;
table tests (every blank action type, settings group and entity kind
renders each editable label once; a field shows exactly when it is not
ignored; reversing a list keeps groups, pinned rows and the selection; the
choice survives a restart); a dispatcher table test; coverage floor on
placement; the citation check resolves row names; screenshots of every
scene in the new audit list (owner, 2026-12-13 — fixtures named for the
maps' examples, a new baseline starting empty; the old 128-finding
baseline is not carried over).

### `next-app`
**After** `next-library`, `next-run`, `next-ui` · **Builds**
`sqyre-next-app` · **Makes true** I1, I9, I15, I19 · **Fixes** S2, S6 (the
Android kit clones the library every frame), S8 (the overlay's running
mark follows the list selection), S21, S30, S32 (layout rules are
conventions; 128 accepted audit findings), S33 (each Data Editor tab writes
its own form lifecycle), S40 (egui in every UI crate)

The app holds the root value and view state, dispatches intents and
builds `Services`; it names no egui type and tests through
`sqyre_next_ui::test::Harness`. Its first increments — root value,
dispatcher, `MacroLookup`/`RunCatalog` over a library snapshot, General
seeding, one launch site, and `page-macros` for one action family —
land early in `next-ui`'s vertical slice (owner, 2026-12-13) and are
completed here, not redone. The new settings types keep unusable stored
values as written and mark their rows, with no clamp-on-load (owner,
2026-12-13; `plans/next-ui.md` decision 4). `Settings` lives in
`sqyre-next-persist::settings` with a fresh wire shape (owner,
2026-12-14); the app loads it at startup, clamps only at the point of
use (`run_options()`, theme, panic key), and saves it after each
applied intent batch when it differs from its last save. Every
`Command` dispatches through one enablement table (clean, dirty,
running, read-only), deletes preview and confirm before committing,
a draft is dirty by wire bytes and rebases when its action changed
elsewhere, and `Command::Move` moves an action beside its sibling.
The toolbar carries a tab per landed page (Macros, Data Editor and
Settings have landed), in `shell.md` order. Commit 5 has landed:
the Data Editor page (program list left with New program in its
search row and the editor tabs at its foot; centre the selected
program's entities per tab, its own form on Programs; right the
selected entity's form over its draft through the same commit
door). Points and search areas list and edit in the active
resolution bucket (the primary resolution's, else the first).
Item variants list in the item form with their own row menus
(rename inline; duplicate and delete move their files through
persist), the selected variant's image in the zoomable image
view, and the mask editor previewing over an item image. An atlas
form adds members from the active bucket and edits its collection
only; an overlay button's macro picker renames it (delete +
create in one commit, fields carried over). Image picking has since landed: the item
form's Pick variant image and the mask form's Pick / Remove mask
image run `FilePicker` (Images) on Jobs — the picked file read and
encoded as PNG on the job — creating the variant through the door
with the picked bytes and selecting it, or setting the mask's
image through persist's `Op::set_mask_image` seam (removal asks
first and falls back to the stored shape settings); a cancelled
pick is silent and failures are problems at the asking form. The
Match Check / Screen Cap tools stay deferred: no map rule names
the tools.
The program form's running-program row has since landed: one
leading icon (the loaded process icon — a listed or picked
window's OS icon, else the saved icon while bound as saved — or
the window glyph) opening a Popup window picker over
`WindowFocuser::list` fetched on Jobs (own order, case-folding
subsequence filter, Esc closes; a pick writes the `ProgramMeta`
draft's path and title and Save commits it as before, with the
picked window's icon saved as the program's process icon in the
same step), an eraser clearing that draft, and a folder glyph
only with a path (the package on Android) revealing through
`PathRevealer`, success or a problem at the row's path and never
silence. The saved icon is derived data (`FrameCx::program_icon`,
every bound program by name key, rebuilt at commit) and leads
the program wherever it is named: its list row, palette jumps,
the window picker's rows (each window's own OS icon), reference
pickers, the fields that name a program or reach into one, the
action tree's rows (the first program an action references, or
a Focus Window's bound program, before its pills) and the macro
list's tag group headers (the programs whose name or tags are
that group).
The macro list groups by tag path (one row per tag, nested
headers, trailing Untagged with the macros that do not load,
whose only command is Delete through the door by name), the
macro's meta edits in the centre over its own draft, and
Alt+Arrow moves an action beside its sibling. The Add Action
picker inserts a blank of any type at the selected place as one
commit and selects it. Commit 6 has landed: `page-shell` (the
command palette, Ctrl/Cmd+K or the toolbar button — commands
always, macro and program-entity jumps with a query, A–Z with
no ranking, mutating commands out while a macro runs; shell
shortcuts — undo/redo, Add Action, Delete on the selection —
under `surfaces.md`'s gate; the hotkey chooser over a fired
chord's group, a lone fire launching directly; the Logs window,
a Window surface from the action form's Logs button, sections
collapsed but Start and the latest, finds pinned here with
their desktop outline painting with `next-overlay`'s marks
surface; the run Prompt surface over one shared prompt service,
every question kind's picker over the launch snapshot, Cancel
stopping the run; Settings → Permissions — probe rows from
`sqyre-next-adapters` over the kept probe, refreshed off the UI
thread through Jobs, only-needed filtering, revoke marking the
portal rows needed again before the re-probe; and startup
pruning of old trash in `SqyreApp::load`, a failure a root
problem and a log line, never a refused start). A later fix:
leaving a page closes every surface of the page it leaves —
palette, chooser, Add Action, a waiting delete confirm and row
menus included, not only Logs (`surfaces.md`). Commit 8a has
landed: the Android shell's Rust half — `ShellEvents` in
`sqyre-next-app/src/android/` (stop, continue, overlay-run and
document-pick slots as app-owned values, handed once to
`sqyre-next-adapters::install_shell_handlers` and its
`DocumentPicks` handle over the kept `sqyre-android`), the Android
kit snapshot (one `RunKit` over a library snapshot) rebuilt only
through `ShellEvents` on commits and settled settings changes —
a generation counter proves no frame rebuilds it — an overlay tap
launching through the kit on a job the next frame adopts as the
running run, and `android_main` plus the cdylib crate-type the
`next` flavor loads. The overlay hosts stay `next-overlay`'s, and
no slot exists for them. Commit 8b has landed: the Kotlin shell
builds a `next` flavor (`com.sqyre.next`, the desktop binary's
app id) loading `libsqyre_next_app.so` — its own manifest
`lib_name`, its `BuildConfig.NATIVE_LIB`, and its own `jniLibs`
source set, so neither flavor packages the other's library and
the default flavor is untouched — through
`ANDROID_FLAVOR=next make android`. With 8a/8b, `next-app` is
complete. A later fix: the one `RunServices` builder gives an unset
detection interval the platform's own pause — 500 ms on Android,
100 ms elsewhere (`waiting-actions.md`). Unknown-variable warnings
now sync into `Problems` on the selected macro's fields (draft
first, then the saved tree), shown by the walk's field marks and
never blocking a save (`fields.md`). Log thumbnails and find rows
share the fitted-image hover tooltip (marks, the hovered find on
top, its screen rect in words); hover-enlarge and the desktop
hover outline remain later (`action-logs.md`). The key
recorder prompt records chords back to their origin forms
with hotkeys suspended until release
(`recording-input.md`). Screen picks arm from coord and
color fields, writing Temporary points and areas (a color
sampled at the spot). With its setting on, the window hides
while a capture is armed and shows again when it finishes.

1. **The app's side of the intents.** Derived data is computed when a
   commit or an `Edited` changes its source, and cached; no frame clones
   the library. A draft is dirty when its wire bytes differ from its
   base's, so a case-only rename counts. Settings save after each applied
   intent batch when they differ from their last save (a gesture is a
   settled point), so commit-made and form-made changes save alike.
2. **Commands.** `Command` (`New`, `Duplicate`, `Rename`, `Delete`,
   `Move`, `Save`, `Revert`, `Undo`, `Redo`) dispatched from
   `Intent::Run`. Forms edit a `Draft<T>`; Save is one `Update` commit; a
   draft whose target changed is rebased or shown stale.
3. **Pages**, one per commit with its commands, each with its audit
   scene screenshots (the new scene list, `next-ui` decision 5):
   `page-root` (`Sqyre`, `Page`, placement);
   `page-macros` (list, meta, tree and action form one action family
   per commit — the first family lands in the vertical slice —
   variables, builders, recorder);
   `page-settings` (whose right panel shows the advanced settings
   for the basic ones, owner, 2026-12-14); `page-data` (the Data Editor);
   `page-shell` (toolbars, status, palette, logs, run prompt,
   permissions, startup, which calls `sqyre_next_persist::prune_trash`).
4. **Run.** Both launch sites call the one `launch_named` onto
   `RunKit::new`/`launch` (toolbar and hotkey alike — one error
   for a macro that cannot run, held by a table test); the
   running mark reads the run's own `running_macro`, independent
   of the list selection, and Stop acts on the run.
5. **Android shell** (`src/android/`). `ShellEvents`, one slot per FFI
   boundary, replaces the shell handlers and `OVERLAY_KIT`; the Android
   kit refreshes through it on change reports and settings changes, never
   per frame. The Kotlin shell builds a `next` flavor (its own app id)
   loading the new library.

**Enforced by** `cargo deny` wrappers on the egui crates; `trybuild`; an
enablement table test; a test that frames without a commit compute no
derived data and clone no library; a test that selecting another macro
mid-run keeps the running mark; a test that no frame without a change
rebuilds the Android kit; the audit baseline empty; the accessible-name
walk.

### `next-overlay`
Plan: [`plans/next-overlay.md`](plans/next-overlay.md).

**After** `next-run`, `next-ui`, `next-app` · **Builds**
`sqyre-next-overlay` · **Makes true** I9, I10 (part) · **Fixes** S12,
S15 (overlay depends on all of `sqyre-ui`)

A copy of today's overlay platform modules, then: it takes
`CaptureSession` and `OverlayDetection` by constructor, depends on the
theme and never names a `sqyre-next-ui` type; its running mark reads
the run session. The desktop hosts are consolidated before wiring
(`plans/next-overlay.md` Decision 1); `make overlay-sandbox` keeps
building the old crate's sandbox until the switch-over (Decision 2).
Commit 1 has landed: the crate stands with its locks (the layer-edge
row, `cargo deny` wrappers, the `crates/next` clippy repeat,
`#![forbid(unsafe_code)]`, `sandbox`/`test-support` features, the
manifest architecture test, per-file coverage floors) and the
OS-neutral host logic copied headless from `sqyre-overlay` at
`f40e66e1` — `host_common`/`host_core`/`host_press`, the hub fan,
dismiss and layout, `os_popup`, `popup_menu`, `context_menu`,
`chooser_hit`, `pending_wake`, `focus_gate`, `button_visibility`,
`raster` and the outline geometry, with the gate poller's scheduling
helpers only — mechanically onto the new domain, ports and diag
(`WindowBinding::matches` the one window rule, internal hub spec
tokens beside the domain's hub name, monitors and bindings as
values); the copied suites pass. Commit 2 landed after it: the
platform hosts copied from the same commit (`linux/x11`, Wayland
layer-shell with the X11 fallback, `win.rs`, `host_handle`, plus
`fps_diag` the loops sample through), reaching the kept crates
only through `sqyre-next-adapters`' host seam (the capture-omit
hook the plan names, and its sibling reads — display/window and
layer-shell types, button polls, cursors, monitors, session
facts — each re-owned behind constructor values in commit 3 and
deleted there where a port replaces it); the root drops
`#![forbid(unsafe_code)]` into the architecture suite's named FFI
set (X11/Wayland/Win32, every block `// SAFETY:`-kept). The hosts
paint and answer exactly as copied, driven only by tests until
commit 9 wires the app.

The consolidation inventory 2a–2c (Decision 1) ran next and produced
no commits: Phases D–H already match their rules in the copy (they
landed in the old tree on 2026-12-08, commits `52ae4100`,
`15422f35`, `5c43d433`, `64ec09df`, `a6338878`, before the copy
source `f40e66e1`), proven by the copied suites —
`satellites_listed_before_the_hub_follow_its_new_position`,
`a_click_fires_on_release_over_the_same_button_only`,
`the_press_decides_stop_busy_or_fire`,
`opening_the_fan_arms_outside_dismiss_and_closing_disarms_it`,
`a_tip_goes_on_the_monitor_under_the_button_centre`,
`layered_update_repaints_every_paint_change` and the `popup_menu`
tests — with every host calling the one `reconcile_specs`,
`press_button`/`release_button`, `layout_tip` and `PopupMenu`
(backend notes kept: X11 unmaps/restacks nothing on press and takes
the click-through release from the poll, Windows captures on every
press, Wayland arms dismiss on fan-open like the others). The
consolidation doc's step-17 live check stays owed at the parity
gate. Commit 3 landed after it: `MacroOverlay::new` takes ports
values by constructor (capture session, monitor layout, window
focuser, the run-session mark slot, stop-raiser and wake closures —
no egui type in the public API, and the crate's direct `egui`
dependency is gone with the last `egui::Context` use), owns the one
`SpanCounter` (the adapters omit-hook surface is deleted with it),
and `sync` takes the app-resolved `OverlaySnapshot` while clicks
drain as typed `OverlayClick` values; the press decision and the
running mark are cited from `overlay-buttons.md`, and the
architecture test gains its source half (no renderer path in this
crate's sources). Commit 4 landed after it: faces paint from the
theme and the stored button values — every channel converts through
`sqyre_next_theme::Color` (no `#rrggbb` parse of the overlay's own),
the tip/menu chrome colours are `Palette::overlay` fields and the
popup sizes one `OverlayMetrics` value (contrast tests cover the
tip and every chip state), and the brand-S geometry has one owner
in `sqyre-next-theme::brand_s`, consumed by the egui spinner and
the CPU rasterizer alike (both copies deleted). Commit 5 landed
after it: the visibility gate searches through the one template
search on the ports, simplified (Decision 4) — interval polls only
while no run holds the session and the button's program owns the
current window, `FrameToken` reuse, immediate found/not-found, the
found-map cleared on pause; the copied anti-stuck/stale machinery
does not carry over (a stated behaviour change from the shipped
app: portal-HUD flicker behaviour differs). Commit 6 landed after
it: marks, click flash, and the recording grab are this crate's
hosts over an adapters seam (Decision 5) —
`SelectionOutline`/`PointMarkerOverlay` policy over a `MarkSurface`
pool (the pool windows stay the kept capture crate's), the
click-flash worker as the `SharedClickFx` listener, and
`RecordingOverlay` driven by the bridges' `ScreenClick`/`Recording`
values with the grab/input-cover policy copied and the coords-HUD
placement as pure policy for the app to paint; the Logs window's
pinned find now has its desktop outline host. Commit 7 landed
after it: the Quick Access Hub seeds through the library door —
persist's one narrow seam (`default_quick_access_hub_button` +
repair behind `Writer::ensure_quick_access_hub`, bypassing only
the named-after-a-macro check for the reserved hub name) closes
the blocker `sqyre-next-app`'s `seed.rs` recorded, with a negative
test that ordinary creation still refuses macro-less names. Commit 8
landed after it: the Android hybrid (Decision 3) — this crate owns
the Android host logic (the copied reconcile/visibility rules on
ports matching and the run-session reader), window calls go through
a new adapters surface over `sqyre-android`, and taps/moves/context
arrive as constructor closures wired to real `ShellEvents` methods
(move/context added there as drained values, with tests). Commit 9
landed after it: the app drives the overlay from one snapshot —
`SqyreApp` builds the façade once at startup from the same values
the services are built from, hands its one `SpanCounter` to both
service builders (the per-build no-op counters are gone), rebuilds
the snapshot on commit/settings settle only, and drains clicks to
the one launch path (`Launch::Overlay`), moves to one undo-step
commit, and context picks to a disable commit or Settings →
Overlay, clearing buttons and snapping the fan shut while capture
is armed. With that, `next-overlay` is complete; the parity
gate's live checks (X11/Wayland/Windows/Android by hand, marks
surface and 24-bit faces included) stay owed at the switch-over.

**Enforced by** the `cargo deny` rows for overlay; `architecture.rs`
(the app suite's layer edges over every new crate, this crate's
manifest and source tests).

### `next-maps`
**After** `next-model` · **Fixes** S37 (maps organized by history)

The maps are rewritten as the spec the new tree is built to, before
`next-ui` (owner, 2026-12-12):

1. **Citations into the new tree only.** `map_citations.rs` moves to
   `sqyre-next-app` and resolves `Test:` citations under `crates/next/`
   only. Old-tree citations go. An example left with no new-tree test
   becomes a rule, and gets its example back when its milestone adds the
   test.
2. **Rules follow from types.** A behaviour that holds for every field,
   action type, entity kind or list because the UI is built from types
   (ranges, unused fields, saved values, pills and labels, one widget per
   kind, name sort, filtering) is one general rule backed by one table test
   over all of them, not an example per surface.
3. **egui's behaviour is not restated.** What a surface's egui container
   does (dismissal, layer order, modal blocking, sizing, scrolling) has no
   rule; a map states only what Sqyre decides.
4. **The approved cuts** leave the maps: pinned and draggable view tips,
   the floating edit tip, picker takeover, side-panel clamps and slots,
   custom sizing, the action-log card grid, var-ref overlays, the list,
   section and Data Editor extras, Image Search target blocks (a tinted
   list instead) and the Variables height balancing; the palette ranks
   nothing (owner, 2026-12-12).
5. **Two tiers.** General maps: surfaces (dismissal, keys, prompts,
   sizing and accessible names), layout and theme (spacing and sections),
   lists, fields (var-ref fields and the field rules), entities. Screen
   maps: shell, action tree, Data Editor, settings, recording, action
   logs. The runtime maps keep their shape. `crates/AGENTS.md`,
   `docs/DEVELOPING.md` and the UI skills point at the new maps.

Pile-1 ballot (owner): the surfaces rules on pickers not being surfaces, only
the top surface taking keys, and non-confirm close as Cancel, and the lists
rules on row menus, filter matching, path groups and the trailing groupless
group, are accepted with examples citing their existing new-tree tests; the
lists rule that name order is saved per list is removed (only the macro and
item sorts persist today).
Pile-1 ballot continued (owner): the fields rules on choice values not
loading, check naming, required-empty verbs, omitted-only-at-default saving
and empty outputs writing nothing are accepted with examples; the fields
rules on one editor per kind, bounded ranges and unused fields are removed,
and the two links that pointed at the removed unused-fields section now
point at the fields map.
Pile-1 ballot continued (owner): the shell rules on the three panels, the
Macros views, the Data Editor and Settings layouts, the AI import refusal
and imports as new macros, and the action-tree rules on Navigate placement
and the Run Macro gate, are accepted with examples; the shell loading rules
and the broken-macro builder-opening rule, and the action-tree Disable,
inheritance and moving rules, are removed.
Pile-1 ballot continued (owner): the Data Editor rules on disabled atlas
members, mask shape fields left unused and first-free-macro overlay buttons,
and the Settings searchable rule, are accepted with examples; the mask-image
rule, the unusable-values rule and the two panic-key loading rules are
removed.
Pile-1 ballot concluded (owner): the recording macro-action and
screen-click rules, the action-logs one-list rule and the entities
reserved-rename rule are removed; their existing examples (the grab pick)
stand as written.
Pile-1 ballot concluded (owner): every runtime rule put to the ballot is
accepted with examples citing its existing new-tree tests — the overlay
pressing, context-menu, hub-fan, placement and tooltip rules, the waiting
Wait-mode, blank-Wait and variable-expansion rules, the search-detection
wait-choice rule and the playback press rule. The two links to a
non-existent action-tree unused-fields anchor now point at the map.
Pile-2 tests (owner-approved, test-only): the surfaces Esc last step,
shortcut gating behind a focused field, palette and `/` search focus, and
the accessible-name rules; layout's collapsed Advanced group (exercised on
a fixture type, as no shipped action field is advanced today); and lists'
grouped reversal, own-order runtime variables and empty states, each gain
a headless test and its Example in the same commit.
Pile-2 tests continued (test-only): shell toolbar tab order and status
line, page-switch closing Logs with settings saving on other pages, the AI
tab click, built-in row format and palette entity jumps; action-tree's
exhaustive has-Else set, exclude-never-drops-a-picked-item and the missing
Wait/Move `ignores()` rows, each gain a headless test and its Example.
Pile-2 tests continued (test-only): the Data Editor atlas add-list set
including 1×1 areas, Edit-opening-its-tab, draft-only member removal,
right-drag/right-click cell subtraction and shrink-drag recompute on the
cell canvas, taken-macro overlay picks and hub disabling; and Settings
save-failure reporting, pre-rewrite keys taking defaults, the panic-key
row error and the permissions default, each gain a headless test and its
Example.
Pile-2 tests continued (test-only): recording arm snapping the hub fan
shut with the empty-snapshot button clear, the Logs window's
Start/latest-open sections and image-click zoom, and duplicating a
multi-resolution point, each gain a headless test and its Example.
Pile-2 tests concluded (test-only): a Prompt answering all four picker
kinds with Confirm gated on non-empty answers, and opening OS input
without an X server failing only at the first key press, each gain a
headless test and its Example.
Pile-3 ballot (owner): the surfaces shortcut gate exempts the palette
toggle from its text-focus half (a prompt, the chooser or a recorder
still blocks it); `surfaces.md` is amended to match, with the focus
test pinning both halves.
Pile-3 ballot concluded (owner): the dead pass-through flag is
dropped everywhere (domain fields, the `ContinueWaiter` port, the
bridges, the executor, the maps) — the hooks are passive, so
continue keys always reach the focused app, as they always did;
`waiting-actions.md` and `action-tree.md` are amended to match.
Parity-gate audit (owner-requested, 2026-12-15): every rule re-read
against its examples. Four pile-2-style commits landed (surfaces,
layout and lists; shell and action-tree; data editor, entities and
settings; recording, waiting and runtime) — examples citing tests
that already proved their rules, new headless tests for
implemented-but-untested clauses, and one implementation (a filter
opens collapsed groups). Gate 1's remaining blockers are recorded
under Parity gate above.

**Deletes** the superseded maps. **Enforced by** `map_citations.rs` over
`crates/next/` (parity gate 1).

## After the switch-over

The kept crates, reshaped in place, one commit each:

- **Capture:** a `pub mod desktop` façade with `linux` private (S14);
  Windows Focus Window goes through `WindowBinding` and the per-OS
  matching goes (S7, `make windows`); the `cargo deny` row for capture.
- **Hotkeys:** takes the session kind from its caller, and
  `LinuxSessionInfo::detect` is the only session-env reader (S22); the pure
  bridges now in `sqyre-bridges` go (S13); `hooks` becomes
  `cfg(not(target_os = "android"))`.
- **Input:** `PROCESS_INPUT` goes; the `HeldInputs` it implements since
  the switch-over holds the state (S12).
- **Vision:** its primitives `pub(crate)`, `ImageBuf` from ports; the
  `cargo deny` row "only vision depends on match" (I8).
- **Android JNI:** one table in `sqyre-android`; `build.rs` writes the
  Kotlin `external fun`s (or a test compares them); codes that cross into
  Kotlin are `#[repr(i32)]` with `const _: () = assert!(Kind::X as i32 ==
  3)` per value (S27).
- **Every kept crate:** env reads through its env module, under the clippy
  ban; error causes kept (I12, S19), and with the last one the
  diff-quality `map_err(… to_string())` flag goes; WASM cfgs, alias
  wrappers and re-exports go (S24–S26); `portal-capture` off Linux is a
  `compile_error!` in `sqyre-capture/src/lib.rs` (S28).
