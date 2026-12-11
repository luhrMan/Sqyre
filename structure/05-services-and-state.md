# Plan 05: services passed down, problems as icons

**End state** (I3, I9, I17):

- **`Services`** (in `sqyre-ui`): ports traits built once by `sqyre-app`
  and handed to the UI through `ViewCx` (plan 11). A field is `Option`
  only for a capability the platform may lack. `host::install` / `get`
  and `NoHost` are gone (`Services::unavailable()` for tests). The app
  derives the executor's `RunServices` and the overlay's inputs from the
  same values.
- **Capture status and overlay hiding** are ports traits:
  `CaptureSession` replaces the 19 `CaptureStatusHooks` closures;
  `OverlayDetection` (implemented by the overlay, called by capture and the
  executor while they capture) replaces the detection-span and omit hooks.
  The overlay gets both by constructor and never names a `sqyre-ui` type;
  macro problems reach it as data on `OverlayButtonSpec`.
- **Globals** hold only OS handles, caches and one slot per FFI boundary:
  Android's `ShellEvents` (replacing the stop / continue / overlay-run
  handlers and `OVERLAY_KIT`), one per hook proc. `PROCESS_INPUT` goes:
  the failsafe exits capture a `HeldInputs` handle.
- **`Jobs`** (`spawn`, per-frame `drain`, wakes the UI) is the only way the
  UI starts background work; `BackgroundTasks` and the nine spawn sites go,
  and clippy bans `thread::spawn` in `sqyre-ui` outside it.
- **Problems.** One session-only `Problems` store of
  `Problem { severity, scope: Path, message, since }`. The renderer shows
  a problem icon (error beats warning; tooltip lists them) beside the node
  at its path and beside every node that refers to it (a macro's list row,
  play button, hotkey chip, overlay buttons, Run Macro actions); app-wide
  problems show on one status icon in the right panel's bottom toolbar
  (floating bottom-right while collapsed). Warnings dismiss; errors stay
  while their cause holds. A new problem pops its tooltip once from the
  widget it came from, or from the status icon if that widget is not
  shown. `StatusLine`, `StatusBanner` and `save_error` are gone; save
  failures come from `LibraryHandle`.

## Steps

1. `CaptureSession` in ports; callers move (one commit per caller group);
   delete the hook globals.
2. `OverlayDetection`; the overlay implements it and takes both traits by
   constructor.
3. `Services` replaces `Host`, one panel per commit; delete `HOST` and
   `install` with the last.
4. FFI globals: `ShellEvents` (Android), `HeldInputs` (input).
5. `Jobs`; move each spawn site; then the clippy ban.
6. `problems.md` (general map: severity, icon and tooltip, where each scope
   shows, the one-time popup, bad input is kept and shown, never silently
   fixed); then `ui::problems` with `problem_icon`; the status icon and
   save failures; run outcomes on macro references and overlay buttons;
   each `StatusBanner` replaced by its widget's icon.
7. Delete the test locks that only serialized global wiring.
