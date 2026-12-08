# Icons portray; accessible names explain

## Story

Every control that shows a glyph instead of words, and every custom-painted row or field, tells a screen reader and a hover what it is, in the words the glyph replaces.

## Rules

- Icon-only controls (buttons, page tabs, Data Editor tabs, drag grips) expose an AccessKit / hover name: the wording the glyph replaces. Icon buttons show chrome only on hover.
- Custom-painted interactive rows expose an accessible type / name label and their selected state, not glyph-only silence.
- A text field with a hint exposes that hint as its AccessKit name.
- Static tip strings live in registries (`h::` / `ht::`); call sites do not hand-write static hover prose.

## Examples

- the one where an icon button is at rest → no chrome fill until hover  
  `Test: crates/sqyre-ui/src/widgets/controls.rs::icon_button_chrome_only_on_hover`
- the one where a list-choice row paints → it announces its label and whether it is the current choice  
  `Test: crates/sqyre-ui/src/widgets/list_choice.rs::row_announces_selected_state_and_label`
- the one where an action row's drag grip paints → it is labeled for AccessKit / hover  
  `Test: crates/sqyre-ui/src/tree/chrome.rs::paint_action_row_grip_exposes_drag_label`
- the one where a hinted TextEdit paints (tag draft / DE header / search) → its AccessKit name is the hint  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::text_edit_hint_is_accesskit_name`

## Out of scope

- Tip sizing and elided-text disclosure (see [surface-sizing.md](surface-sizing.md))

## Implementation note (not acceptance criteria)

Prefer `Button::icon` / `help::label` / Phosphor / `VectorIcon`. The drag grip's name is `ht::ACTION_ROW_DRAG`. Spacing uses egui defaults (see [`spacing-roles.md`](spacing-roles.md)).
