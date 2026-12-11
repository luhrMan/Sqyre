# Architecture: as it is, and the target

This is the reference the plans point to. Part 1 describes the code on
`refactor/sqyre-ui` as of 2026-12-10. Part 2 is the target. Part 3 lists the
invariants that make the target one cohesive design; each plan names the
invariants it establishes.

## Part 1 — As it is

### Crates by layer

About 180k lines of Rust in 17 crates, plus about 1.3k lines of Kotlin in
`android/`.

| Layer | Crate | Lines | Holds |
|-------|-------|-------|-------|
| Model | `sqyre-domain` | 12k | Macros, actions, the action field table (`action_fields!`; plan 11 replaces it with `#[derive(Fields)]`), variables, keys, expressions, entity kinds and names, reference walk. Leaf crate. |
| Contracts | `sqyre-ports` | 3k | OS-facing traits (`ScreenCapturer`, `AutomationBackend`, `WindowFocuser`, `MonitorLayout`, `WindowDirectory`, `MacroLookup`, `IconStore`, `OcrEngine`), shared errors, geometry, diag façade, action log, highlights, and global hook registries. |
| Format | `sqyre-validate` | 1.7k | Names, field values, actions, macros. |
| Format | `sqyre-serialize` | 2.2k | Macro and action YAML codecs, `wire_check`, YAML safety guard. Calls validate. |
| Store | `sqyre-persist` | 11.7k | `db.yaml` (`Database`), the program catalog (`ProgramCatalog`, hand-parsed YAML), `Library` + `EntityOp` + `commit`, settings, paths, backup/import, icon file cache. |
| Engine | `sqyre-match` | 3.1k | Template correlation, blur, peaks. |
| Engine | `sqyre-vision` | 2.9k | Template files, scale, masks, OCR engine, search cache (global). |
| Engine | `sqyre-executor` | 10.7k | Runs a macro against `ExecDeps`: actions, search (image / pixel / OCR), navigation, sub-macros. |
| Platform | `sqyre-capture` | 19.4k | Screen frames (X11, Wayland portal + PipeWire, Win32, Android), XTest and portal EIS input providers, window list and focus, process icons, monitor layout, desktop marks, selection grab, click flash, layer-shell primitives, X display ownership. |
| Platform | `sqyre-input` | 1.6k | `AutomationBackend` per OS over capture's input providers. |
| Platform | `sqyre-hotkeys` | 4.1k | Global hooks (X11 RECORD, evdev, Win32, portal shortcuts) **and** pure bridges between the hook thread and the UI (chords, macro record, screen click, continue key, stop flag). |
| Platform | `sqyre-android` | 2.5k | The only JNI crate: frames, picks, insets, overlay input, handlers. |
| Shell | `sqyre-ui` | 70.3k | Every egui panel, the `Host` trait the shell implements, theme and brand, icons, the Data Editor, macro page, tree, settings, pickers, previews. |
| Shell | `sqyre-overlay` | 15.3k | Floating macro buttons and hub (X11, Wayland layer shell, Win32, Android), recording overlay, visibility gate polling. |
| Shell | `sqyre-app` | 16.3k | `SqyreApp`: wiring, frame loop, edit and run commands, native `Host`, tray, sound, update, permissions, Android glue. |
| Tool | `sqyre-update` | 1.2k | Release check, signed download, apply, restart. |
| Tool | `sqyre-probe` | 2.2k | Capability probe binary and permission rows. |

### Dependency graph (internal crates only)

```text
app ─┬─ ui ─────────┬─ persist ─┬─ serialize ─ validate ─┐
     │              │           └─ ports ───────────────────┤
     │              ├─ hotkeys ─[feature hooks]─ capture    │
     │              └─ validate, serialize, ports, domain   │
     ├─ overlay ─┬─ ui, persist, ports, domain              │
     │           └─[runtime] capture, hotkeys               ├─ domain
     ├─ executor ─┬─ vision ─ match ────────────────────────┤
     │            ├─ hotkeys   (two pure functions only)    │
     │            └─ ports ─────────────────────────────────┤
     ├─ capture ─ ports (+ android on Android)              │
     ├─ input ─ ports (+ android)                           │
     ├─ update ─ ports ; probe ─ capture, hotkeys, ports    │
     └─ android ─ domain ───────────────────────────────────┘
```

