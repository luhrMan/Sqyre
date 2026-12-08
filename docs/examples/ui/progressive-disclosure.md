# Common path first; Advanced stays collapsed

## Rules

- Show the beginner / common controls first.
- Expert or rarely needed knobs live under `Advanced` (or a named feature group) — collapsed by default.
- Do not nest an Advanced group inside another disclosure.

## Examples

- the one where image-search edit opens → output and Wait mode are visible without expanding Advanced  
  `Test: crates/sqyre-app/tests/ui_interaction.rs::image_search_edit_shows_output_and_wait_without_advanced`


## Out of scope

- Settings search forcing Advanced open when a query hits a knob (see [settings-preferences.md](settings-preferences.md) — searchable)
- Brand / theme redesigns

## Implementation note (not acceptance criteria)

Use `layout::Disclosure::advanced` (or `Disclosure::new` for a named group; `tip_advanced` in the edit tip, `SettingsRows::advanced` in Settings — both build on it) — never raw `ui.collapsing` / `CollapsingHeader` for that role.
