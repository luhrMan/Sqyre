# Confirm prompts: when to ask, and one way to ask

## Story

Removing catalog entities or macros, and overwrite / migrate / restore, ask first through one confirm chrome with clear action verbs; Delete while typing never removes the selection; macro-tree actions stay one-key delete.

## Rules

### When to confirm

- Catalog / Data Editor deletes (program, entity, icon variant, mask image) confirm with an action verb (**Delete** / **Remove**) — never one-shot from the footer, context menu, or Delete key.
- Macro-list delete opens the same confirm (`Delete Macro`).
- Macro-tree **actions**: Delete removes the selection immediately (no confirm).
- Delete key must not remove a selection while a text field is focused, a popup/prompt owns keys, or the surface is not the top layer.
- Overwrite, migrate and restore prompts confirm too.

### How to confirm

- Every confirm is a `layout::show_prompt` (see [dialog-layout.md](dialog-layout.md)) — do not invent a second modal stack.
- Single-verb confirms (deletes, Data Editor **Overwrite** / overwrite variant) use `layout::confirm_prompt` (`confirm_cancel_row`) with that verb as the confirm label — never generic “Confirm”. Use `show_prompt` + `confirm_cancel_row` when the body needs more than a question.
- Multi-choice confirms (settings **Move data?** Yes/No, **Import backup?** Overwrite/Merge) use `confirm_choice_row`.
- `ConfirmKind::Destructive` marks the dangerous choice (red primary).
- Esc cancels; Enter activates the documented default choice (`enter_choice` / primary confirm) under the top-layer rules in [keyboard-focus.md](keyboard-focus.md).
- The Android screen-recording run gate uses the same rows: Enter continues/retries, and Esc cancels in Ask, Waiting, and Denied states.
- Title-bar close clears pending confirm state the same as Cancel.

## Examples

- the one where a single-verb confirm row receives Enter / Esc → Enter confirms and Esc cancels  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_cancel_row_enter_confirms_and_escape_cancels`
- the one where a choice row has `enter_choice` → Enter selects that index  
  `Test: crates/sqyre-ui/src/widgets/button_rows.rs::confirm_choice_row_enter_selects_enter_choice`
- the one where a Data Editor overwrite prompt is open → the confirm verb is **Overwrite**; Enter returns that overwrite and clears the prompt  
  `Test: crates/sqyre-ui/src/data_editor/dialogs.rs::draw_confirm_enter_confirms_overwrite`

## Out of scope

- Confirm footer geometry (see [dialog-layout.md](dialog-layout.md))
- Variant **name** prompts and other non-confirm editor modals
- A confirm before Disable (see [action-row-menu.md](action-row-menu.md))

## Implementation note (not acceptance criteria)

Data Editor: `request_delete_selected` / `PendingConfirm::{Delete*, Overwrite, OverwriteVariant}` → `EditorPrompts::draw_confirm`. Settings: `PendingConfirm::MoveData` / `RestoreBackup` in `settings/data.rs` via `confirm_choice_row`. Macro list: `pending_delete`. Tree: `tree_delete_key` / `tree_owns_delete` (immediate remove). Delete gating: `text_edit_focused`, `owns_delete_key`, `any_popup_open`. Shared keys: `poll_confirm_keys`.
