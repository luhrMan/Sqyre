# Plan: `next-library` steps 7 and 8

This plan finishes `next-library` ([`../README.md`](../README.md), section
`next-library`). It is written for an implementer working without the
conversation that made it. Every decision here is the owner's (2026-12-12),
unless it is marked as a question. When something does not fit this plan,
**stop and ask the owner** (root [`AGENTS.md`](../../AGENTS.md): no silent
exceptions, no guessing at consequential choices).

Work only in the new tree, `crates/next/sqyre-next-*`. The old tree
(`crates/sqyre-*`) is frozen: read it as a reference, but never change it and
never depend on it.

## Before you start

Read these files first:

- [`AGENTS.md`](../../AGENTS.md) and [`crates/AGENTS.md`](../../crates/AGENTS.md): errors, logging, clippy and git rules
- `.agents/skills/verify-new-code`, `.agents/skills/testing` and `.agents/skills/example-mapping`
- [`docs/examples/ui/entities.md`](../../docs/examples/ui/entities.md): the Example Map for entities, which is the source of truth for behavior
- the code you build on:
  - `crates/next/sqyre-next-persist/src/op.rs`: `Op`, the sealed `Held` and `Entity` traits, and the erased `Change`, `AnyTarget`, `Created` and `Updated` enums
  - `crates/next/sqyre-next-persist/src/op/place.rs`: `InProgram`, `OfProgram`
  - `crates/next/sqyre-next-persist/src/op/apply.rs`: `Library::preview` and each op's in-memory effect
  - `crates/next/sqyre-next-persist/src/handle.rs`: `LibraryHandle`, `Writer`, `Checked::commit`
  - `crates/next/sqyre-next-persist/src/history.rs`: undo/redo `Step`
  - `crates/next/sqyre-next-domain/src/program_entity.rs`: `KindSpec`, `FileLayout`
  - `crates/next/sqyre-next-domain/src/item_ref.rs`: how a reference names a variant (`Program~Item~Variant`)
- old-tree reference only: `crates/sqyre-persist/src/programs/files.rs`, which moves files today (best effort, warnings only)

## Rules for every commit

- **Gate.** `make fmt && make check && make test` must pass on the tip. Run them through `ctx_execute` and report only the summary.
- **Coverage.** Floors in `scripts/coverage-floors.json` are never lowered. Add a floor for each new file, set to the measured value minus 2 points: `cargo llvm-cov report -p sqyre-next-persist --summary-only`.
- **Git.** Author and committer are the repo owner, with no AI attribution or trailers of any kind. Use the subject style `next-library: <what is now true>`, as in `git log`.
- **Errors.** Use `thiserror` enums, keep the cause with `#[source]`, and never use `String` error payloads.
- **Unwrap.** No `unwrap` or `expect` outside tests, except for a truly unreachable case with a reason written beside it.
- **Logging.** No `println!` and no `tracing`.
- **Tests.**
  - Tests are headless: use `tempfile` folders only, with no display.
  - Unit tests go in `src/<module>/tests.rs`, declared with `#[cfg(test)] mod tests;`.
  - Each behavior rule you add to an Example Map gets an example line that cites its test as `Test: <path>::<fn>`.
- **One idea per commit.** The commits are listed below. Gate each one before the next.

## Owner decisions (do not re-ask)

1. **All or nothing.** A commit carries out its file changes first, then
   saves `db.yaml`. If any file step fails, the finished steps are undone in
   reverse order and nothing changes. If the save fails after the file steps
   succeed, all of them are undone too. Either way the commit returns an
   error that names the path.
2. **Variants are scanned at load.** `LibraryHandle::load` reads each item's
   variant files into the library. Each item holds an
   `Entities<kind::Variant, ()>` with ids, so variant ops are checked like
   any other.
3. **Trash.**
   - Every delete moves its files into `trash/` in the data folder: items,
     variants, masks, search-area images, programs' folders and process
     icons.
   - So does a file an Overwrite replaces.
   - Undo moves them back.
   - Startup prunes trash older than `TRASH_KEEP_DAYS` (30).
   - This **replaces** the map's rule "A deleted item's icons go to the
     program's screen-cap trash", and `FileLayout::trash_on_delete` goes.
4. **Image bytes.** A new variant's image reaches persist as encoded PNG
   bytes inside the op. Persist does not decode images and takes no
   `image` dependency.
