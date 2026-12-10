# Plan: remove structural duplication across the workspace

Status: done (2026-12-10). E, D, A, B, J, H, I, M and K were done on
2026-12-09; C (through `one-field-table.md` and `entity-crud.md`), L, F and G
on 2026-12-10. Owed: the live checks of L, F and G on X11, Wayland and
Windows (headless tests only so far, as decided 2026-12-09), and the Windows
CI job for L and F (the devcontainer checks `sqyre-capture`, `sqyre-input`,
`sqyre-overlay` and `sqyre-probe` for `x86_64-pc-windows-gnu`; `sqyre-app`
needs a C cross compiler for `ring`).
Scope: every crate. Findings L and M were added on 2026-12-09 after a review
of keys, input and the probe.

**Decisions (confirmed 2026-12-09):** both amendments to
`one-field-table.md` are accepted and written into it; Merge is deferred out
of `entity-crud.md`; finding F is Phase I of
`overlay-host-consolidation.md`; the drift fixes (one key vocabulary, one Esc
rule, Wayland point markers) are accepted as the only behavior changes.

This plan was written from a fresh pass over the code, without starting from
the earlier plans. Where it overlaps them, it says so in
[Review of the existing plans](#review-of-the-existing-plans) and suggests
changes to them.

## Method

1. **Clone scan.** Every `.rs` file in `crates/` was normalized (trimmed,
   comments and brace-only lines removed, string and number literals masked),
   then split into 8-line windows, which were hashed. Repeated windows are
   rare outside tests. The biggest clusters are test fixtures
   (`sqyre-executor/src/search/tests/*`), the Win32 outline/marker pair, and
   Wayland `Dispatch` boilerplate. Copy-paste is not the main problem.
2. **Structural pass.** For every concept (a key, a rectangle, a setting, an
   action field, an OS overlay window, a permission state), count how many
   places define it on their own. That is where most of the duplication is.

Checked and **not** duplicated, so no change is planned: the egui widgets and
containers (`ListView` has 14 callers, and each `Area::new` sits in its own
helper); the executor's image/OCR/pixel search, which already shares
`run_detection_shell` and `retry_until`; per-type metadata (`taxonomy.rs`,
`wire_keys.rs`); `string_enum!`; and `blank.rs`. The starter values in
`blank.rs` really do differ from the serde defaults (for example
`smooth: true`, `key: "ctrl"`, `tolerance: 0.95`).

## Findings, ranked by payoff

| # | Concept | Defined in | Drift already present |
|---|---------|-----------|------------------------|
| A | Key names | 2 canonicalizers + 6 code tables in 4 crates | yes: the two canonicalizers disagree |
| B | Hook routing (Esc / panic / failsafe / bridges) | `hooks.rs`, `win_hooks.rs` | in how Esc is detected |
| C | Action fields | 6 per-kind matches (covered by `one-field-table.md`) | yes (see that plan) |
| D | Settings defaults / ranges | up to 5 places per numeric setting | literals: `clamp(0, 100)` vs `range(0..=100)` |
| E | Rectangles | 4 types + 9 free helpers | — |
| F | OS "marks" windows (outline, point markers) | 2 per platform | — |
| G | Wayland client state | 3 registry handlers, 2 output trackers, ~20 no-op `Dispatch` impls | — |
| H | Template match pipeline | executor Image Search + app Match Check | possible: hand-copied |
| I | Permission state | `PermissionEligibility` (probe) and `PermStatus` (ui) | — |
| J | Input backend layout | one struct, `#[cfg]` arms in every method | breaks the `cross-platform` rule |
| K | Test fixtures | executor search tests, action builders in 5+ crates | — |
| L | Native input (mouse, text) | rustautogui plus custom code that works around it | yes: rustautogui misses keys, monitors and Wayland |
| M | Probe vs app | backend selection, session kind, hotkeys backend, capability keys | backend choice made twice |

### A. One key vocabulary

The strings that name a key (stored in `db.yaml` chords, Key actions and the
continue key) are defined many times:

- `sqyre-domain/src/keys.rs:22` `normalize_key_name`: `escape→esc`,
  `control→ctrl`, `super/win→cmd`.
- `sqyre-input/src/held.rs:87` `canonical_key` maps the **other way**:
  `ctrl→control`, `cmd→command`, `esc→escape`. Two canonical forms exist for
  the same key.
- Native code → name tables: `rdev_key_name`
  (`sqyre-hotkeys/src/continue_wait.rs:271-382`), `vk_key_name` (`:388-497`),
  `evdev_key` (`sqyre-hotkeys/src/linux_evdev.rs:162-271`), and `egui_key_name`
  (`sqyre-ui/src/record/egui_keys.rs`, 174 lines).
- Name → native code tables: `evdev_for_name`
  (`sqyre-input/src/desktop.rs:610-725`, with its own aliases such as
  `"escape" | "esc"`) and `xkb_keysym`
  (`sqyre-hotkeys/src/linux_portal_shortcuts.rs:338`).
- Mouse buttons go through `AutomationBackend` as strings and are parsed again
  by `canonical_button` and by `OsAutomation::map_button`, even though
  `sqyre_domain::MouseButton` already exists.

**Decision.** Add `sqyre_domain::Key`, a closed enum. It owns `name()` (the
wire string), `parse()` (every alias, written once) and `ALL`. Each backend
keeps only its own native-code ↔ `Key` map. These maps are what is really
platform-specific, and a test checks that each one covers `Key::ALL`.
`AutomationBackend::key_down/key_up/click` take `Key` and `MouseButton`
instead of `&str`. `normalize_key_name` becomes `Key::parse(..).name()`.
`canonical_key`, `canonical_button` and `map_button` are deleted.
`sqyre-input` gets a direct `sqyre-domain` dependency (it already gets the
crate through `sqyre-ports`).

**Decided 2026-12-09, before A started:**

- **One native table per OS, both directions.** rustautogui's key-name maps
  lack many keys (X11 has no `pageup`, `insert`, numpad keys or `command`),
  so it no longer sends keys. Linux sends XTest key events with the evdev
  table (X keycode = evdev code + 8), the same table the portal uses;
  Windows sends `SendInput` with the VK table the hook already reads.
  rustautogui stays for the mouse and for typing text until L replaces it.
  Each table is checked against `Key::ALL`.
- **XTest keys are injected from capture.** (Decided 2026-12-09.) Every
  Sqyre-owned X connection must be registered with capture's `secondary`
  list, so that the app's X error hook keeps winit from storing (and later
  panicking on) errors from it; `XDisplay` does this. So `sqyre-ports` gets an
  `X11KeyInput` trait (`key(evdev, down)`, like `PortalRemoteInput::key`),
  and `sqyre-capture` implements it as `XTestKeys` on one process-wide
  `XDisplay`. `sqyre-input` never opens an X connection. An open failure is
  `AutomationError::XDisplay(#[source] CaptureError)`.
