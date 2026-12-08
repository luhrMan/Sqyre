# Layout chrome persists without corruption

## Rules

- Persist UI layout chrome only on a user gesture or an explicit settled lifecycle event — never unconditional per-frame writes or idle window resize.
- Side-panel width is egui `PanelState` (`resizable(true)`, `insert_persisted`, restored `PanelState::load`); no Sqyre `left_frac` / `app_shell_left_frac` / `main_right_split` / `data_editor_right_split`.
- **`main_right_open` is `right_open`.** No `app_shell_main_right_open`.
- No stale `PanelState` realignment to a saved app fraction; no `sync_panel_width`. `app_shell_left_open` + `app_shell_right_open` are the app-shell persisted keys. Panels clamp resize to `MIN_SIDE_FRAC`(0.1)..`MAX_SIDE_FRAC`(0.35) of available width; no app-level persisted fraction.
- Window geometry may use a settled lifecycle save (`save_window_geometry`) — still not per-frame panel math.

## Examples

- the one where the user drags a side panel → width is remembered in egui `PanelState`
  `Test: crates/sqyre-app/tests/panel_split_persistence.rs::panel_width_remembered_in_egui_panel_state`
- the one where a side is collapsed → side renders nothing, middle grows, reopen from shared top bar
  `Test: crates/sqyre-app/src/app_shell/mod.rs::collapsed_side_renders_nothing_and_middle_grows`

## Questions

_(none)_

## Out of scope

- User preference settings (sort, checkboxes, scale, …) — see [settings-preferences.md](settings-preferences.md)
- Catalog / program data persistence

## Implementation note (not acceptance criteria)

No new Sqyre layout fields for side-panel geometry; prefer egui `PanelState`. Cookbook: `egui-interaction-testing` Pattern 5.