5. **A variant's value is create-only.**
   - Split the sealed `Entity` trait into two:
     - `Made`: a value a New makes, with `type Kind`, `type Place` and
       `created`.
     - `Entity: Made`: a value a form edits, adding `updated` and `read`.
   - `Op::create` takes `E: Made` and `Op::update` takes `E: Entity`.
   - `VariantImage` is `Made` only, so `Op::update` on it does not compile.
     Add a trybuild case for that.
   - Replacing a variant's image is New under its name with overwrite. The
     map already says that adding a variant under a taken name asks to
     overwrite that variant's image.
6. **File names.** Every variant, Original included, is
   `images/icons/{program}/{item}~{variant}.png`. There is no
   `{item}.png`. Converting old icon folders is switch-over work: do not
   write a converter. Remove `variant_name_from_path` from
   `sqyre-next-domain/src/scalar.rs`, which maps `Item.png` to `""`, along
   with its test.

## Layout of the data folder

Paths are relative to `DataDir::path()`. Names are the entity names as
spelled.

| What | Path |
|------|------|
| `db.yaml` | `db.yaml` |
| process icon of program P | `images/process/P.png` |
| variant V of item I in program P | `images/icons/P/I~V.png` |
| search-area image S of P | `images/SearchAreas/P/S.png` |
| mask image M of P | `images/masks/P/M.png` |
| trash of one commit | `trash/{unix_secs}-{uuid}/` + the original relative path |

The folder names come from `KindSpec::files` (`FileLayout::folder`), the
single source; hard-code none of them.

## Commits

### 7a. `next-library: an entity's files have one path`

**Domain** (`sqyre-next-domain`):
- Remove `trash_on_delete` from `FileLayout`.
- Remove `variant_name_from_path` and its test.
- Add the variant spec's file layout: icons are the item's files
  (`with_suffixes`), so the variant row reads its folder from `ITEM`. Keep
  one source: add a const fn `EntityKind::files(self) -> Option<&'static
  FileLayout>` that returns the owning item's layout for `Variant`, and use
  it everywhere.
- Update the map: in `entities.md`, change line 71's trash sentence to "A
  deleted entity's files go to the trash, and undo brings them back"
  (decision 3).

**Persist:** new `src/files.rs`, plus `src/files/tests.rs`.
- `pub(crate) fn entity_file(kind: EntityKind, program: &EntityName<kind::Program>, name: &str) -> Option<PathBuf>`
  gives the relative path from the table above, or `None` for a kind with no files.
- `pub(crate) fn variant_file(program, item, variant) -> PathBuf`.
- `pub(crate) fn program_folders(program) -> Vec<PathBuf>` gives each
  per-program folder (icons, SearchAreas, masks).
- `pub(crate) fn process_icon(program) -> PathBuf`.
- Names were already checked by `check_name` (`NameRule::FileName`). Still
  refuse any path component that is `..`, absolute or empty: port
  `is_safe_fs_entity_name` and `confined_join` from
  `crates/sqyre-persist/src/fs_name.rs` as **new code** in this module,
  returning a typed `FileError::Unsafe { name }`.

**Tests:** one table test, every kind × path; and one that `"../x"` is
refused.

### 7b. `next-library: a commit's file steps are carried out all or nothing`

All of this is in `src/files.rs`.

```rust
/// One file change a commit makes. Paths are relative to the data folder.
pub(crate) enum FileStep {
    /// `from` to `to`. `required`: a missing `from` is an error (a variant
    /// is its file); otherwise a missing `from` is skipped (an item may have
    /// no mask image yet).
    Move { from: PathBuf, to: PathBuf, required: bool },
    /// A whole folder (a program's icons) to `to`; skipped when absent.
    MoveFolder { from: PathBuf, to: PathBuf },
    /// New bytes at `to`.
    Write { to: PathBuf, png: Arc<[u8]> },
    /// A copy of `from` (file or folder) at `to`; a missing `from` follows `required`.
    Copy { from: PathBuf, to: PathBuf, required: bool },
    /// `path` (file or folder) into this commit's trash; skipped when absent
    /// unless `required`.
    Trash { path: PathBuf, required: bool },
}

/// A move that was made: what undo reverses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved { pub(crate) from: PathBuf, pub(crate) to: PathBuf }
```

