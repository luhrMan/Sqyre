# Permissions panel tracks needed vs granted rows

## Story

Settings → Permissions shows which desktop capabilities are still needed and what revoke does to portal rows.

## Rules

- Default state is not-running / not-all-granted until probes say otherwise.
- “Only needed” filtering counts rows that still require action.
- Revoking portal permission marks related rows as needed again.

## Examples

- the one where nothing has been probed → panel reports not running  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::default_not_running`
- the one where some rows are still needed → only-needed count matches  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::only_needed_counts_as_missing`
- the one where the user revokes portal access → portal rows become needed  
  `Test: crates/sqyre-app/src/permissions_panel/desktop.rs::revoke_marks_portal_rows_needed`

## Questions

_(none)_

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Android permission row paint (platform-specific)