- **One input selection point.** The app (`os_automation`) and the probe
  (`probe_input`) each decide portal vs X11 today. Capture exposes one
  function that detects the session and returns the Linux input providers
  (portal on Wayland, XTest on X11); Linux `OsAutomation` has one constructor
  that takes them, and `new_with_portal` goes. The app and the probe both
  call it.
- **Windows keys carry both codes.** Each key is one `SendInput` with `wVk`
  from the VK table, `wScan` from `MapVirtualKeyW`, and
  `KEYEVENTF_EXTENDEDKEY` when the table says so. rustautogui sent bare scan
  codes without the extended bit (so arrows, Insert, Delete, Home and End
  could arrive as numpad keys) and generic VKs for the modifiers (so no right
  Ctrl or right Alt). Filling both fields keeps games that read scan codes
  working without a special case for modifiers.
- **The domain stores `Key`.** The Key action's key, a macro's hotkey, the
  Pause continue key, the Navigate chords and select key are `Key` /
  `Vec<Key>` / `Option<Key>`, read through `Key::try_parse`. An unknown name
  is a decode error for that macro, and a macro that fails to decode is kept,
  not dropped (next item).
- **A macro that fails to decode stays in the library** as a broken entry:
  its raw YAML and the error. Saving writes it back verbatim, its name stays
  taken, and it cannot run or bind a hotkey. The macro list shows it with the
  Error badge and the decode error; selecting it opens its YAML in the YAML
  Builder, and Apply replaces it once the YAML decodes and validates. This
  replaces the app-wide "skipped macro" banner, and fixes a loss: a skipped
  macro was dropped from `db.yaml` on the next save. (Revised 2026-12-09.)
