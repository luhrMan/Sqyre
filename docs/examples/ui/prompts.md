# Prompts: one modal, when to ask, and verbs

## Story

Every blocking question is the same untitled modal prompt. Destroying or replacing saved data asks first, and the prompt's buttons name the action; edits that can still be undone or abandoned do not ask.

## Rules

- **One prompt.** Confirms, the key / hotkey record prompt, the permissions intro and the run gate are one kind of prompt: untitled (no title bar or ✕), the body says what it asks and ends in its button row. It blocks the rest of the window until it closes; there is no second modal stack.
- **When.** Anything that destroys or replaces saved data asks first: deleting a program, catalog entity, icon variant, mask image or macro, renaming onto a taken name, and overwrite, migrate (move data) and restore. Any other rename does not ask. It never goes through in one shot from a footer, context menu, or the Delete key. Edits that can still be undone or abandoned do not ask: macro-tree actions delete immediately (undo brings them back), and removing an atlas member only changes the unsaved draft. A delete, or a rename onto a taken name, also lists the references it changes ([entities.md](entities.md)).
- **Verbs, not "Confirm".** A single-choice confirm labels its button with the action (**Delete**, **Remove**, **Overwrite**) beside **Cancel**. A confirm with several outcomes names each (**Move data?** Yes / No; **Import backup?** Overwrite / Merge; a rename onto a taken name: Overwrite / Clear). The destructive choice is styled as dangerous.
- Enter activates the documented default choice. Esc and **Cancel** cancel ([keyboard-focus.md](keyboard-focus.md)).

## Examples

- the one where a prompt is open → a click on the window under it does nothing, and the prompt reports itself open so shell shortcuts wait ([keyboard-focus.md](keyboard-focus.md))  
  `Test: crates/sqyre-ui/src/layout/dialogs.rs::prompt_blocks_clicks_underneath`
- the one where a single-verb confirm row receives Enter / Esc → Enter confirms and Esc cancels  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_cancel_row_enter_confirms_and_escape_cancels`
- the one where a choice row has `enter_choice` → Enter selects that index  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_choice_row_enter_selects_enter_choice`
- the one where a Data Editor overwrite prompt is open → the confirm verb is **Overwrite**; Enter returns that overwrite and clears the prompt  
  `Test: crates/sqyre-ui/src/data_editor/dialogs.rs::draw_confirm_enter_confirms_overwrite`

## Out of scope

- Confirm footer geometry (see [surface-sizing.md](surface-sizing.md))
- Variant **name** prompts and other non-confirm editor modals
- A confirm before Disable (see [action-tree.md](action-tree.md))