No cycles. Domain and ports never point up. The edges that do not match the
layer table: `executor → hotkeys`, `ui → hotkeys → capture`,
`overlay → ui`, and `hotkeys / overlay → capture::linux::*` internals.

### Who owns which state

| State | Owner today | Also held or derived in |
|-------|-------------|-------------------------|
| Macros (working copy) | `Library.macros` (persist) | `Database.macros` (synced at save); `SnapshotMacros` per run; Android `OVERLAY_KIT` (cloned every frame) |
| Program catalog | `Library.catalog` | `Database.programs` as raw YAML plus a `RefCell` parse cache |
| Broken macro entries | `Library.broken` | `Database.broken` |
| Broken program entries | nobody (parse failure → empty catalog) | — |
| Selected macro | `Workspace.selected_macro: usize` | `settings.runtime.last_selected_macro` (by name) |
| Running macro | `MacroOverlay::running_macro_slot` | overlay sync reads the selection instead |
| Undo history | `TreeState.histories`, keyed by macro name | snapshots include the macro name |
| Settings | `SettingsUi` (`UserSettings`) | run limits copied into `RunKit`; executor constants |
| Hotkey tag filters | `Workspace.hotkey_tag_filters` | `DataEditorCtx` borrows them; only the Data Editor's commit passes them as a live holder |
| Capture session | globals in `sqyre-capture` | read through `CaptureStatusHooks` closures in ports |
| Native services for UI | `ui::host::HOST` (`OnceLock`) | — |
| Image caches | vision search cache (global), persist icon fs cache (global), `IconCache`, `PreviewTooltipCache` | invalidated by `ChangeObserver` except for files the UI writes itself |

### The main flows

**Load.** `app/load.rs` reads `db.yaml` into `Database`, parses the catalog
(`program_catalog().unwrap_or_default()`), builds `Library`, seeds General.
Settings → Data → reload/import/move does the same in `ui/settings/data.rs`,
written separately.

**Change (CRUD).** CRUD controls sit in about a dozen places (S30). A view builds `EntityOp`s and calls `Library::commit`
through `Workspace::commit` (app) or `DataEditor::commit` (ui). Commit clones
the library, applies the ops, follows references, stages file moves, calls
`save` (`Database::save_working_copy` → whole `db.yaml`), and returns a
`ChangeReport`. Views implement `ChangeObserver`. Exceptions: macro body edits
in place (`macros_mut`), undo (which also restores name and meta), runtime
catalog edits (`library/runtime.rs`), and UI file writes (process icons,
screen caps).

**Run.** A list button, toolbar, hotkey, chooser, overlay button or Android
overlay tap ends in `MacroLaunch::start` (`app/run/mod.rs`), which builds
`ExecDeps` from a `RunKit` and calls `execute_macro_with` on a worker thread.
Validation happens before launch at two call sites; Run Macro inside the
executor looks the target up exactly and runs it unvalidated.

**Detect.** Executor Image Search, Match Check (`app/native/match_engine.rs`
via `ui::host::MatchEngine`) and the overlay gate (`app/overlay/gate_match.rs`)
each compose blur → scale → prepare → match → peaks from `sqyre-match` and
`sqyre-vision`.

**UI ↔ OS.** The UI never imports capture. It calls `ui::host::get()` for
windows, previews, monitors, capture, file picks, sounds and match checks;
`sqyre-app` installs the implementation once. Capture status reaches the UI
and probe through `CaptureStatusHooks` closures registered by capture.

### Global state inventory

Counted with `static`, `OnceLock`, `LazyLock` and `thread_local!` outside
tests: capture 54, overlay 19, hotkeys 16, android 14, app 13, ui 13, ports
10, vision 9, persist 7, match 6, input 3, domain 1. Most are OS handles and
caches that must be process-wide. The ones that carry **wiring**, and so hide
dependencies, are listed in S12 and handled by plan 05.

### Tests and checks