**Carrying out the steps:**
- Signature: `pub(crate) fn carry_out(data: &DataDir, trash: &TrashDir, steps: &[FileStep]) -> Result<Vec<Moved>, FileError>`.
- **Every step becomes moves.**
  - `Write` and `Copy` first write or copy into the commit's trash folder
    (`trash/{stamp}/staged/<to>`), then move into place.
  - `Trash` is a move into `trash/{stamp}/<path>`.
  - So undoing any commit means applying the reversed `Moved` list, swapped,
    in reverse order. There is one inverse rule and no special cases.
- **A move never overwrites.** If `to` exists, the step fails with
  `FileError::Exists`. Preview emits an explicit `Trash` of the destination
  first (Overwrite).
- **Parent folders.** Create the parents of `to` (`create_dir_all`). Empty
  folders left behind are not removed.
- **Case-only renames** (`Bag` → `bag`): on a case-insensitive file system
  `to` "exists" because it is the same file. Detect `from != to` with
  `from.to_lowercase() == to.to_lowercase()` on the path text, and move
  through `"{to}.sqyre-rename"`, which records two `Moved` entries.
- **On failure**, apply the already-recorded moves in reverse (best effort)
  and return the first error.
- **Errors.**
  - `#[derive(Debug, Error)] pub enum FileError`
  - variants:
    - `Io { action: FileAction, path: PathBuf, #[source] source: io::Error }`
    - `Missing { path }`
    - `Exists { path }`
    - `Unsafe { name: String }`
  - `FileAction` is a `Clone + Eq` enum (`Write`, `Copy`, `Move`,
    `CreateFolder`) with a `Display`.
- Add `PersistError::File(#[from] FileError)`.

**Trash:**
- `pub(crate) struct TrashDir(PathBuf)` holds `trash/{unix_secs}-{uuid}`. It
  is made lazily, only when a step needs it.
- Use `uuid` from the workspace (`uuid = { workspace = true }`). Add it to
  persist's `Cargo.toml` and check `make machete` and `cargo deny`.
- Prune: `pub fn prune_trash(data: &DataDir, now: SystemTime) -> Result<usize>`
  removes each `trash/` child whose leading `unix_secs` is more than
  `TRASH_KEEP_DAYS` (30) days before `now`. Children whose name does not
  parse are left alone. It returns how many it removed.
- Export `TRASH_KEEP_DAYS` and `prune_trash`.

**Tests** (all in tempdirs):
- each step kind, and that its `Moved` list reversed restores the folder
  byte for byte (compare a recursive listing plus contents)
