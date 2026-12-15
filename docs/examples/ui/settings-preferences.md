# Settings: preferences are saved and searchable; permissions show what is needed

## Story

A preference the user changes is saved once it settles and comes back next time, and a setting can be found by the everyday words for it. Settings → Permissions shows which desktop capabilities are still needed and what revoke does to portal rows.

## Rules

### Saved and searchable

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (window geometry, last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and UI layout chrome (side-panel open state, window geometry) are written on a user gesture or an explicit settled lifecycle event (window geometry is saved once the window settles) — never by unconditional per-frame writes or on idle window resize.
- **Unusable values load as written** — A stored preference that cannot be used (a number outside its range, an unknown choice, an unknown key name) is kept as written and its row shows why, the way the panic key row does. It is never clamped or replaced on load, and saving another preference does not rewrite it. Choosing a usable value replaces it. While it is unusable the row is read-only with its reason, and the rest of the file still loads.
- **The rewritten file has a new shape** — The new settings file's wire keys are its own; keys from the pre-rewrite file are not read (there is no compatibility shim), so a copied pre-rewrite file's preferences take the new defaults. The unusable-value rule above applies within the new shape.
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

- the one where the probe finds one permission needed and one granted → the Permissions nav row warns, both rows show, and "Only needed" hides the granted one  
  `Test: crates/next/sqyre-next-app/src/lib.rs::permissions_section_rows_and_only_needed`
- the one where the portal grants are revoked → the portal rows are needed again, the rest untouched  
  `Test: crates/next/sqyre-next-app/src/lib.rs::revoke_marks_portal_rows_needed`

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Android permission row paint (platform-specific)
- Which shell layout state persists (see [shell.md](shell.md))
- Catalog / program data persistence
- Advanced placement (see [layout.md](layout.md))
- Brand / theme redesigns