- **The panic key is optional.** `null` means no panic key (N/A); a missing
  field takes the default, Esc. An empty or unknown name still loads, is
  saved back as written, acts as no key, and is reported in Settings.
- **Click buttons split.** `MouseButton` is Left / Right / Middle and replaces
  the recorder's `RecordMouseButton`; the Click action stores a `ClickButton`
  that adds Scroll. The stored YAML does not change, except that a Navigate
  `selectbutton: scroll` (which sent "scroll" as a click) no longer decodes.
- **Right Ctrl is its own key**, `rctrl`, like `rshift`, `ralt` and `rcmd`.
  The hooks report it as `rctrl`, and the failsafe folds it like the other
  right-hand modifiers. Chords match either side of a modifier, so a chord
  saved with `ctrl` still fires from right Ctrl. What changes is what the
  recorders save: `rctrl`, not `ctrl`. It gets a map rule and a test.
- **Mouse buttons are parsed, never defaulted.** An unknown button name is an
  error where it is parsed; it never becomes a left click.

**Outcome (done 2026-12-09, last commit `8065f2a0`).** Details that came up
while doing A:

- Releasing held inputs (failsafe, hard exit) uses the same key path. While
  the portal session is not ready, held keys and buttons are kept for a
  retry instead of being released through X11, where they were never
  pressed.
- The probe's `input.open` uses `linux_input()` and reports the key backend
  (`xtest`, `sendinput`). Its `catch_unwind` is gone: `OsAutomation::new`
  already catches rustautogui's init panics.
- Until L, X11 still needs `setxkbmap`: rustautogui's init requires it, and
  `OsAutomation` opens rustautogui for the mouse.

**Still owed: live checks** (no X11 or Windows session in CI):

- X11: a Key action with Page Up, Insert or a numpad key; an ordinary chord
  such as Ctrl+C; right Ctrl recorded and played back as `rctrl`.
- Windows: arrows, Insert, Delete, Home and End are not taken for numpad
  keys; right Ctrl and right Alt arrive as right-hand keys; a game that reads
  scan codes still sees keys.
- Both: an aborted run (failsafe) releases a held key.

### B. One hook router

`HookCtx::dispatch` (`sqyre-hotkeys/src/hooks.rs:103-215`) and
`handle_keyboard` (`sqyre-hotkeys/src/win_hooks.rs:238-340`) each hold a copy
of the same logic:

- update the pressed set;
- the Esc priority chain: macro record → screen click → popup →
  failsafe → panic stop;
- the panic-key test (`!ctrl && !shift && name == panic_key`);
- the fan-out to `continue_wait`, `macro_hotkeys` and `macro_record`.

The two copies already differ: rdev tests `Key::Escape`, while Windows tests
`name == "esc"`.

Two key tables also belong to this step, because they exist only to feed the
rdev event type:

- The Linux evdev hook (`linux_evdev.rs`) converts `EV_KEY` → `rdev::Key` →
  `Key` with its own ~110-line evdev table, a reversed copy of
  `sqyre_domain::evdev_code`.
- `rdev_key` lives in `continue_wait.rs`, which has nothing to do with it.

**Decision.** Add an OS-neutral `HookRouter` in `sqyre-hotkeys`, with
`on_key(Key, pressed) -> Effects` and `on_button` / `on_move`. Each backend
only converts its native event and decides *when* to run the effects. Windows
keeps computing under its lock and firing callbacks after the lock is
released (its LL-hook time budget). The router is a plain struct, so it gets
headless unit tests. Today the routing is tested only through the backends.

