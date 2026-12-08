# Icon chrome portrays; accessible names explain

## Rules

- Icon-only actions expose an AccessKit / hover name (the wording the glyph replaces).
- Custom-painted interactive rows expose an accessible type/name label, not glyph-only silence.
- Static tip strings live in registries (`h::` / `ht::`); call sites do not hand-write static hover prose.

## Examples

- the one where an icon button is at rest → no chrome fill until hover  
  `Test: crates/sqyre-ui/src/widgets/controls.rs::icon_button_chrome_only_on_hover`
- the one where a list-choice row paints → it announces its label and whether it is the current choice  
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::row_announces_selected_state_and_label`


## Out of scope

- Tip sizing and elided-text disclosure (see [surface-sizing.md](surface-sizing.md))

## Implementation note (not acceptance criteria)

Prefer `Button::icon` / `help::label` / Phosphor / `VectorIcon`. Spacing uses egui defaults (see [`spacing-roles.md`](spacing-roles.md)).
