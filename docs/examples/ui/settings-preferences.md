# Preference settings are saved, navigable, searchable, and understandable

## Rules

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (window geometry, last selected macro, …) goes to the log. Nothing drops the error.
- **Navigable** — Settings can be reached and operated with pointer and keyboard; the settings search field keeps focus while typing (including when the clear control appears/disappears).
- **Searchable** — A filter finds settings and sections by everyday keywords; a section/subsection title hit reveals its settings; Advanced groups open when the query names a knob inside them.
- **Understandable** — Labels and hover tips use plain language (see also [progressive-disclosure.md](progressive-disclosure.md) for Advanced placement).

## Examples

### Navigable

- the one where settings search is typed through empty ↔ non-empty → the field keeps focus  
  `Test: crates/sqyre-ui/src/settings/mod.rs::search_keeps_focus_when_query_crosses_empty`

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

- Layout chrome write-back / split corruption (see [persisted-ui.md](persisted-ui.md))
- Search-first focus-on-open for pickers/palettes (see [search-on-open.md](search-on-open.md))
- Action-editor Advanced placement (see [progressive-disclosure.md](progressive-disclosure.md))
- Brand / theme redesigns

## Implementation note (not acceptance criteria)

Settings nav uses shared chrome tokens. Auto-compact threshold: `SettingsUi::AUTO_COMPACT_WIDTH` = `FLOATER_MIN_EDITOR[0]` (same rung as the settings window min width).