The evdev hook feeds the router `Key` directly, through a reverse lookup on
the domain evdev table (like `key_for_windows_vk`), and its own table is
deleted. `rdev_key` moves to the rdev backend.

**Outcome (done 2026-12-09, commits `4f6715d0`, `7d5b4565`).** Backends turn
native events into `HookEvent` and call `HookRouter::route`, which returns the
key's `KeyEffects` to run (at once on Linux, after the lock on Windows). The
rule is in [`runtime/global-keys.md`](../examples/runtime/global-keys.md).
Details that came up:

- The Wayland evdev hook names keys with the same table the output side
  presses them with, so the two cannot drift.
- Windows did no extra work per key event, so the LL-hook budget is
  unchanged: the same clones it already made under the lock.
- **Decided 2026-12-09: drop relative motion.** The evdev hook fed its
  relative motion counts to screen-click as if they were a position
  (`HookEvent::RelativeMove`, Linux only), taking the screen-click lock on
  every motion event while a pick was armed. Clicks re-sample the portal
  cursor and the overlay polls the real pointer every frame, so the counts
  were overwritten, or recorded as a wrong point when the sample failed. The
  evdev hook now sends no motion; this is an accepted behavior change with a
  map rule and test.
- **Still owed: live checks.** X11 and Windows: Esc stops a run, the
  failsafe fires, a Pause on Esc resumes, macro chords fire. Wayland
  (evdev): the same.

### C. Action fields

