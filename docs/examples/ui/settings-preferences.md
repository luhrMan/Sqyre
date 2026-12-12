# Settings: preferences are saved and searchable; permissions show what is needed

## Story

A preference the user changes is saved once it settles and comes back next time, and a setting can be found by the everyday words for it. Settings → Permissions shows which desktop capabilities are still needed and what revoke does to portal rows.

## Rules

### Saved and searchable

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (window geometry, last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and UI layout chrome (side-panel open state, window geometry) are written on a user gesture or an explicit settled lifecycle event (window geometry is saved once the window settles) — never by unconditional per-frame writes or on idle window resize.
- **Searchable** — A filter finds settings and sections by everyday keywords and reveals what it matches the way every list filter does ([lists.md](lists.md)).

### Panic key

- **Default** — A settings file without a panic key stops runs on Esc. An explicit `null` turns the panic key off and Settings shows it as N/A.
- **Unknown names load** — An empty or unrecognised panic key name in `settings.yaml` never fails the settings load: it is kept as written (trimmed), saved back unchanged, and treated as no panic key while it stays unknown.
- **Unknown names say so** — The panic key row shows an error ("Unknown key "xyz": record a key or turn it off") until the user records a key or turns it off.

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

### Panic key

- the one where the file has no panic key → Esc stops runs  
  `Test: crates/sqyre-persist/src/settings/mod.rs::missing_panic_key_is_esc`
- the one where the file says `panic_key: null` → the panic key is off and stays off  
  `Test: crates/sqyre-persist/src/settings/mod.rs::null_panic_key_is_off_and_roundtrips`
- the one where the file names an unknown or empty key → settings still load, the text is saved back unchanged, and no key stops runs  
  `Test: crates/sqyre-persist/src/settings/mod.rs::unknown_and_empty_panic_keys_load_and_roundtrip`
- the one where the panic key is unknown → its row shows the error  
  `Test: crates/sqyre-ui/src/settings/mod.rs::unknown_panic_key_shows_an_error_on_its_row`
- the one where the panic key is a known key or off → its row shows no error  
  `Test: crates/sqyre-ui/src/settings/mod.rs::known_or_unset_panic_key_shows_no_error`

### Permissions

- the one where nothing has been probed → panel reports not running  
  `Test: crates/sqyre-app/src/permissions/panel/desktop.rs::default_not_running`
- the one where some rows are still needed → only-needed count matches  
  `Test: crates/sqyre-app/src/permissions/panel/desktop.rs::only_needed_counts_as_missing`
- the one where the user revokes portal access → portal rows become needed  
  `Test: crates/sqyre-app/src/permissions/panel/desktop.rs::revoke_marks_portal_rows_needed`

## Questions

- **Unusable stored values.** An unknown panic key is kept as written and its row shows the error, but a number outside its range is clamped on load, and an unknown choice (hotkey trigger, hotkey while running) has no rule. Action fields keep and mark both ([action-tree.md](action-tree.md)). Should every setting keep an unusable value as written and mark its row, the way the panic key does?

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Android permission row paint (platform-specific)
- Which shell layout state persists (see [app-shell.md](app-shell.md))
- Catalog / program data persistence
- Advanced placement (see [section-layout.md](section-layout.md))
- Brand / theme redesigns
