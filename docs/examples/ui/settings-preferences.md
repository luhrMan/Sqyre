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

## Questions

- **Unusable stored values.** An unknown panic key is kept as written and its row shows the error, but a number outside its range is clamped on load, and an unknown choice (hotkey trigger, hotkey while running) has no rule. Action fields keep and mark both ([action-tree.md](action-tree.md)). Should every setting keep an unusable value as written and mark its row, the way the panic key does?

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Android permission row paint (platform-specific)
- Which shell layout state persists (see [shell.md](shell.md))
- Catalog / program data persistence
- Advanced placement (see [layout.md](layout.md))
- Brand / theme redesigns