This is covered by [`one-field-table.md`](one-field-table.md). That plan's
diagnosis was confirmed again: the per-kind match counts are validate 56,
executor `run.rs` 51, `blank.rs` 31, executor `actions` 26, `action_tooltip`
25 + 22, UI `model` 22 and serialize 17. Two amendments are given
[below](#review-of-the-existing-plans).

### D. Settings: declare each setting once

A ranged setting such as `click_flash_ms` is written in five places:

1. `DEFAULT_*`, `MIN_*` and `MAX_*` constants (`persist/settings/runtime.rs:5-60`);
2. a `fn default_*()` for `#[serde(default = "...")]`;
3. the hand-written `impl Default`, which repeats the constant;
4. an arm in `clamp()` (`runtime.rs:333`);
5. `e.range(MIN..=MAX)` in the settings UI (`sqyre-ui/src/settings/macros.rs:94-187`).

`persist/settings` has 53 `default_*` functions and 276 `DEFAULT_` / `MIN_` /
`MAX_` references. Some ranges appear only as literals, written once in
persist and again in the UI: `image_search_close_matches_distance.clamp(0, 100)`
(`runtime.rs:335`) and `d.range(0..=100)` (`settings/macros.rs:354`).
`SoundSettings` (`sound.rs`) writes each default three times in 74 lines.

**Decision.**

- Put `#[serde(default)]` on each settings struct and write one
  `impl Default`. This deletes every `default_*` function. Per-field
  `default = "..."` stays only where a field's default must differ from the
  struct's `Default`. Check each field before deleting its function.
- A ranged setting is a `Bounded` constant (see the amendment to C:
  `Bounded` becomes a const struct `{ label, min, max }`, plus a default for
  settings). Then `clamp()` is one `B.clamp(v)` line per field, and the UI row
  takes the same constant for its range and label.
- Apply the same treatment to the plain structs in `action/model.rs`
  (17 `default_*` functions). Enum variants of `ActionKind` cannot take a
  container default, so their per-field defaults stay.

### E. One rectangle type

There are four rectangle types: `sqyre_ports::DesktopRect` (x, y, w, h),
`sqyre_overlay::os_popup::MonitorRect` (the same fields),
`sqyre_persist::MonitorRect = (i32, i32, i32, i32)`, and
`sqyre_capture::OutlineRect` (left, top, right, bottom).

Nine free helpers repeat each other:

- `normalize_rect` in `sqyre-hotkeys/src/screen_click.rs:68` and in
  `sqyre-ui/src/preview_tooltip/geometry.rs:91`, although
  `DesktopRect::normalize_corners` exists;
- `rects_overlap` twice (`layer_surface.rs:68`, `portal_session/mod.rs:772`);
- `union_rect` and `union_desktop_rects`;
- `monitor_for_point*` three times (`sqyre-ui/src/host/desktop.rs:12`,
  `sqyre-overlay/src/os_popup.rs:66`, `sqyre-overlay/src/recording.rs:758`).

**Decision.** `DesktopRect` is the only rectangle type. It gains
`from_ltrb`, `right()`, `bottom()`, `overlaps`, `union`, `contains` and
`containing(rects, point)`. The other three types and the nine helpers are
deleted.

### F. One "marks" surface per platform

`SelectionOutline` (4 edge windows) and `PointMarkerOverlay` (N squares) do
the same job: solid-color, click-through, topmost rectangles. Each platform
builds them twice: X11 `outline.rs` (507 lines) and `point_markers.rs` (188),
and Win32 `outline.rs` (263) and `point_markers.rs` (223). The two Win32
files differ in only 172 lines after renaming. `ClickFxHost` is a third user
(an outline on a thread).

**Decision.** Each platform implements one `MarkSurface`, a pool of solid
rectangles set with `set_rects(&[DesktopRect])`. `SelectionOutline`
(`edge_placements` → 4 rects) and `PointMarkerOverlay` (points → squares) are
then OS-neutral code in `sqyre-capture` on top of it. The Wayland layer
outline becomes the Wayland `MarkSurface`, so point markers work there
without new code. The X11 pointer query is also written twice, in
`capture/linux/x11/outline.rs:361` and `overlay/linux/x11/mod.rs:454`, so it
moves next to `XDisplay`.

**Done (2026-12-10).** `sqyre_capture::marks` holds `MarkSurface`,
`SelectionOutline<S>` and `PointMarkerOverlay<S>`, tested with a recording
surface. `OsMarkSurface` is X11 windows (`linux/x11/marks.rs`), layer
surfaces (`linux/wayland/marks.rs`, chosen on Wayland when layer-shell
works) or Win32 popups (`win/marks.rs`). Point markers use the session's
surface, so they show on Wayland (`recording-input.md`). `XDisplay::pointer_state`
is the one X11 pointer query (marks, overlay host, capturer). The X11 stroke
pixel and the grab's event folding, copied into the snapshot cover, now
have one home each.

### G. Wayland client state

`compositor_kick.rs` (`KickState`) and `layer_surface.rs`
(`LayerShellState`) each implement registry binding, `wl_output` geometry
tracking with pending/committed fields, and about 7 empty `Dispatch` impls
each (`wl_compositor`, `wl_shm`, `wl_shm_pool`, `wl_buffer`, `wl_surface`,
`wl_region`, layer shell). The scan finds 40 shared windows between the two
files. `foreign_toplevel.rs` and `layer_shell.rs` add two more registry
handlers.

**Decision.** `KickState` embeds the shared globals/outputs state from
`layer_surface.rs` and forwards to it with `delegate_dispatch!`. Empty impls
use `wayland_client::delegate_noop!`. The xdg-toplevel fallback stays
kick-only.

**Done (2026-12-10).** `layer_surface::WaylandGlobals` binds the compositor,
shm, layer shell and outputs and tracks output geometry; `LayerShellState`
and `KickState` embed it, and `delegate_wayland_globals!` delegates
`wl_output` and ignores the event-less globals. `foreign_toplevel.rs` keeps
its own registry handler: it binds only the toplevel manager and a seat.

### H. One template-match call

`sqyre-app/src/native/match_engine.rs` (Data Editor → Match Check) re-runs the
per-template pipeline that `sqyre-executor/src/search/image.rs:917`
(`match_one_variant`) runs: blur kernel → cached blurred template → cached
mask → `scale_for_match` → `prepare_template` → `prepare_search` →
`match_template_with_prepared`. Its own doc comment says it is "the same
pipeline Image Search runs", but nothing makes it stay the same.

**Decision.** Add `sqyre_vision::match_template_file(&MatchInput) -> MatchMap`
(`sqyre-vision` already depends on `sqyre-match`). Both callers use it.
Finding peaks stays with each caller, because Match Check shows the whole map.

### I. One permission status

`sqyre_probe::PermissionEligibility` and `sqyre_ui::permissions::PermStatus`
have the same five variants and the same labels, and the app converts one
into the other. `PermissionItem` and `PermRow` are near copies too.

**Decision.** Move the enum, with its label, into `sqyre-ports`, where both
the probe and the UI can reach it. `PermStatus::Unknown` becomes a variant of
that enum. The app's conversion is deleted.

### J. Input backend layout

`OsAutomation` (`sqyre-input/src/desktop.rs`, 1364 lines) is one struct with
`#[cfg(target_os)]` arms inside almost every `AutomationBackend` method
(`move_to`, `click`, `scroll`, `key_down`, `key_up`, `type_char`,
`cursor_position`). AGENTS.md asks for `#[cfg]` modules with one OS-neutral
surface.

**Decision.** Split it into `linux.rs`, `win.rs` and `android.rs`, each
implementing `AutomationBackend`. The OS-neutral parts stay in `desktop.rs`:
held-input tracking and smooth-move planning
(`linux_smooth_move_plan`, `smooth_moving_time_secs`,
`virtual_desk_normalized`, which are already pure). This step mostly moves
code. It goes after A, because A changes every method signature, and
before L, so that L changes one OS file at a time.

### L. Replace rustautogui

**Decided 2026-12-09:** on Wayland, rustautogui through XWayland was the
fallback for typing characters outside the `Key` vocabulary (`A`, `!`, `é`).
Wayland keeps that path: capture's `X11Input` types text over XWayland with
XTest, as rustautogui does today, so no character stops working.

After A, rustautogui only clicks and scrolls (X11 and Windows), moves the
mouse on X11, and types text. Everywhere else Sqyre already works around it:

| Gap in rustautogui | Sqyre's workaround today |
|---|---|
| No Wayland | portal EIS (`PortalRemoteInput`) |
| `move_mouse_to_pos(u32, u32)`, bounds-checked against the primary screen: no monitors left of or above it, none past it | Windows moves use `SetCursorPos` / SendInput over the virtual desktop |
| Games that lock the mouse refuse `SetCursorPos` | the unlock popup in `win_cursor` |
| Linux smooth moves warp once per pixel with a sleep (slow on XWayland) | `linux_smooth_move_plan` caps the warps |
| Panics instead of returning `Err` on missing `setxkbmap` or a failed `XOpenDisplay` | `linux_setxkbmap_preflight` and `catch_unwind` around init |
| Key-name maps miss keys; Windows sends no extended bit | A's native key tables |
| Text typing only for characters in its keymap | — |
| Its X connection is not registered with the error hook | — |

Most of the crate is image template matching, which `sqyre-match` already
does.

**Decision.** Drop the dependency.

- **Windows:** click and scroll are SendInput mouse events; typing is
  SendInput with `KEYEVENTF_UNICODE`, which types any character.
- **X11:** capture's injected trait (A's `X11KeyInput`, widened to
  `X11Input`) also sends XTest button and motion events, and types text by
  keysym lookup on its registered connection, the way rustautogui does today
  (~80 lines).

