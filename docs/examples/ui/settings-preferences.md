# Settings: preferences are saved and searchable; permissions show what is needed

## Story

A preference the user changes is saved once it settles and comes back next time, and a setting can be found by the everyday words for it. Settings → Permissions shows which permissions are still needed and what revoke does to portal rows.

## Rules

### Saved and searchable

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and side-panel open state are written on a user gesture or an explicit settled lifecycle event — never by unconditional per-frame writes. Window geometry and panel widths are kept by the window framework's own storage and written on its periodic save and at exit.
- **The rewritten file has a new shape** — The new settings file's wire keys are its own; keys from the pre-rewrite file are not read (there is no compatibility shim), so a copied pre-rewrite file's preferences take the new defaults. The unusable-value rule above applies within the new shape.
- **Searchable** — A filter finds settings and sections by everyday keywords and reveals what it matches the way every list filter does ([lists.md](lists.md)).
- Spacing density is compact, normal, or spacious. It remaps the theme's space steps ([layout.md](layout.md)) and is saved with the other appearance preferences.

### Panic key

- **Unknown names say so** — The panic key row shows an error ("Unknown key "xyz": record a key or turn it off") until the user records a key or turns it off.

### Permissions

- Default state is not-running / not-all-granted until probes say otherwise.
- Permissions are grouped by what they let Sqyre do, in this order: see the screen, control the device, hotkeys and recording, run controls. A group with nothing to show has no title, whether the platform has no such permission or "Only needed" hides them all.
- "Only needed" filtering counts rows that still require action.
- Revoking portal permission marks related rows as needed again.
- On Android the permissions are screen recording, the accessibility service and notifications. Each has a button that opens the system prompt or settings page that grants it; a page that cannot open says why. Screen recording that is already running has no button.
- On Android, screen recording that has not started counts as asked when needed, not as needed: a run that needs it asks. Denied or stopped, it is needed.
- On Android the permissions are checked again whenever Sqyre returns to the front or screen recording starts or stops, with Settings open or not.

## Examples

- the one where the probe finds one permission needed and one granted → the Permissions nav row warns, both rows show, and "Only needed" hides the granted one  
  `Test: crates/sqyre-app/src/lib.rs::permissions_section_rows_and_only_needed`
- the one where a screen permission is granted and an input one is needed → each sits under its own group title, no title shows for the empty groups, and "Only needed" drops the screen group with its row  
  `Test: crates/sqyre-app/src/lib.rs::permissions_group_by_purpose`
- the one where the page a row's button opens is not there → the page says so  
  `Test: crates/sqyre-app/src/lib.rs::permission_fix_button_reports_a_page_that_cannot_open`
- the one where Android's screen recording was denied, accessibility is off and notifications are on → the first two are needed, and each row sits in its group with its own button  
  `Test: crates/sqyre-probe/src/android_rows.rs::each_row_sits_in_its_section_and_offers_its_fix`
- the one where Android's screen recording has not started → it is asked when needed, not needed  
  `Test: crates/sqyre-probe/src/android_rows.rs::recording_not_started_is_asked_when_needed`
- the one where an Android permission cannot be read → it is unknown and says why  
  `Test: crates/sqyre-probe/src/android_rows.rs::a_failed_check_is_unknown_and_says_why`
- the one where the portal grants are revoked → the portal rows are needed again, the rest untouched  
  `Test: crates/sqyre-app/src/lib.rs::revoke_marks_portal_rows_needed`
- the one where the settings search is given an everyday word for a setting → only the section holding it stays, with the selection moved there
  `Test: crates/sqyre-app/src/lib.rs::settings_search_and_reload`
- the one where spacing density is set to compact and the settings file is loaded again → the density is still compact
  `Test: crates/sqyre-persist/src/settings/mod.rs::spacing_density_saves_and_loads`
- the one where the settings file cannot be written and a preference changes → the change reports "Failed to save settings: …" instead of dropping the error
  `Test: crates/sqyre-app/src/lib.rs::settings_save_failure_is_reported`
- the one where a pre-rewrite settings file holds flat `loop_limit: 5` and `panic_key: F9` → every preference takes its new default; the old keys are not read
  `Test: crates/sqyre-persist/src/settings/mod.rs::pre_rewrite_keys_are_not_read`
- the one where `panic_key` holds "nonsensekey" → its row reads 'Unknown key "nonsensekey": record a key or turn it off'
  `Test: crates/sqyre-app/src/lib.rs::unknown_panic_key_row_says_so`
- the one where Settings → Permissions opens before any probe reports → it says "No permission data yet" and nothing shows granted
  `Test: crates/sqyre-app/src/lib.rs::permissions_default_to_nothing_granted_until_probed`

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Which shell layout state persists (see [shell.md](shell.md))
- Catalog / program data persistence
- Advanced placement (see [layout.md](layout.md))
- Brand / theme redesigns
