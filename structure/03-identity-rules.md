# Plan 03: one rule per identity question

**End state** (I6, I7):

- **Names.** `sqyre_domain::NameKey::of(&str)` (the `caseless` crate's
  canonical caseless match: NFD, full case folding, NFD, trimmed; no
  locale) is the only comparison for macros, variables, programs and every
  entity kind. Scopes are unchanged. Each `Library` collection indexes by
  key; every lookup (run by name, cycle check, capture walk, overlay,
  hotkeys, variables, references, entity file paths, selection) takes
  `&NameKey`. Names are private: `Macro::name()` / `key()`,
  `EntityName<K>` and `VarName` (plan 11.1). A create or rename onto a
  taken key is refused with the holder named. On load, a duplicate key
  makes its smallest keepable unit (the macro, or the program) a broken
  entry. Entity file paths come from the one stored name, so two names with
  one key never reach the file system.
- **Windows.** `WindowBinding::matches(&WindowInfo)` lives in `sqyre-ports`
  and runs headless. `WindowFocuser` only lists and activates;
  `focus(&WindowBinding)` is a free function over them, so Windows Focus
  Window matches what overlays and hotkey tags match.
- **Session.** `LinuxSessionInfo::detect` is the only reader of
  `XDG_SESSION_TYPE` / `WAYLAND_DISPLAY`; hotkeys takes the detected kind
  as a parameter.

## Steps

1. `NameKey` on `caseless` (cases: ASCII, `ß`/`ss`, composed vs decomposed
   `é`, Turkish `İ`, whitespace).
2. Uniqueness by key in `commit` and at load (broken entries for
   duplicates); rule in `entities.md`.
3. Every lookup by key, with private names and `EntityName<K>` / `VarName`
   (after plan 11.1). One commit per family: macros (with selection), then
   variables, then programs and entities. Test: one table over every lookup
   with `Foo` / `foo` agrees; creating `sword` beside `Sword` is refused.
4. `WindowBinding` moved to ports (move-only), then `WindowFocuser`
   reshaped and Windows focus through it; delete `titles_equal` /
   `paths_equal`. Check with `make windows`.
5. Hotkeys takes the session kind from its caller.

Full folding also merges `ß`/`ss` and ligatures; `entities.md` says so.
Keys are built once and cached, never per frame.
