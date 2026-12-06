# Minimal toggle base widget

## Story

Provide the smallest useful toggle: a stable label, one boolean selection state, no persistence, and no hidden app/platform state.

## Rules

- `MinimalToggleModel::default()` starts unselected with an empty label; `MinimalToggleModel::new(label, selected)` preserves the caller’s label and selection.
- `toggle()` flips only `selected`; it does not change the label.
- `minimal_toggle(ui, model)` renders a stable, AccessKit-labeled `selectable_label`; a passive frame does not mutate the model; only `Response::clicked()` toggles it.
- `minimal_toggle` returns `egui::Response`; callers own app persistence; no egui temp/persisted data is read or written; no `SqyreApp`, capture, hotkey, overlay, or platform state is touched.
- No persistence in this base widget; no screenshot/layout golden initially; tests are headless and deterministic.
- Keep pure view-model tests, widget `egui::Context::run_ui` tests, and full `egui_kittest` app tests; do not condense away distinct cases.

## Examples

- the one where a new model is constructed → label is preserved, selection matches the argument, default is empty + unselected  
  `Test: crates/sqyre-ui/src/widgets/minimal_toggle.rs::new_defaults_to_unselected_and_preserves_label`
- the one where `toggle()` is called → selection flips once, label is unchanged  
  `Test: crates/sqyre-ui/src/widgets/minimal_toggle.rs::toggle_flips_selected_without_changing_label`
- the one where egui renders a passive frame → stable label is rendered and model is not mutated without a click  
  `Test: crates/sqyre-ui/src/widgets/minimal_toggle.rs::widget_renders_without_toggling_on_passive_frame`
- the one where a full `egui_kittest` app receives clicks → first click selects, second click unselects  
  `Test: crates/sqyre-app/tests/minimal_toggle.rs::full_app_click_toggles_selected_and_click_again_restores`

## Out of scope

- Persistence/restart restoration; use `persisted-ui.md` later if added.
- Layout sweep, screenshot/docs goldens; add later with reviewed baselines.
- `SqyreApp` shell wiring; this base widget does not require app state.
- Platform/Windows-specific behavior; no `#[cfg]` or `#[ignore]` cases yet.
