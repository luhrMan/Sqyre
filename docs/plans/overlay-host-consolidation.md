# Plan: consolidate the overlay button hosts

Status: every code phase (0 and A to I) is done, checked against the code
2026-12-24; only the checks by hand below are owed. Scope:
`crates/sqyre-overlay` (X11, Wayland layer-shell, and Windows button hosts, the
Linux façade, and `MacroOverlay`), plus the marks windows (Phase I, added
2026-12-09 from the structural-duplication review; since moved from
`sqyre-capture` to `sqyre-overlay`). Android keeps its own host.

| Phase | Where it is now | Commit |
|---|---|---|
| 0 | `docs/examples/runtime/overlay-buttons.md` | `85e17bca` and later |
| A | `HostQueues` in `host_common.rs`; `HostCmd`, `HostHandle` and `HostStartError` in `host_handle.rs` | `3714fcf2`, `81ffa791`, `71da95b2`, `cf23d657` |
| B | `linux/x11/`: `relocate.rs`, `passthrough.rs`, `events.rs`, and `menu.rs` for `chooser.rs` | `c4d38655` |
| C | `HostCore`, `Live` and `HubFanHost` in `host_core.rs` | `d24e9491` |
| D | `reconcile_specs` in `host_core.rs`, `SpecDelta` in `host_common.rs` | `52ae4100` |
| E | `press_button`, `release_button` and `enqueue_click` in `host_core.rs`, `PressMachine` in `host_press.rs` | `15422f35` |
| F | `outside_press` in `hub_dismiss.rs` | `5c43d433` |
| G | `layout_tip` in `os_popup.rs` | `64ec09df` |
| H | `PopupMenu` in `popup_menu.rs` | `a6338878` |
| I | `MarkSurface` in `marks.rs` | `e1bb7faf` |

Owed by hand, on X11, Wayland and Windows: the clicks of step 17, and the
search-area outline, point markers and click flash of Phase I. When they pass,
remove this plan and its links.

The rest is the plan as it was written, so what it says the code does was true
before the work.

## Why

The OS-neutral rules already live in `host_common`, `host_press`,
`hub_dismiss`, and `os_popup`. Each host still rebuilds the work around them:
its handle and command enum, its button table, its spec-update loop, its click
handling, its tooltip, and its menu. Several copies have drifted apart:

- X11 and Windows fire a click on press; Wayland fires on release.
- Wayland never arms outside-click dismiss when the hub fan opens.
- Windows skips `border_width` and `icon_hover` when deciding to repaint.
- Wayland never refreshes a visible tooltip, and picks the tooltip's monitor
  from the button's corner instead of its centre.
- Only Wayland places the hub before its satellites, so X11 and Windows can
  place satellites against a stale hub position.
- "Is a macro running" and "is this button busy" are computed differently on
  each host.
- Shutdown on process exit abandons the thread on X11 and Windows but not on
  Wayland.

## Decisions

- Every backend fires a click on **release**. A press arms the button; releasing
  over the same button performs the action; releasing elsewhere cancels.
- The action (stop the run, ignore because busy, or fire) is decided at press
  time, so press-to-stop also takes effect on release.
- Outside-click dismiss of the hub fan stays on **press**: it is a global poll,
  not a button click.
- Wayland matches X11 and Windows: opening the fan arms outside-click dismiss.
- The menu step only unifies the chooser / context-menu logic. Adding
  Wayland's context menu is a follow-up. (The hotkey chooser has since moved
  into Sqyre's own window, so `PopupMenu` is only the context menu.)

## Rules for every commit

- One concern per commit; `make fmt && make check && make test` pass on each.
- Moves and renames never share a commit with behaviour changes.
- Every behaviour change cites a rule in the Example Map and adds a headless
  test in the same commit (`map_citations.rs` checks citations).
- Windows code is checked by the Windows CI job or the Desktop devcontainer
  (`make windows`); Linux `make check` does not compile `win_buttons.rs`.

## Phase 0 — Prep

1. ~~Land the Wayland `ArgbImage` / `attach_face` resampling work.~~ Done in
   `85e17bca`.