This removes the `setxkbmap` preflight, the init `catch_unwind`, the last
unregistered X connection, and the probe's "input backend panicked" case.
It is a behavior change on two platforms with no live CI: each part needs a
manual check on X11 and on Windows, and a headless test against a recording
fake of the injected trait.

### M. Probe and app agree on the session

`sqyre-probe` (`lib.rs`, 930 lines) re-derives facts other crates own:

- **Backend selection.** `probe_input` chooses portal vs X11 itself, apart
  from the app's `os_automation`. Fixed in A (one input selection point).
- **Session kind.** `SessionReport::session_type` is a `String` compared with
  `"wayland"`, although `sqyre_capture::LinuxSessionKind` exists.
- **Hotkeys backend.** `hotkeys_backend_label` re-derives which backend
  `sqyre-hotkeys` picked (`linux_uses_evdev_grab`).
- **Capability keys.** About 20 keys (`"capture.open"`, `"input.open"`,
  `"hotkeys.start"`, …) are bare strings across `lib.rs`, `permissions.rs`,
  `permissions_panel.rs`, `linux_portal.rs` and the parity test.

**Decision.**

- `SessionReport` stores the session kind as an enum; it serializes to
  today's JSON strings.
- `sqyre-hotkeys` reports its backend name; the probe asks it.
- A `Capability` enum with `as_str()` replaces the string keys. The report's
  JSON keys do not change.