- 324 source files with `#[cfg(test)]`, 22 integration test files.
- Coverage floors (`scripts/coverage-floors.json`) on domain, serialize,
  validate, persist, executor and some modules; none on `sqyre-ui` or
  `sqyre-app` logic.
- Example Maps (`docs/examples/`) are the behavior source of truth, enforced
  by `crates/sqyre-app/tests/map_citations.rs`.
- CI (`.github/workflows/main.yml`): fmt, clippy, deny, machete, doctest,
  smoke, coverage on Linux; `make android-check` (editor-only and runtime
  feature sets); Windows build. Triggers: push to `main`, PRs into `main`,
  nightly, manual.

## Part 2 — Target

The target keeps the crate list almost as it is. The earlier decision in
`structural-duplication.md` (no new crate just to hold window primitives)
still stands. Plans 06 and 11 add three crates, all decided by the owner on
2026-12-10: `sqyre-bridges` and `sqyre-theme` (plan 06), and
`sqyre-fields-derive` (plan 11), the proc macro that derives each type's
field spec; it sits below domain and depends only on `syn`, `quote` and
`proc-macro2`.

```text
app (root tree, view state, intent dispatcher, builds Services; no UI code)
 ├─ ui (the renderer; the only egui crate) ─ theme (the look as data) ─┐
 ├─ persist ─ serialize ─ validate ────────────────────────────────────┤
 ├─ bridges (pure hook↔UI state)                                       │
 ├─ overlay ─ theme (no ui), persist, ports                            ├─ domain
 ├─ executor ─ vision ─ match ─────────────────────────────────────────┤
 │            └─ ports, bridges                                        │
 ├─ capture ─ ports (platform; no `pub mod linux`)                     │
 ├─ input ─ ports ; hotkeys (OS hooks) ─ bridges, capture
 └─ update, probe, android
domain ─ fields-derive (proc macro: `#[derive(Fields)]`)
```

What changes:

1. **One store, one CRUD surface.** `Library` is the only in-memory model;
   `Database` becomes the load/save codec behind it. Load and reload are one
   function. Every change, including action-tree edits, variables, macro
   meta, YAML Apply, undo and entity files, goes through `commit` (runtime
   catalog edits go through a named API that cannot create, rename or
   delete entities outside the macro recorder's temporary program).
   Broken program entries are kept like broken macros. Each CRUD operation
   has one home (Create in list search rows, Update in each panel's
   floating panel or the action edit tip's header, Delete / Duplicate / Rename in row menus, Undo / Redo
   beside the right panel toggle), and one library-wide history undoes any
   change except a delete that removes files, which says so and clears the
   history.
2. **One run door.** `RunRequest` → validated `RunnableMacro` (in
   `sqyre-validate`; ports depends on validate so `MacroLookup` returns it) → executor with
   `RunOptions` + `Services`. Nested runs use the same gate. The running macro
   has one owner.
3. **One identity rule per question.** Every user name (macro, variable,
   program, entity) compares through one domain key; windows match through
   one function in ports; the session kind is detected once.
4. **One detection pipeline.** `sqyre_vision::search` serves runs, Match
   Check and the overlay gate.
5. **Services passed down.** `sqyre-app` builds one `Services` value and
   hands it to the UI, executor and overlay. Every error and warning is a
   `Problem` shown as an icon with a tooltip where it belongs (I17). Globals keep OS handles,
   caches and one slot per FFI boundary (a type of that crate's own; `Services`
   never goes below `sqyre-ui`), not wiring.
6. **Crate edges match the layers.** Pure bridges leave `sqyre-hotkeys`;
   overlay stops depending on all of `sqyre-ui`; capture's public surface is
   explicit.
7. **One wire style.** Program entities are domain types with typed serde and
   a `wire_check`, like macros.
8. **Forms are generated.** Every form (action edit tip, Settings groups,
   Data Editor forms, macro meta, variable editor) is one walk over its
   value's field spec: one widget per field kind, placement and modes from
   the spec. Every growable list is one `layout::List` with a search
   row holding its Add. Raw egui layout and bare labels live only in `layout/` and
   `widgets/`, every pad, gap, margin and fixed size is a step of the theme's
   spacing or size scale, and the geometry audit has no accepted findings.
9. **Structure is checked, at compile time first.** Types and visibility make
   most violations unwritable; `cargo deny` rules reject forbidden crate
   edges; clippy bans raw egui and other unwrapped calls; tests cover only
   the rest (global wiring statics, round-trips, layout geometry).
10. **UI from types.** The whole UI is one recursion over the app's root
   value: each node's type picks its widget from a closed set, its depth
   picks its panel, its path is its identity, and every interaction is an
   intent the app's dispatcher applies. Every window, tip, popup, menu,
   picker, prompt, recorder and floating panel is a `Surface` of one kind.
   The Example Maps have one general map per building block, each with
   one owning type.
11. **One look, one renderer.** Every colour, stroke and corner comes from
   the theme, all text from text roles, and every self-painted widget from
   one constructor. `sqyre-theme` is the look as data; `sqyre-ui` is the
   renderer and the only crate besides the overlay that depends on egui;
   `sqyre-app` has no UI code, so it cannot build UI any other way.

## Part 3 — Invariants

Each plan names the invariants it makes true. A later change that breaks one
needs a plan of its own.

Each invariant is enforced by the strongest mechanism that can express it, in
this order (README decision "How invariants are enforced"):

1. **Type or visibility**: the wrong code does not compile.
2. **`cargo deny` crate rules** (`[bans] deny` with `wrappers`, which apply
   to workspace crates; checked by `make check`): the wrong crate edge fails.
3. **Clippy bans** (`disallowed-methods` / `-types` / `-macros`), with the
   inner `#[expect]` only in the one wrapper module a rule names.
