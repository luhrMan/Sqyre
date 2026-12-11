# Plan 13: egui behind one crate

Status: planned. Findings: S39, S40. Invariants: I20. Scope: new
`sqyre-kit`; `sqyre-ui` (`layout/`, `widgets/`, `text/`, `icons/`,
`host/wake.rs`, the theme install, and every screen module's signatures),
`sqyre-app` (`shell/`, `app/`, `hotkeys/focused_keys/`, `permissions/`,
`startup/`, `android/`, `overlay/`, `services/tray/`), `Cargo.toml`,
`deny.toml`, `clippy.toml`, `sqyre-app/tests/architecture.rs`. Behavior
maps: a new `live-updates.md`; the crate split itself changes no behavior.

Plans 11 and 12 give every piece of UI one owner: forms, lists, blocks,
spacing, sizes, colours, text, drawn widgets and surfaces. Their rules
hold through types where possible and through clippy bans on raw egui
calls everywhere else. This plan removes egui from the screens' and the
app's dependencies, so a raw egui call there does not compile. The bans
that only guarded screens go away.

## Order with the other plans

- **Phases 1–3 start any time.** Repaint, widget state, textures,
  clipboard and window commands are independent of plans 11 and 12.
- **Phase 4 follows plans 11 and 12 module by module.** A screen module
  moves to `kit::Ui` once plan 11 (Phases 5C, 5D, 6) and plan 12
  (Phase 3) have moved it off raw egui, so the move is only a signature
  change.
- **Phase 5 last.** It needs every module on `kit::Ui`. It runs after plan
  06 step 6, which creates `sqyre-theme`; `sqyre-kit` depends on it.

## Decisions (owner, 2026-12-10)

1. **All UI is enforced by compilation.** egui and its add-on crates
   (`eframe`, `egui-phosphor`, `egui_ltreeview`, `egui_kittest`) are
   dependencies only of `sqyre-kit`, `sqyre-theme` and the overlay. The
   screens (`sqyre-ui`) and the app (`sqyre-app`) see only kit types, so a
   rule about how the UI is built is a compile error there, not a lint or
   a convention.
2. **One repaint API.** Every repaint names its reason (an animation tick,
   a deadline, a queue another thread fills), and the kit always paces it.
   Nothing calls egui's repaint directly.
3. **Widget state is typed.** State a widget keeps between frames is keyed
   by a type that names its value, scoped to the widget. No hand-written
   string ids; nothing persists through egui's memory (preferences go
   through settings, per `settings-preferences.md`).

## Why

### S39: repaint and widget state are picked per call site

- **Repaint.** About 120 repaint calls in 40 files outside `layout/`,
  `widgets/` and `theme/`: 78 plain `request_repaint()` and 42
  `request_repaint_after`. Comments in `toolbar.rs:95` and
  `widgets/spinner.rs:10` record that a plain repaint can be dropped on an
  idle Wayland window and freeze an animation, and `host/wake.rs`'s
  `DrainWaker` exists because one repaint does not drain a queue there.
  Each caller decides again which of the three it needs.
- **Widget state.** 33 temp reads and writes of egui's memory in 11 files
  outside the wrappers, keyed by 146 hand-made `Id::new` calls (75 from
  string literals). `vars/num_or_var.rs` keeps a `bool` under `mode_id`
  and another under `mode_id.with("focus_var")`; the value's type is
  checked only at run time, and two widgets can share a key by accident.
  Three call sites persist through egui's memory instead of settings.
- **Textures.** `load_texture` is called in 10 files; `icons/cache.rs`
  owns most textures, the others load and free their own.

### S40: egui is a dependency of every UI crate

`sqyre-ui` and `sqyre-app` both depend on egui; `sqyre-app` alone has 300
`egui::` uses in 38 files (`shell/`, `app/`, `hotkeys/`, `permissions/`,
`startup/`, `android/`, `overlay/`, `services/tray/`). So every rule
about how the UI is built is a clippy ban (13 today, about 40 after plans
11 and 12), a source scan or a map rule. Each new rule grows the ban list,
an `#[expect]` can lift any ban, and a new egui API is allowed until
someone bans it.

## Design

### The kit (`sqyre-kit`) — I20