- a failing step in the middle (make `to`'s parent a file) leaves the folder
  as it was
- a required move of a missing file fails
- a case-only rename works
- prune keeps a 29-day-old folder, removes a 31-day-old one and ignores
  `notastamp`

### 7c. `next-library: icon variants are entities of their item`

**Domain** (`sqyre-next-domain`): nothing new. `kind::Variant` and its
`kinds!` row already exist.

**Persist library** (`library.rs`):
- Add `pub(crate) variants: BTreeMap<EntityId<kind::Item>, Entities<kind::Variant, ()>>`.
- Add `pub fn variants(&self, item: EntityId<kind::Item>) -> Option<&Entities<kind::Variant, ()>>`.

**Scan:** `pub(crate) fn scan_variants(&mut self, data: &DataDir) -> Result<()>`.
- For each program P and each of its items I, list
  `images/icons/P/` once.
- A file `X~V.png` belongs to I when `NameKey::of(X) == I.key()`. Its
  variant is named `V`, as spelled in the file name.
- Other files are ignored (left on disk, not loaded). A missing folder means
  no variants.
- Two files whose variant keys collide (`Gold` and `gold`, on a
  case-sensitive file system): keep the first in sorted order and ignore the
  rest. **Ask the owner** whether that should instead be a broken entry, and
  record the answer in the map before you commit.
- Call it from `LibraryHandle::load` after `Library::load`. A scan error
  makes the handle read-only, with that error.

**History** (`history.rs`): add `variants: Option<BTreeMap<…>>` to `Step`.
It is the whole map as it was, kept when the map changed; compare by
`(id, name.as_str())` lists. Apply it in `Step::apply` and `inverse_in`, as
the broken lists are.

**Tests:** a scan of a folder holding `Bag~Original.png`, `bag~Gold.png`,
`Other.png` and `Sword~Original.png` for items Bag and Sword gives Bag
{Gold, Original} and Sword {Original}.

### 7d. `next-library: a commit moves, writes and trashes its entities' files`

**Ops for variants** (`op.rs` and `place.rs`):
- `held!` gains `Variant`.
- `AnyTarget::Variant(EntityId<kind::Variant>)`.
- `Library::holds` finds a variant in any item's map.
- Remove the `Held` note "icon variants come with the program files".
- Split `sealed::Entity` into `Made` and `Entity` (decision 5):
  - Existing values implement both. Have the `entity!` macro emit both.
  - Add a `made!` arm for `VariantImage` only.
- New public types:
  - `#[derive(Debug, Clone, PartialEq)] pub struct VariantImage { png: Arc<[u8]> }`,
    with `VariantImage::png(bytes: impl Into<Arc<[u8]>>)` and `bytes(&self) -> &[u8]`.
  - `pub struct InItem { pub item: Target<kind::Item>, pub name: EntityName<kind::Variant>, pub overwrite: bool }`.
- `Created::Variant(InItem, VariantImage)`.
- Trybuild: replace `tests/ops/icon_variants_have_no_ops_yet.rs` with
  `a_variant_image_is_not_a_draft.rs` (`Op::update` on a
  `Draft<VariantImage>`). Bless it with `TRYBUILD=overwrite`, then read the
  `.stderr` and check that the message is the `Entity` on_unimplemented one.

**Preview** (`apply.rs`):
- Add `files: Vec<FileStep>` to `Preview`. Each in-memory effect pushes its
  steps, using the names as they stand at that point, so that later ops in
  the same preview see earlier renames.
- `ChangeReport` gains `pub(crate) files: Vec<FileStep>` and
  `pub fn files(&self) -> impl Iterator<Item = &Path>`, which lists each
  path a commit trashes. A confirm can then say "3 icons go to the trash".
- **Per op:**

  | Op | In memory | File steps |
  |----|-----------|------------|
  | New variant | add the name, or take `Original` when the item has none (map: "an item's first variant is Original") | `Write` its PNG; when the name is taken and `overwrite`, first `Trash { required: true }` the old file (the in-memory variant keeps its id); taken and not `overwrite` → `CommitError::Taken` |
  | Duplicate variant | fresh name with a counter (`fresh`) | `Copy { required: true }` |
  | Rename variant | `Entities::rename`, Original refused (`check_not_fixed`); a taken name follows the existing `Replace` rules | `Trash { required: true }` of a replaced file first, then `Move { required: true }` |
  | Delete variant | refuse Original (fixed); refuse an item's last variant with a new `CommitError::LastVariant(EntityTarget)` (map: "an item's last variant can't be deleted") | `Trash { required: true }` |
  | Rename item | variants keep their ids | `Move { required: true }` for each variant file; an Overwrite trashes the replaced item's files first and drops its variants map |
  | Delete item | drop its variants map | `Trash { required: true }` for each variant file |
  | Duplicate item | new variants map with new ids, same names | `Copy { required: true }` for each |
  | Rename/delete/duplicate mask or search area | | `Move`, `Trash` or `Copy` of its one image (`required: false`) |
  | Rename program | | `MoveFolder` for each per-program folder, plus a `Move` of the process icon (`required: false`); Overwrite trashes the replaced program's folders and icon first |
  | Delete program | drop the variants of its items | `Trash` of each folder and the icon (`required: false`) |
  | Duplicate program | copy variants maps with new ids | `Copy` of each folder and the icon (`required: false`) |
  | Overwrite rename of a program entity onto a taken one, `Replace::Clear` too | | `Trash` of the replaced entity's files before the move |

- Each variant rename and delete also calls
  `self.follow(EntityChange::…(EntityTarget::Variant { item, name }))`, so
  references follow. Item references to variants already follow by key
  (`item_ref.rs`).

**Commit** (`handle.rs`), in this order:
1. Carry out the file steps (`carry_out`), unless `Saves::Never`, in which
   case there is no disk and the steps are skipped.
2. Save `db.yaml`. If that fails, reverse the `Moved` list and return the
   error.
3. Swap the library, follow the live holders, and record the history step
   **with the `Moved` list**.

**Undo and redo** (`history.rs`):
- `Step` gains `moved: Vec<Moved>`. Its inverse is the reversed list,
  swapped.
- `Writer::take_step` carries out the reversed moves before saving, and
  rolls them back if the save fails.
- `inverse_in` returns the step whose `moved` is the forward list again.

**Tests** (in `handle/tests.rs` and `history/tests.rs`, real tempdirs):
- a variant: new, then rename, duplicate and delete; check the files on disk
  after each, and that undo of each puts files and library back (compare a
  folder listing plus contents, and `state()`)
- New onto a taken variant without overwrite is `Taken`; with overwrite the
  old bytes are in the trash and undo restores them
- deleting Original is refused, and so is deleting an item's last variant
- renaming program Game to Quest moves `images/icons/Game` to
  `images/icons/Quest` and the process icon; undo moves them back
- **all or nothing:** make `images/icons/Quest` a *file*, rename Game to
  Quest; the commit fails, nothing moved, `db.yaml` unchanged, library
  unchanged
- a failing `db.yaml` save after the files moved puts the files back (point
  `db.yaml` at a folder: create a folder named `db.yaml`)
- extend the property test in `history/tests.rs` with variant picks (new,
  rename, delete) on a tempdir `Saves::To(data)`. After undoing everything,
  the folder listing and contents equal the start, apart from `trash/`.

**Map:** in `entities.md`, add an example for each rule above, citing its
test: overwrite, last variant, all or nothing, undo restores files.

### 7e. `next-library: a program document is checked like a macro document`

**Serialize** (`sqyre-next-serialize/src/program_codec.rs`):
- add `decode_program_document(yaml: &str) -> Result<(EntityName<kind::Program>, Program)>`
  and `encode_program_document(name, program) -> Result<String>`, mirroring
  `decode_macro_document` and `encode_macro_document` in `macro_codec.rs`:
  `name:` first, the rest is the program entry
- the decoder runs `report_program_yaml_schema` and refuses a document that
  fails it, exactly as the macro decoder does

**Tests:**
- a round-trip
- a document missing `name:` is refused
- a broken program document (a point with `x: notanumber`) is refused with
  the schema report's error
- a duplicate-key document is refused like the macro one

The YAML Builder and the program import screens belong to `next-ui` and
`next-app`. Note in the README step that their tests (a broken program in
import and the builder) are carried there. Do not write UI here.

### 8. `next-library: the library keeps each macro checked`

**Persist library:**
- Add `pub(crate) runnable: BTreeMap<EntityId<kind::Macro>, Result<RunnableMacro, ValidateError>>`.
  `ValidateError` must be `Clone`. If it is not, wrap it in `Arc`, and do
  not change validate's API without asking.
- Fill it at load (`Library::load` and `from_yaml`).
- In `Library::preview`, after all ops, recheck each macro whose `id` is new
  or whose encoding changed. Use the same "saves differently" test as
  `history::changed`; move that helper to a shared `pub(crate)` function so
  there is one.
- `pub fn runnable(&self, id: EntityId<kind::Macro>) -> Option<&Result<RunnableMacro, ValidateError>>`.
- `pub fn unrunnable(&self) -> impl Iterator<Item = (&EntityName<kind::Macro>, &ValidateError)>`,
  so an invalid macro is listed beside the broken entries ("reported like a
  broken entry").

**History:** `Step::apply` rechecks the macros it puts back, or restores
their saved `runnable` entries; pick whichever keeps `Step` simplest.

**Tests:**
- a commit that clears a reference (delete point Close that
  `Farm`'s Move uses) makes `Farm` unrunnable, if validate treats an empty
  required point as invalid. **Check `validate_macro` first.** If an empty
  point is valid, find the rule that makes a cleared reference unrunnable,
  or ask the owner.
- undo makes it runnable again
- a macro loaded invalid is listed in `unrunnable()`

**Map:** in `entities.md` or `shell.md`, add a rule and an example for an
unrunnable macro, citing the tests.

Coverage floor: `runnable` lives in `library.rs`; measure it and add a
floor for the file.

## After each commit

- Update `structure/README.md` step 7 or 8 to say what is now built, in
  the style of steps 4 to 6: what is true, which test or type enforces it,
  what moved to a later milestone.
- Keep the `**Enforced by**` paragraph after step 8 true. Add the new
  trybuild case to it.

## Done

`next-library` is done when steps 7a to 8 are committed, each one gated,
and the README's `next-library` section describes only what exists. Report
to the owner:
- the commits
- the test count from `make test`
- any question you had to ask, and its answer
