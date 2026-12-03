# Layout chrome persists without corruption

## Rules

- Persist UI layout chrome (splits, panel fractions, similar geometry) only on a user gesture or an explicit settled lifecycle event — never from unconditional per-frame draw or idle window resize.
- Store semantic values (fraction / ratio / enum), not mid-layout pixel samples.
- Restore clamps are read-side only; never write a clamped value back as a “fix.”
- Stale egui `PanelState` must not override the saved settings value.

## Examples

- the one where the user drags the macro-list split → fraction is saved and restores after restart
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::side_panel_persisted_setting_smoke`
- the one where the window is resized without dragging the divider → saved split fraction is unchanged
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::side_panel_persisted_setting_smoke`
- the one where stale eframe `PanelState` disagrees with settings → settings fraction wins
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::main_right_stale_panel_state_yields_to_settings`
- the one where the user drags the Data Editor entity-panel divider → fraction is written only on drag end and restores after restart
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::side_panel_persisted_setting_smoke`
- the one where the Data Editor window is resized without dragging the divider → saved split fraction is unchanged
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::side_panel_persisted_setting_smoke`

## Questions

_(none — confirmed: gesture/settled-only write-back for layout chrome is non-negotiable)_

## Out of scope

- User preference settings (sort, checkboxes, scale, …) — see [settings-preferences.md](settings-preferences.md)
- Catalog / program data persistence

## Implementation note (not acceptance criteria)

New layout fields: round-trip test (precedent `panel_split_persistence.rs`); also assert idle resize does not rewrite the store. Defaults on the owning settings type; prefer partitioned structs (`crate-boundaries`). Window geometry may use a settled lifecycle save (`save_window_geometry`) — still not per-frame panel math. Cookbook: `egui-interaction-testing` Pattern 5.