4. **Tests** (headless), only for what the first three cannot say.

The **Enforced by** column names the mechanism; the plan step that lands it
says how.

| ID | Invariant | Plans | Enforced by |
|----|-----------|-------|-------------|
| I1 | Every CRUD change goes through `Library::commit`: macros (meta and body: actions, variables), programs and all their entities, entity files. Nothing edits the library in place. | 01, 10 | Type: `Library::commit` is `pub(crate)` in persist; only `LibraryHandle` (persist) calls it; `macros_mut` deleted |
| I2 | What is on disk after a save is never less than what was loaded, unless an op deleted it. Unreadable entries survive a save unchanged. | 01, 07 | Test: load → save round-trips, including broken entries |
| I3 | There is one way to load, one way to commit and one way to report a save failure. | 01, 05 | Type: `Database` is `pub(crate)`; `Library::load` is the only constructor; save failures go only through `LibraryHandle` |
| I4 | A macro runs only through one gate that validates it, whether it starts from the UI, a hotkey, an overlay, Android, or Run Macro. | 02 | Type: `RunnableMacro` (validate) has a private field; executor entry points and `MacroLookup::get` take or return it |
| I5 | Each run-time tunable has one definition, one type and one conversion from settings. | 02 | Type: one `RunOptions` in domain; executor and persist constants deleted |
| I6 | Two user names in one scope (macros, a macro's variables, programs, a program's entities of one kind) that differ only by case or Unicode normalization cannot both exist, and every lookup uses the same comparison as uniqueness. | 03 | Type: names private behind `Macro::name`, `EntityName<K>` and `VarName`; `NameKey` built only by `of`; every lookup takes `&NameKey` |
| I7 | "Does this window belong to this program/binding?" has one answer on every OS and every caller. | 03 | Type: `WindowFocuser` requires only `list` and `activate`; matching is one free function in ports |
| I8 | Every caller that asks "is this template on screen?" runs the same code from blur to peaks. | 04 | `cargo deny`: only `sqyre-vision` may depend on `sqyre-match`; vision's primitives `pub(crate)` |
| I9 | Services are values passed down from `sqyre-app`; no crate installs wiring into a global another crate reads. | 05 | Type: `Services` fields are not `Option`; `host::install` deleted. Test: no `static` holding `dyn Fn`/`dyn Trait` outside named FFI entry points |
| I10 | A crate edge exists only where the layer table allows it, and no crate imports another's platform modules. | 06 | `cargo deny` `wrappers` per crate; `sqyre_capture::linux` is `pub(crate)` |
| I11 | Every persisted entity kind has a typed wire format, a schema check, and a round-trip test. | 07 | Type: `#[derive(Fields)]` on every entity type gives the wire-check table. Test: round-trip per kind |
| I12 | Typed error causes are kept (`#[source]`), never flattened to strings across a crate boundary. | 08 | Type: no `String` payload variants in error enums (except reviewed `Message`); diff-quality flags new `map_err(… to_string())` |
| I13 | Every commit is built and tested on Linux, Windows and Android before it merges. | 00, 09 | Process until plan 00's merge (the owner runs CI on the branch and reports failures); then CI on each PR into `main` |
| I14 | Every CRUD operation has one home: Create / Add in the search row of the list it adds to (every growable list has one), Update (Save / Revert) in the floating panel of the panel showing the draft (the action edit tip: its own header), Delete / Duplicate / Rename in row menus, Undo / Redo left of the right panel toggle; each acts on its panel's selection; shortcuts and the palette are aliases on the focused panel; every change is one step in one library-wide undo history, except a delete that removes files, which clears it. | 10 | Visibility: `create_button` needs a `&mut SearchRow`, row items a `&mut RowMenu`, `UpdatePanel` is private to the shell. Test: accessible-name walk as backstop |
| I15 | The whole UI is one recursion over the app's root value: every element is the view of a node, chosen by its type; each field kind has exactly one widget; every widget id is a path; every interaction is an intent applied by the app's dispatcher; nothing outside `widgets/` builds a control. | 11 | Type: one exhaustive `edit` match; leaf controls `pub(in crate::widgets)`; per-type `FieldKey` enums make `help` / `icon` exhaustive matches. Clippy: raw egui controls banned |
| I16 | Forms have no layout code (placement comes from the spec); raw egui layout and bare labels are used only in `layout/` and `widgets/`; every pad, gap, margin and fixed size is a step of the theme's spacing or size scale, and only the theme changes egui's spacing; the geometry audit has no accepted findings. | 11 | Type: `Space` / `Size` constructed only in the theme, `Measured` only in `layout/`, egui sizes taken only as `Points`; tuning numbers have unit types. Clippy: raw layout, raw sizing calls and `Ui::label` banned outside `layout/` and `widgets/`; style setters and `Margin::{same, symmetric}` banned outside `theme/`. Test: geometry audit baseline empty; size scan baseline empty |
| I17 | Every error and warning is one `Problem` shown as an icon with a tooltip where it belongs: on its widget, on every reference to its macro, or on the app-wide status icon. Warnings can be dismissed; errors stay while their cause holds; a new problem pops its tooltip once from its origin; nothing is shown as banner text. | 05, 02 | Type: `StatusBanner`, `StatusLine` and `save_error` deleted; `Problems` is the only report API |
| I18 | Every surface is a `Surface` of one kind, and the kind alone decides how it opens, who gets the keys, what closes it, whether it pins and how it sizes; no module outside `layout::surface` constructs an egui window, area or popup or reads Esc, Enter or shortcut keys from input. | 11 | Type: one exhaustive match per question over `SurfaceKind`; `Keys` given only to the key owner. Clippy: raw window / area / popup constructors, egui's tooltip calls and key-consume calls banned outside `layout::surface`. Test: kind table test; map kind table matches `SurfaceKind` |
| I19 | Every colour, stroke width and corner radius is a theme type only the theme constructs, and the theme alone sets egui's visuals; all text is drawn with a text role and a tint; every self-painted widget is `widgets::drawn` with an accessible role and name. | 11 | Type: `Color`, `Line`, `Radius` private constructors; `Pen` takes only theme types. Clippy until plan 11 Phase 11, then compile errors outside `sqyre-ui`. Test: tint contrast, role table |
| I20 | egui and its add-on crates are dependencies only of `sqyre-ui` and `sqyre-overlay`; `sqyre-theme` is plain data and `sqyre-app` has no UI code. Repaints go through `Repaint` / `Waker`; renderer state is a typed `State` keyed by path. | 11 | `cargo deny` wrappers on the egui crates; type: the app only implements `sqyre_ui::App`; test: no egui type in `sqyre-ui`'s public items (until `public-dependency` is stable) |