2. Add the Example Map `docs/examples/runtime/overlay-buttons.md` and link it
   from `docs/examples/README.md`. Rules:
   - Press arms; release over the same button performs the action decided at
     press; release elsewhere cancels.
   - Two hub toggle (or dismiss) clicks queue a single entry.
   - Opening the fan arms outside-click dismiss on every backend; a left press
     outside all hub chrome collapses the fan.
   - The tooltip shows on the monitor under the button's centre and refreshes
     when its text or UI scale changes.
   - Satellites are placed against the current hub position whatever order the
     specs arrive in.

   Add each example together with the test it cites, in later phases.

## Phase A — One host handle (mechanical)

3. Move `HotkeyChooserSpec` / `HotkeyChooserResult` from `linux_host` to
   `host_common`. Delete the `NativeButtonSpec` / `WinButtonSpec` aliases and
   use `OverlayButtonSpec`.
4. Add `HostQueues` in `host_common`: `pending`, `pending_moves`,
   `running_macro`, `pending_chooser`, `pending_context`, `visibility`,
   `run_stop`, `press_stops`. All three `start` functions take it, removing the
   `too_many_arguments` expects.
5. Add one `HostCmd` and one `HostHandle { cmd_tx, stop, join, backend }` that
   owns the setters, `shutdown`, and `Drop`. Each backend's
   `start(queues) -> Result<HostHandle, HostStartError>` supplies only its
   thread body and capture-omit hook (Windows keeps its affinity hook; the
   others send `SetCaptureOmit` and wait for the ack). `HostStartError` is a
   `thiserror` enum wrapping source errors, replacing
   `LinuxHostError::Message(String)` and Windows' `Option`. Windows ignores
   commands it does not support. All backends abandon the join on process exit
   (Wayland gains this; call it out in the commit message).
6. Replace `LinuxButtonHost` with `linux_host::start(queues)`, keeping the
   layer-shell → X11 fallback.
7. Collapse `MacroOverlay`'s per-OS fields into one `host: Option<HostHandle>`,
   one `HostQueues`, and one `last_specs` under `cfg(any(linux, windows))`.

## Phase B — Split `x11_buttons/mod.rs` (move-only)

8. Move code into `relocate.rs` (drag and shield), `passthrough.rs`
   (click-through polling), `chooser.rs`, and `events.rs` (`drain_x_events`).
   No logic edits.

## Phase C — Shared host state

9. Add `HostCore { queues, hub_fan, hub_fan_dismiss, last_hub_dismiss_btn1,
   capture_omit, relocate, wake, buttons: HashMap<String, Live<B>> }` with
   `Live<B> { spec, mapped, hovered, armed, os: B }`. Each `HostState` embeds it.
10. Slim `HubFanHost` to four OS hooks (`move_mapped`, `sync_input`,
    `set_mapped`, `flush`); the rest become default methods over `HostCore`.
    Delete `apply_fan_visibility`, both `apply_hub_fan_cmd` wrappers, and the
    three `hub_face_geom` copies (one shared version: hub id, then macro-name
    fallback). Extend the `FakeHost` tests.
11. Behaviour: Wayland arms dismiss when the fan opens. Test: opening the fan
    on `FakeHost` arms dismiss; closing disarms it.

## Phase D — One spec-update loop

12. Add `reconcile_specs<H>(host, specs)` in `host_common`: sort the hub first,
    place satellites, compute a `SpecDelta` per button, keep a dragged button's
    live position, refresh the tooltip, destroy removed buttons (cancelling
    their drag and hiding their tooltip), forget missing satellites, and apply
    visibility. Hosts implement `create`, `update(id, delta)`, and `destroy`;
    X11 keeps its paint-ordering and hit-input rules inside `update`.
13. Behaviour fixes, one commit each with a test:
    - Satellites listed before the hub are placed correctly (X11, Windows).
    - Windows repaints on `border_width` / `icon_hover` changes.
    - Wayland refreshes a visible tooltip (`TipSurface` gains `text`,
      `ui_scale`).