- Split `lib.rs` into one module per area (capture, input, hotkeys,
  outline/grab), as moves only, in its own commit.
- Do M together with I, which already moves the probe's permission enum.

### K. Test fixtures

**Outcome (done 2026-12-09, commits `46be666c`, `128a71b3`).** The fixture
lives in `search/tests/fixture.rs`, next to the icon-store double it uses,
not in `test_support.rs`. `image_search_caches_blurred_templates` still sets
up by hand because it inspects the cache inside the lock.

- The executor search tests (`search/tests/image.rs` 970 lines, `ocr.rs`,
  `pixel.rs`, `collection.rs`, `cache.rs`) repeat the same setup in every
  test: lock the search cache, reset it, build the template in a temp dir,
  build `icons_for`, `RecordingBackend`, the capturer and the logger, write a
  full `Action { id, disabled, else_enabled, kind: … }` literal, and call
  `execute_macro_with(ExecDeps::new(..)…)`. These tests hold 225 of the
  scan's repeated windows.
- Small action builders are redefined in many crates: `wait_action`,
  `blank_with`, `key`, `set_var`, `kind(key)` (twice in `sqyre-domain`
  alone, in `children.rs:112` and `display.rs:116`), and `sample_macro`.

**Decision.**

- Add a `SearchFixture` builder to `sqyre-executor/src/test_support.rs`:
  `SearchFixture::new(image).template(..).run(action) -> Outcome`.
- Add action builders to `sqyre-domain` behind
  `cfg(any(test, feature = "test-support"))`. Other crates enable the feature
  only from `[dev-dependencies]`. With `resolver = "2"`, the feature stays
  out of release builds.

## Review of the existing plans

**`one-field-table.md`: keep the direction, with two amendments.**

1. As planned, fields are listed three times: the enum definition, the
   static `FieldSpec` table, and the `macro_rules!` list behind
   `visit`/`visit_mut`. Generate the table *and* the visits from that one
   list instead. Write the visits as exhaustive destructuring, with no `..`.
   A field added to `ActionKind` but not to the list is then a **compile
   error**, not a failing test. What remains is two listings (the enum with
   its serde attributes, and the list), and the compiler keeps them in step.
   The test that checks serde keys against the table stays.
2. `Bounded` becomes a `const` struct (`label`, `min`, `max`) instead of an
   enum with a `match` for its range. Today the range is written three times:
   the `MIN_*`/`MAX_*` constants, `Bounded::range`, and the `clamp_*`
   functions. Settings ranges (D) use the same type, so there is one range
   concept for actions and settings.

**`entity-crud.md`: keep the `Library` / `commit` core; reduce scope.**

The single commit path, `RefHolder`, and variants as entities all remove
duplicate write paths, so keep them. The **Merge** option on rename onto a
taken name is new behavior, not deduplication. It adds a third resolution
path to every kind and to the Example Map. Overwrite and Clear already cover
the cases. Decided: Merge moves to a follow-up section of that plan. (The
app's hand-written fan-out after a rename or delete is already covered by its
step 25, `ChangeObserver`.)

**`overlay-host-consolidation.md`: keep; widen it by F** (done: its
Phase I). It covers the
button hosts inside `sqyre-overlay` only. The capture-side OS windows
(outline, markers, click flash) are a second set of per-platform
topmost/click-through window code. Doing F at the same time keeps the window
primitives (`XDisplay`, `OverlayWindow`, the Win32 class/registration
helpers) in one place. The earlier decision to keep these in `sqyre-capture`
rather than a new crate still holds: a new crate would add structure, not
remove it.