```rust
pub struct Ui<'a> { inner: &'a mut egui::Ui }   // no Deref; only kit methods
pub struct Response { … }                       // hovered, clicked, secondary, drag, rect
pub struct Frame<'a> { … }                      // per-frame: surfaces, keys, repaint, clipboard
pub trait App { fn frame(&mut self, frame: &mut Frame); }
pub fn run(options: RunOptions, app: impl App) -> Result<(), RunError>;  // wraps eframe
```

- **What the kit holds.** Today's `layout/` (sections, lists, surfaces,
  shell, scroll), `widgets/` (the form walk, controls, `drawn` and `Pen`,
  the tree over `egui_ltreeview`), `text/`, the icon set, the texture
  store, repaint, widget state, the theme install and the app runner. It
  depends on `sqyre-theme` for the scales, palette and text roles.
- **What screens see.** `Ui`, `Response`, `Frame` and the kit's
  vocabulary: blocks, lists, forms, fields, controls, text, surfaces,
  drawn widgets, icons. Screen functions take `&mut kit::Ui`. A screen
  that needs something new gets a kit method, with its map rule and
  test, the same way a new `layout/` helper does today.
- **What the app sees.** `kit::run` and `kit::App` replace the
  `eframe::App` impl; the shell, permissions panel, startup screens and
  Android screen pick are screens like any other.
- **Tests.** `kit::test::Harness` (feature `test-support`) wraps
  `egui_kittest` and finds widgets by accessible name and role. Screen
  tests use it instead of kittest.
- **The boundary.** Stable Rust cannot mark a dependency private (Cargo's
  `public-dependency` is unstable), so a public kit item could still hand
  out an egui type. One scan in `architecture.rs` fails on `egui`,
  `eframe` or `egui_*` types in the kit's public items. When
  `public-dependency` is stable, the denied `exported_private_dependencies`
  lint replaces the scan.

### Repaint (decision 2)

```rust
pub enum Repaint { Tick(Duration), At(Instant) }
impl Frame<'_> {
    pub fn repaint(&mut self, why: Repaint);
    pub fn waker(&self) -> Waker;   // today's DrainWaker: keeps nudging until its queue drains
}
```

- `Tick` is for animations (spinners, the run glow, blinks): it asks for
  a paced repaint every tick while the animation shows, and stops when it
  no longer does. `At` is for deadlines (a tip timeout, a toast
  expiring). `Waker` is for queues filled by hook and overlay threads.
- No plain repaint exists, so the idle-window freeze is fixed once.
  `DrainWaker` stays in `sqyre-theme` (plan 06), and `Waker` wraps it.

### Widget state (decision 3)

```rust
pub trait State: 'static { type Value: Clone + Default + Send + Sync + 'static; }
impl Ui<'_> {
    pub fn state<S: State>(&mut self) -> StateRef<'_, S::Value>;   // scoped to the current widget
}
```

- A state's key is its type plus the widget's id, so two kinds of state
  cannot collide and a value's type is checked when it compiles.
- Widget ids come from the kit: a widget's own key (a type, or an entity's
  name key), scoped under its parent. No string ids.
- Only temporary state. The three persisted uses move to settings.

### Textures, clipboard, window

- **One texture store.** `icons/cache.rs` becomes the kit's store:
  `Texture` handles loaded by key and freed after they go unused. The
  other nine loaders (screen pick, logs, mask preview, preview capture,
  image view, spinner, match check, programs form, tags) use it.
- **Clipboard.** `Frame::copy(text)`, which never logs what it copies.
- **Window commands.** A typed subset (focus, minimize, title, close)
  instead of raw viewport commands.
- **Cursor.** Only through drawn widgets' roles (plan 11 decision 15);
  the kit has no cursor setter.

## Steps

### Phase 0: behavior first

1. **`live-updates.md`.** New general map for repaint (owning type
   `kit::Repaint`): an animation keeps moving on an idle, unfocused window;
   work queued by a hotkey or an overlay click runs without input to the
   window; an animation stops repainting when it is no longer shown. The
   examples move in from the code comments that state these rules today.
   Plan 12 step 17 lists it with the general maps.

### Phase 1: repaint

2. `Repaint` and `Waker` in `layout/repaint.rs`, with a headless test per
   variant (the requested delay, and stopping when hidden); `live-updates.md`
   cites them.
3. Move every repaint call, one directory per commit; then clippy bans
   `Context::request_repaint*` outside `layout/repaint.rs`.

