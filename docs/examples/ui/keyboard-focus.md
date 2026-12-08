# Keyboard focus: which field and which layer get the keys

## Story

Keys go to the live top surface, and inside it to the field the user expects: a search-first surface types into its filter on open, Esc peels one thing at a time, Enter never fires behind a dialog or through a focused widget, and shortcuts never act under something that owns the keys.

## Rules

### Which layer

- Only the live top surface may handle Esc / Enter / in-panel activation keys.
- Closed foreground Areas may linger in egui’s layer order; that must not permanently block or steal keys from the surface underneath.
- Esc closes the topmost layer only — never a raw app-wide Escape consume that skips the stack.
- A shell shortcut (palette, zoom, clipboard / undo / Add Action chords, Delete on a selection) acts only when its surface is the top layer, no text field holds focus, and no prompt, popup or recorder is open. Shortcuts that change the macro also wait while a macro is running.

### Which field

- Every search field is `widgets::search_row`. When a surface’s main job is type-to-filter (picker, palette, panel list, searchable combo), its search field takes focus once when it appears — its first paint after a frame without it — not every frame. Surfaces do not re-arm this on open or close.
- A surface that stays open while its content is replaced (the next run prompt, Add Action after a pick) re-arms explicitly with `refocus_search`.
- `/` focuses the search of a window whose search takes shortcuts, unless another field there already has focus.
- The search field keeps focus while the query changes, including when the clear control appears or disappears.
- Mouse / click paths still work if focus moved away; type-to-filter is the default on open.
- Every `widgets::TextEdit` with a hint exposes that hint as its AccessKit name.

### Esc and Enter

- Esc goes back one step at a time: it clears a typed query, then closes the top surface, then, on a page with nothing open, returns to the macro page.
- Closing a prompt, tip or picker any way other than its confirm (Esc, ✕, title-bar close, Cancel) is the same as Cancel: nothing it was editing is kept. Recorders are the exception: macro-action capture treats Esc as stop, and the key / hotkey record prompt records Esc as a key ([recording-input.md](recording-input.md)).
- A Save-style or confirm button takes Enter only while it is enabled, its window is on top, and nothing in that window holds the keyboard. The YAML builder's Apply replaces the bound macro and is click-only.

## Examples

- the one where a search field appears → it focuses; shown again after losing focus → not refocused; hidden for a frame and shown again → it focuses  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::search_field_focuses_when_it_appears`
- the one where the add-action picker opens, then a row is picked → the search focuses, then clears and focuses again  
  `Test: crates/sqyre-ui/src/add_action.rs::search_focuses_when_picker_opens_and_reopens`
- the one where a searchable combo opens → search focuses once and keeps the query  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::searchable_combo_focuses_search_once_and_keeps_query`
- the one where `/` is pressed in a window whose search takes shortcuts → the search focuses, unless another field there has focus  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::search_shortcut_focuses_field_unless_another_field_has_focus`
- the one where settings search is typed through empty ↔ non-empty → the field keeps focus  
  `Test: crates/sqyre-ui/src/settings/mod.rs::search_keeps_focus_when_query_crosses_empty`
- the one where a hinted TextEdit paints (tag draft / DE header / search) → its AccessKit name is the hint  
  `Test: crates/sqyre-ui/src/widgets/fields/tests.rs::text_edit_hint_is_accesskit_name`
- the one where Esc is pressed in the command palette with a typed query → the query clears; Esc again closes  
  `Test: crates/sqyre-ui/src/command_palette.rs::escape_clears_query_before_closing`
- the one where Esc is pressed on Settings or the Data Editor → the macro page shows  
  `Test: crates/sqyre-app/src/app_shell/mod.rs::escape_leaves_settings_and_data_editor_for_the_macro_page`
- the one where Esc is pressed in Add Action with an empty filter → the picker closes  
  `Test: crates/sqyre-ui/src/add_action.rs::escape_on_an_empty_filter_and_close_button_close_the_picker`
- the one where a single-verb confirm row receives Esc → it cancels  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_cancel_row_enter_confirms_and_escape_cancels`
- the one where Ctrl+K, zoom, or Ctrl+A is pressed with a recorder open → the palette stays closed, scale is unchanged, Add Action stays closed, and clipboard / undo do not touch the tree; the same chords fire when every recorder is closed  
  `Test: crates/sqyre-app/src/ui_overlays/shortcuts.rs::shortcuts_do_not_fire_while_recorders_open`
- the one where the macro tree would own Delete, then a recorder opens → Delete is no longer owned  
  `Test: crates/sqyre-app/src/app_shell/macro_tree.rs::recorders_block_tree_delete`
- the one where Enter is pressed with Apply and Save both enabled → Apply ignores it, Save saves; a disabled Save ignores it  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::save_button_takes_enter_only_when_asked`
- the one where Enter reaches only the top window’s save/confirm path despite background focus  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::enter_saves_top_window_despite_background_focus`
- the one where a focused widget inside the window owns Enter → the footer does not double-fire  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::enter_does_not_save_while_widget_in_window_is_focused`

## Out of scope

- List ↑ / ↓ / Enter navigation and wrap (see [lists.md](lists.md))
- Context-menu keyboard open (see [nested-popups.md](nested-popups.md))
- Recording Esc and hotkey suspend (see [recording-input.md](recording-input.md))
- Which confirm choice Enter picks (see [confirms.md](confirms.md))

## Implementation note (not acceptance criteria)

Gate “may this surface take keys?” with `sqyre_ui::layout::focus_nav::is_top_layer`, not `top_layer_id(Foreground).is_none()`. Prefer `sqyre_ui::widgets::consume_escape` / `escape_clears`. Search focus: `search_row` → `focus_search_on_appear`; re-arm with `refocus_search`. Arrow focus is locked to the top window via `focus_nav::lock_to_window`. Custom controls that need keys must `request_focus()` on pointer down/click and paint a visible focus state — `ui.interact` does not opt in. Cookbook: `egui-interaction-testing` Pattern 4.