**`list-sort.md`: no change.** It is small and adds no duplication.

## Order

Each step is independent unless noted. The order is by payoff over risk.

1. **E** rectangles: mechanical, and unblocks F.
2. **D** settings defaults and ranges (`#[serde(default)]` first, then
   `Bounded`, which shares its type change with C's amendment 2).
3. **A** `Key` enum (with the one input selection point from M) → **B** hook
   router → **J** input split → **L** replace rustautogui.
4. **H** template match; **I** permission status with the rest of **M**.
5. **K** fixtures. Land these before any refactor that touches the same
   tests, so those diffs stay small.
6. **F** marks surface and **G** Wayland state, together with or right after
   `overlay-host-consolidation.md`.
7. **C**, in the order `one-field-table.md` and `entity-crud.md` already
   agree, with the amendments above.

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behavior changes.
- Behavior changes are limited to the drift fixes named here: one key
  vocabulary and native key output (A), one Esc rule and no relative motion
  in screen-click (B), Wayland point markers (F), and native mouse and text
  input (L). Each one
  gets a rule in the relevant Example Map and a headless test in the same
  commit.
- Windows-only code (A, B, F, J, L) is checked by the Windows CI job or
  `make windows`.
- Persisted key strings do not change: `Key::name()` returns today's
  `db.yaml` strings, checked by a golden test before A starts.

## Risks

- **A** changes the `AutomationBackend` trait signatures. Every backend and
  test double moves at once, but the compiler finds every site. Aliases that
  only `canonical_key` accepted (`command`, `spacebar`) must go into
  `Key::parse`, or old macros stop parsing. Collect them all in the golden
  test first.
- **B**: the Windows LL-hook time budget. The router must not allocate or
  take extra locks on the hot path. Measure before and after with the
  existing hook timing.
- **D**: struct-level `#[serde(default)]` changes which default a partly
  written settings file gets for a missing field. That is only safe if
  `Default` and the old per-field functions agree, so run a round-trip test
  of an empty and a sparse settings file before the change.
- **A (native output), L**: games that read scan codes or raw input are the
  main risk on Windows; X11 servers that do not map keycodes as evdev + 8
  (non-evdev input drivers) would send wrong keys. Check both live.
- **F, G**: X11, Win32 and Wayland live sessions are not in CI. Each step
  needs a manual check on the platform it touches (see
  `.agents/skills/linux-desktop-parity`).

## Rough size (estimates)

| Step | Lines removed (net) | Main gain |
|------|---------------------|-----------|
| A | 250–350 | one vocabulary; fixes the `ctrl`/`control` split |
| B | ~100 | one Esc rule, unit-tested |
| D | 250–300 | one place per setting |
| E | ~120 | one rectangle type |
| F | 300–400 | one window pool per platform; Wayland markers |
| G | ~250 | one Wayland globals state |
| H | ~60 | Match Check cannot drift from Image Search |
| I | ~60 | one permission enum |
| J | ~0 (moves) | follows the `#[cfg]` module rule |
| K | ~500 (tests) | shorter, more readable tests |
| L | 150–250, plus one dependency | no rustautogui workarounds; all monitors; any character typed |
| M | ~80 | probe cannot disagree with the app's backend choice |
| C | see `one-field-table.md` | — |

## Done when

- Each concept in the findings table is defined in one place: key names, the
  Esc/panic routing, setting defaults and ranges, rectangles, the marks
  window, Wayland globals, the template-match call, permission status,
  native input, and the input backend selection.
- Re-running the clone scan (8-line windows, normalized) shows no
  cross-file cluster outside tests above 10 windows. Re-run 2026-12-10: the
  one pair above 10 is `native_keys.rs` / `linux_portal_shortcuts.rs`, two
  exhaustive matches over `Key` (Windows extended flag, xkb keysym) that both
  list the letters A–Z; they map different tables, so no concept is defined
  twice.
- `make fmt && make check && make test` pass, and so do the Windows and
  Android checks.