### Phase 2: widget state and ids

4. `State`, `StateRef` and kit-derived widget ids in `layout/state.rs`.
   `trybuild`: a state read with the wrong value type does not compile.
5. Move the 33 sites, one module per commit; move the three persisted
   uses to settings. Clippy bans egui's memory data access and `Id::new`
   outside `layout/`.

### Phase 3: textures, clipboard, window, tree

6. The texture store in `widgets/texture.rs` from `icons/cache.rs`; move
   the nine other loaders.
7. `copy` and the typed window commands; move the callers.
8. `widgets::tree` over `egui_ltreeview`; the action tree uses only its
   types.

### Phase 4: `kit::Ui` (one module per commit, after plans 11 and 12 moved it)

9. `Ui`, `Response`, `Frame` in `layout/`, without `Deref`. The form walk,
   lists, sections, surfaces, `drawn`, text and controls take `&mut Ui`.
10. Each screen module in `sqyre-ui` takes `&mut Ui`.
11. `sqyre-app`: the shell, permissions panel, startup, Android screen
    pick, focused keys and tray on kit types; the `eframe::App` impl
    becomes `kit::App` and `kit::run`.

### Phase 5: the crate

12. Create `sqyre-kit` and move into it (move-only) `layout/`, `widgets/`,
    `text/`, the icon set and texture store, the theme install, the runner
    and the test harness. `sqyre-ui` and `sqyre-app` depend on it.
13. **Lock.** Remove `egui`, `eframe`, `egui-phosphor`, `egui_ltreeview`
    and `egui_kittest` from `sqyre-ui` and `sqyre-app`, dev-dependencies
    included. Add `deny.toml` `[bans] deny` entries for them with
    `wrappers = ["sqyre-kit", "sqyre-theme", "sqyre-overlay"]`. Delete the
    clippy bans that only guarded screens; keep those that separate kit
    modules (for example `theme/` from `layout/`). Add the boundary scan.
    Update `crates/AGENTS.md`, the `crate-boundaries` skill, the
    `egui-layout-gotchas` and `egui-interaction-testing` skills, and
    `docs/DEVELOPING.md`'s crate list.

## Questions

1. **Approve the new crate `sqyre-kit`?** Decision 1 needs a crate
   boundary: inside one crate, egui stays reachable from every module, so
   only clippy could keep it out. Plan 06 asked the same for
   `sqyre-theme` and `sqyre-bridges`. Blocks Phase 5 only; Phases 1–4 work
   inside `sqyre-ui`.

## Tests

- Repaint: each variant requests a paced repaint and stops when hidden;
  a queue filled off the UI thread drains without input (steps 2, 3).
- State: two widgets with the same state type keep separate values; a
  wrong value type does not compile (`trybuild`, step 4).
- Texture store: a handle unused for its grace period is freed (step 6).
- Boundary: a `trybuild` case shows that a screen calling an egui method
  on `kit::Ui` does not compile; the scan finds no egui type in the kit's
  public items; `cargo deny check bans` rejects egui in `sqyre-ui` or
  `sqyre-app` (step 13).
- Screen tests keep passing through `kit::test::Harness`.

## Risks

- **The signature change is wide.** Every screen function changes its
  `Ui` type. Done after plans 11 and 12 per module, it changes only the
  signature; done before, it would mean rewriting the module twice.
- **The kit's API grows.** What screens did with egui directly becomes
  kit methods. Each one is reviewed like a new `layout/` helper (a map
  rule and a test); a method that only forwards to egui is a sign the
  screen should use an existing building block instead.
- **egui upgrades.** They land in one crate. The kit absorbs API changes;
  screens do not see them.
- **Build times.** One more crate in the graph. The kit changes less often
  than the screens, so incremental builds of screen changes should not be
  slower; Phase 5 measures `make` before and after.

## Done when

- egui and its add-on crates are dependencies only of `sqyre-kit`,
  `sqyre-theme` and `sqyre-overlay`, checked by `cargo deny`; `sqyre-ui`
  and `sqyre-app` compile against kit types only, and no public kit item
  names an egui type (I20).
- Every repaint goes through `Repaint` or `Waker`; every piece of widget
  state is a typed `State`; every texture comes from the one store.
- The clippy bans that only guarded screens are gone.
