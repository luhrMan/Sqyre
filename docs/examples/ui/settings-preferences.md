# Preferences and layout chrome are saved, navigable, searchable, and understandable

## Story

A preference the user changes is saved once it settles and comes back next time, and Settings can be found by everyday words, reached by keyboard, and read without jargon.

## Rules

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (window geometry, last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and UI layout chrome (side-panel open state, window geometry) are written on a user gesture or an explicit settled lifecycle event (`save_window_geometry`) — never by unconditional per-frame writes or on idle window resize.
- **Navigable** — Settings can be reached and operated with pointer and keyboard (search focus: [keyboard-focus.md](keyboard-focus.md)).
- **Searchable** — A filter finds settings and sections by everyday keywords and reveals what it matches the way every list filter does ([lists.md](lists.md)).
- **Understandable** — Labels and hover tips use plain language (see also [section-layout.md](section-layout.md) for Advanced placement).

## Examples

### Searchable

- the one where the query is a section title → settings in that section stay visible  
  `Test: crates/sqyre-ui/src/settings/mod.rs::section_title_reveals_all_settings_in_section`
- the one where the query is “image search” → Macros section matches, General does not  
  `Test: crates/sqyre-ui/src/settings/mod.rs::image_search_matches_macros_not_general`
- the one where the query is “borderless” / “title bar” → OS title bar setting matches  
  `Test: crates/sqyre-ui/src/settings/mod.rs::borderless_matches_os_title_bar_setting`
- the one where the query is “advanced” → every Advanced knob shows and no ordinary row does  
  `Test: crates/sqyre-ui/src/settings/mod.rs::advanced_query_finds_advanced_knobs_only`

## Out of scope

- Which shell layout state persists (see [app-shell.md](app-shell.md))
- Catalog / program data persistence
- Search field focus (see [keyboard-focus.md](keyboard-focus.md))
- Advanced placement (see [section-layout.md](section-layout.md))
- Brand / theme redesigns

## Implementation note (not acceptance criteria)

Settings nav uses shared chrome tokens. Auto-compact threshold: `SettingsUi::AUTO_COMPACT_WIDTH` = `FLOATER_MIN_EDITOR[0]` (same rung as the settings window min width).
