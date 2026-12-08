# Settings: preferences are saved and searchable; permissions show what is needed

## Story

A preference the user changes is saved once it settles and comes back next time, and a setting can be found by the everyday words for it. Settings → Permissions shows which desktop capabilities are still needed and what revoke does to portal rows.

## Rules

### Saved and searchable

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (window geometry, last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and UI layout chrome (side-panel open state, window geometry) are written on a user gesture or an explicit settled lifecycle event (`save_window_geometry`) — never by unconditional per-frame writes or on idle window resize.
- **Searchable** — A filter finds settings and sections by everyday keywords and reveals what it matches the way every list filter does ([lists.md](lists.md)).

### Permissions

- Default state is not-running / not-all-granted until probes say otherwise.
- "Only needed" filtering counts rows that still require action.
- Revoking portal permission marks related rows as needed again.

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

### Permissions

- the one where nothing has been probed → panel reports not running  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::default_not_running`
- the one where some rows are still needed → only-needed count matches  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::only_needed_counts_as_missing`
- the one where the user revokes portal access → portal rows become needed  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::revoke_marks_portal_rows_needed`

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Android permission row paint (platform-specific)
- Which shell layout state persists (see [app-shell.md](app-shell.md))
- Catalog / program data persistence
- Advanced placement (see [section-layout.md](section-layout.md))
- Brand / theme redesigns