## Phase E — One click path (release everywhere)

14. In `host_press`, add `classify(core, id)` (running = non-empty trimmed
    running name; busy = `spec.busy`) and `enqueue_click(core, id, name, tag)`
    (log, coalesce hub toggles, `wake_until_drained`). Replace the four copies,
    including Windows' inline coalesce in hub dismiss.
15. Add a pure press/release state machine
    (`on_press(id)`, `on_release(id_under_pointer) -> Option<Action>`) with
    headless tests.
16. Make sure each backend receives the release:
    - X11: fire-on-release previously lost clicks when a game restacked the
      windows or `hide_tip` unmapped a window under the pointer (ending the
      implicit grab). Do not unmap or restack anything on press; hide the
      tooltip on release. In click-through mode, take the release from the
      polled button-up. Log when no release arrives.
    - Windows: `SetCapture` on every press, not only during relocate; release
      it on button-up.
    - Wayland: switch to the shared state machine.
17. Manual check (not covered by CI): clicks over a fullscreen XWayland game on
    GNOME, over native windows on KDE or COSMIC layer-shell, and on Windows
    over a borderless game. Every click lands; dragging off a button cancels.

## Phase F — Outside-press helper

18. Add `hub_dismiss::outside_press(sample, &mut last, hit) -> Option<(x, y)>`
    and replace X11 `poll_chooser_outside_dismiss`, Windows
    `poll_context_menu_outside_dismiss`, and both `poll_hub_fan_outside_dismiss`
    bodies. Each OS supplies only the pointer sample.

## Phase G — Tooltip layout

19. Add `os_popup::layout_tip(&spec) -> Option<TipLayout>` (trim, rasterize,
    centre-monitor pick, placement). Fixes Wayland's corner-based monitor pick
    and removes its dead `let _ = TIP_GAP_PX` lines. Test: a button straddling
    two monitors puts its tooltip on the centre monitor.

## Phase H — Shared menu model (no new wiring)

20. Add an OS-neutral `PopupMenu` (title, `ChooserRow` rows, hover and pressed
    state, purpose: chooser or context menu for a button id) handling hit
    tests, press → release → pick, outside dismiss, and Esc. X11
    `ChooserWindow`, Windows `ContextMenuWindow`, and the Wayland chooser keep
    only paint and show/hide. Wayland's unused `pending_context` /
    `context_button_id` stay for the follow-up.

## Phase I — One marks surface per platform (`sqyre-capture`)

Needs `DesktopRect` as the only rectangle type (landed 2026-12-09)
first.

21. Add a per-platform `MarkSurface`: a pool of solid-color, click-through,
    topmost rectangles set with `set_rects(&[DesktopRect])`. X11 and Win32
    build it from the shared window helpers (`XDisplay`, `OverlayWindow`, the
    Win32 class registration). Move only, no caller change.
22. `SelectionOutline` becomes OS-neutral code over `MarkSurface`
    (`edge_placements` → 4 rects). Delete X11 and Win32 `outline.rs` window
    code; `ClickFxHost` is unchanged above it.
23. `PointMarkerOverlay` becomes OS-neutral code over `MarkSurface` (points →
    squares). Delete X11 and Win32 `point_markers.rs`.
24. The Wayland layer outline becomes the Wayland `MarkSurface`, so point
    markers work on Wayland. Behavior change: Example Map rule and headless
    test (rect list in, surface rects out) in the same commit.
25. Move the X11 pointer query (`capture/linux/x11/outline.rs` and
    `overlay/linux/x11/mod.rs`) next to `XDisplay`; both callers use it.

## Done when

- Each phase is committed separately, tests pass at every commit, and Example
  Map citations resolve.
- The Windows CI job passes.
- The step 17 manual check passes on all three backends.
- Search-area outline, point markers and click flash are checked by hand on
  X11, Wayland and Windows after Phase I.
- Each commit gets an explicit pass/issues review verdict.

## Follow-up (out of scope)

- Wire a right-click context menu on Wayland through `PopupMenu`; its layer
  surface went with the native chooser, so the host needs a new one.
