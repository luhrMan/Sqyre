# Surfaces: what opens, what gets the keys, and what asks first

## Story

Everything that opens over a page is one of four kinds of surface, each an egui container working the way egui makes it work: how it opens, closes, stacks, blocks and sizes is egui's, and a map does not restate it. What Sqyre decides is which kind a thing is, which surface and field get the keys, when a change asks first, and what every control tells a screen reader.

## Rules

### Kinds

| Kind | Opened by | Closes on |
|------|-----------|-----------|
| Tooltip | hovering help, elided text, or an action (its view tip), or holding a finger on it | the pointer leaving, or the finger lifting |
| Popup | a choice, a suggestion list, a row menu (right-click, a held finger, or Shift+F10 on a focused row), or a button of the action tree's bottom toolbar ([shell.md](shell.md)) | a pick, Esc, its button, a press outside it and its children; one that holds a form stays through picks made in it |
| Prompt | a command that asks first, a recorder | its buttons |
| Window | a node deeper than the right panel | Esc, ✕ |

- A finger is held once it has rested on one place for longer than a tap, 0.8 seconds. Holding it on a button shows the button's tip and does not press the button.
- A tooltip never pins: clicking what it describes selects that thing, and its form shows where the page puts it.
- An action's form is not a surface: it shows in the page's right panel ([shell.md](shell.md)). Every field's picker is a popup from the field's button.
- Every surface keeps clear of the window's edges, by a twentieth of the window's width at its left and right and a twentieth of its height at its top and bottom, wherever what it hangs from stands and wherever it is dragged; only a submenu or a tooltip of the left bar stands nearer the left edge, against the bar ([layout.md](layout.md)), and such a tooltip stays level with its icon however near the bottom that is. One that would be larger than what is left scrolls.
- Opening a popup, prompt or window closes every other one that is open, except the one it was opened from inside of. This holds for what opens by itself too: a run's Prompt and the hotkey chooser close a waiting question, which cancels it. A tooltip opens nothing and closes nothing.
- When another page shows, whatever asked for it (a tab, the palette, the overlay hub, an overlay button's menu), every surface of the page it leaves closes first, and coming back does not reopen them. Loading the library again closes them too.

### Keys

- Only the top surface handles Esc, Enter and its own keys. A recorder is the top surface while it is open, so every key, Esc included, is its to record ([recording-input.md](recording-input.md)).
- Esc goes back one step: it clears a typed query, then closes the top surface (a picker closes at once, whatever is typed in its search), then, on a page with nothing open, returns to the macro page.
- Closing a prompt or window any way but its confirm is Cancel: nothing it was editing is kept. A form's popup is no prompt: closing it asks about what it did not save ([fields.md](fields.md#saving)).
- A shell shortcut (zoom, clipboard, undo, Add Action, Delete on a selection) acts only when no text field holds focus and no prompt, popup or recorder is open. The palette toggle (Ctrl/Cmd+K) is the exception to the focus half of that gate: it also acts while a text field holds focus, so the palette closes from its own search field; a prompt, the chooser or a recorder still blocks it. A shortcut that changes the macro also waits while a macro runs ([shell.md](shell.md)).
- A surface whose job is type-to-filter (a picker, the palette, a searchable choice) focuses its search when it appears; one that stays open while its content is replaced (the next run prompt) focuses it again.
- `/` focuses the search of a page whose search takes shortcuts, unless another field there has focus.
- A Save or confirm button takes Enter only while it is enabled, its surface is on top, and no widget in it holds the keyboard. The YAML builder's Save is click-only.

### Prompts

- Every blocking question is one untitled prompt: its body says what it asks and ends in its buttons.
- Anything that destroys or replaces saved data asks first: deleting a macro, program, program entity or icon variant; renaming onto a taken name; overwrite and restore. So does anything that would lose unsaved edits, with **Save**, **Discard** and **Cancel** ([fields.md](fields.md#saving)); that question waits behind any other prompt. A finished macro recording asks before it is added ([recording-input.md](recording-input.md)). Nothing else asks: other renames, and edits undo or Cancel can take back (a deleted action, a removed atlas member), do not. A delete, or a rename onto a taken name, lists the references it changes ([entities.md](entities.md)). A prompt whose ways to go ahead need explaining has a section for each, titled as its button, with a bullet for each thing it does.
- A button names its action (**Delete**, **Overwrite**; **Overwrite** / **Clear** for a taken name; **Overwrite** / **Merge** for an import; **Save** / **Discard** for unsaved edits; **Overwrite** / **Reload** for a macro that changed under its YAML), never "Confirm" — as its accessible name and hover tooltip, since every button is icon-only ([layout.md](layout.md)). The destructive one is tinted danger-red. Enter picks the default; Esc and **Cancel** cancel. Esc pressed while another key is down is part of a chord (the failsafe) and does not cancel. Esc does nothing in a finished recording's prompt ([recording-input.md](recording-input.md)).

### Text that does not fit

- A name or label that does not fit is cut short, and hovering it shows the whole text in a tooltip. A long option or row is cut short too; it never widens its popup, list or panel or adds a sideways scrollbar.

### Accessible names

- A control that shows a glyph instead of words (icon buttons, form field icons, page tabs, drag grips) has an accessible name and a tooltip in the words the glyph replaces. An icon button shows its frame only on hover.
- A disabled icon button's tooltip says why it is disabled, where there is a reason to give, and otherwise the words its glyph replaces.
- A row or field Sqyre paints itself names its kind, its label and whether it is selected.
- A text field with a hint has the hint as its accessible name.
- A control's tooltip text is the same wherever the control appears.

## Examples

### Kinds

- the one where a tooltip, choice, form, row menu, prompt or window hangs from a corner or the middle of a large and a small window, holding a line or far too many → each stays a twentieth of the window clear of every edge
  `Test: crates/sqyre-ui/src/test.rs::every_surface_stays_clear_of_the_windows_edges`
- the one where a window is dragged past the bottom right corner, then past the top left → it stops a twentieth short of the edges
  `Test: crates/sqyre-ui/src/test.rs::a_dragged_window_stays_clear_of_the_edges`
- the one where an action's form shows → it sits in the right panel, panel-safely and unclipped, never as a surface over the page
  `Test: crates/sqyre-ui/src/test.rs::derived_places_show_panel_safely_in_any_declaration_order`
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::form_rows_fit_the_window`
- the one where a tree popup, Logs, the palette, the chooser, a key recorder, a delete confirm, a finished recording's prompt, a taken-name prompt or a run's Prompt is open and any other of them opens → only the new one is open, and the one it closed is cancelled
  `Test: crates/sqyre-app/src/surfaces/tests.rs::opening_any_surface_closes_the_one_that_was_open`
- the one where the window picker is open and the palette opens, or the other way round → only the new one is open
  `Test: crates/sqyre-app/src/surfaces/tests.rs::the_window_picker_and_the_palette_close_each_other`
- the one where a key recorder, or a choice list, is opened from inside the Hotkey popup → the popup stays open under it
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_surface_opened_from_inside_another_keeps_it`
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_choice_opened_inside_a_popup_keeps_it`
- the one where Logs is open and a list row's menu opens, then Logs opens again → each closes the other
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_row_menu_and_the_apps_surfaces_close_each_other`
- the one where a run reaches a Prompt while its Logs are followed, or while a delete waits for its answer → Logs closes, the delete is cancelled, and neither comes back once the Prompt is gone
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_run_prompt_closes_logs_and_cancels_a_waiting_delete`
- the one where a shared hotkey fires while a rename onto a taken name waits → the chooser opens and the rename is cancelled
  `Test: crates/sqyre-app/src/surfaces/tests.rs::the_hotkey_chooser_closes_a_waiting_rename`
- the one where a surface of the Macros page is open and another page shows → it closes first, and coming back reopens none
  `Test: crates/sqyre-app/src/surfaces/tests.rs::leaving_a_page_closes_its_surfaces_and_coming_back_reopens_none`
- the one where a surface of the page is open and the library is loaded again → it closes
  `Test: crates/sqyre-app/src/surfaces/tests.rs::loading_the_library_again_closes_what_was_open`
- the one where a tree popup and Logs are open and the overlay hub's New Point or New Search Area, or a button's Open Settings, is picked → both close, and the page that shows lists the rows of the tab it landed on; an open key recorder is cancelled the same way
  `Test: crates/sqyre-app/src/overlay/tests.rs::overlay_navigation_leaves_the_page_as_its_tabs_do`
  `Test: crates/sqyre-app/src/overlay/tests.rs::overlay_navigation_cancels_an_open_key_recorder`
- the one where a macro's name does not fit its list → the row is cut short there, its whole name stays its accessible name, and hovering it shows the whole name
  `Test: crates/sqyre-app/src/macros/list/tests.rs::a_long_list_row_is_cut_short_and_hover_shows_it_whole`
- the one where a row's name is far too long for its list, with and without an icon → the row stays one line, no wider than the list
  `Test: crates/sqyre-ui/src/widgets/list.rs::a_cut_row_stays_one_line_inside_its_width`
- the one where a tooltip's anchor is hovered, clicked, then left → the tip shows on hover, clicking does not pin it, and it is gone once the pointer leaves
  `Test: crates/sqyre-ui/src/test.rs::tooltip_surface_shows_on_hover`
- the one where a finger taps a button, then is held on it, then lifts → the tap presses it and shows no tip, holding shows its name, and lifting takes the name away without a press
  `Test: crates/sqyre-ui/src/test.rs::holding_a_finger_on_a_button_shows_its_name`
- the one where a finger is held on an action in the tree, then lifts → the action's menu opens and stays open
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::holding_a_finger_on_an_action_opens_its_menu`

### Keys

- the one where a macro recording and a point pick both wait on Esc → the first Esc finishes the recording and the second cancels the pick; a prompt surface meanwhile takes the typing its field holds
  `Test: crates/sqyre-bridges/src/router/tests.rs::esc_goes_to_the_first_taker`
  `Test: crates/sqyre-ui/src/test.rs::prompt_surface_shows_takes_typing_and_closes_with_its_state`
- the one where Esc is pressed on the Settings page with nothing open → it returns to the macro page
  `Test: crates/sqyre-app/src/tests.rs::esc_on_a_page_with_nothing_open_returns_to_the_macros_page`
- the one where the macro search holds "wheat", then the Settings and program searches hold typed queries, and Esc is pressed on each page in turn → each press clears that page's query and stays on the page, and the next Esc on Settings (query empty) returns to the macro page
  `Test: crates/sqyre-app/src/tests.rs::esc_clears_the_page_list_query_before_leaving_the_page`
  `Test: crates/sqyre-ui/src/test.rs::a_search_sorts_from_its_magnifier`
- the one where a delete confirm is cancelled, or a confirm prompt is closed without confirming → nothing it was editing is kept
  `Test: crates/sqyre-app/src/confirms/tests.rs::delete_asks_before_it_commits`
  `Test: crates/sqyre-ui/src/test.rs::confirm_prompt_emits_confirm_and_close`
- the one where Ctrl+Esc, then Esc alone, is pressed at a delete confirm, a taken-name prompt, the hotkey chooser or a run's Prompt → Ctrl+Esc leaves it open, and Esc alone cancels it
  `Test: crates/sqyre-app/src/surfaces/tests.rs::a_lone_esc_cancels_a_prompt`
  `Test: crates/sqyre-ui/src/test.rs::confirm_prompt_emits_confirm_and_close`
- the one where Farm is renamed onto Bake's held name and Enter is pressed at the Overwrite/Clear prompt → Overwrite is chosen and the rename lands
  `Test: crates/sqyre-app/src/confirms/tests.rs::renaming_a_macro_onto_a_taken_name_asks_and_enter_overwrites`
- the one where Ctrl+Z, then Delete, is pressed while the macro search field holds focus → neither shortcut acts; the change stays undoable and no delete confirm opens
  `Test: crates/sqyre-app/src/tests.rs::shell_shortcuts_wait_behind_a_focused_field_but_the_palette_toggle_does_not`
- the one where Ctrl+K is pressed while the macro search field holds focus → the palette opens anyway, and pressing it again closes the palette from its own search field
  `Test: crates/sqyre-app/src/tests.rs::shell_shortcuts_wait_behind_a_focused_field_but_the_palette_toggle_does_not`
- the one where the command palette opens → its search holds focus, ready to type
  `Test: crates/sqyre-app/src/palette/tests.rs::palette_search_is_focused_when_it_appears`
- the one where a run prompt is answered and the next prompt replaces it on the same surface → the new prompt's first answer field holds focus again, untouched
  `Test: crates/sqyre-app/src/run/tests.rs::a_replaced_run_prompt_focuses_its_answer_again`
- the one where `/` is pressed with no field holding focus → the page's search takes focus; with a button or a tree row focused it does too; with a field holding focus, the slash goes to that field instead
  `Test: crates/sqyre-ui/src/test.rs::slash_focuses_the_search_unless_a_field_holds_focus`
- the one where the YAML builder holds an edited document and Enter is pressed in it → nothing is saved, and the edit stays
  `Test: crates/sqyre-app/src/macros/builders/tests.rs::yaml_save_ignores_enter`
- the one where a confirm prompt shows with nothing focused, then again with its Cancel button focused → Enter confirms the first, and belongs to Cancel in the second
  `Test: crates/sqyre-ui/src/test.rs::confirm_prompt_emits_confirm_and_close`
- the one where an action's form and the Delays popup over it both hold unsaved edits, and Delete, Ctrl+A, then Enter are pressed → neither shortcut acts, and Enter saves the popup, not the form
  `Test: crates/sqyre-app/src/macros/meta/tests.rs::a_tree_popup_takes_the_shortcuts_and_enter`
- the one where an action form is dirty and Enter is pressed with the action's name holding focus, then with the keyboard free → the focused press saves nothing, the free press saves the form
  `Test: crates/sqyre-app/src/macros/actions/tests.rs::enter_saves_a_dirty_form_when_no_field_holds_the_keyboard`

### Accessible names

- the one where the pointer hovers a glyph-only toolbar button → a tooltip shows the words the glyph replaces, as its accessible name already does
  `Test: crates/sqyre-ui/src/test.rs::icon_button_hover_tooltip_says_the_controls_own_words`
- the one where a self-painted row is selected, beside one that is not → both rows name the same kind and their labels, and only the selected one's accessible state says it is selected
  `Test: crates/sqyre-ui/src/test.rs::self_painted_row_names_its_kind_label_and_selection`
- the one where two different glyph buttons are hovered in turn → each tooltip says that button's own words, the same words its accessible name carries
  `Test: crates/sqyre-ui/src/test.rs::icon_button_hover_tooltip_says_the_controls_own_words`
- the one where no macro is selected and the disabled Run is hovered → its tooltip reads "Select a runnable macro"
  `Test: crates/sqyre-app/src/tests.rs::the_disabled_run_button_says_why`
- the one where a disabled button is hovered, on its own and in an area that is all disabled → each tooltip says its reason
  `Test: crates/sqyre-ui/src/test.rs::a_disabled_icon_buttons_tooltip_says_why`
- the one where a search field is empty, then typed into → its hint shows in the field and stays its accessible name
  `Test: crates/sqyre-ui/src/test.rs::a_hinted_field_is_named_by_its_hint`

## Out of scope

- List keys, order and filters (see [lists.md](lists.md))
- Spacing, sizes and section headers (see [layout.md](layout.md))
