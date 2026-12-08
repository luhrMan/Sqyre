# Recording input

## Story

Macro-action, hotkey-chord, single-key, and screen-click capture each own their keys; macro hotkeys stay suspended until that capture finishes, and shell shortcuts stay quiet while a recorder is open.

## Rules

- Macro-action (`MacroRecordBridge` / `MacroRecordUi`): Esc **stops** capture. Esc is absent from the event list and from the review actions. Hotkeys stay suspended while capture is armed; Esc finish and Cancel both resume.
- Key and hotkey record are one prompt (`ChordRecordUi`; `ChordRecordTarget::Key` records one key). It shows the chord last pressed — the keys down when a key last went down; for `Key`, only that newest key — and releasing keys keeps it. **Save** records it (disabled until something was pressed); **Cancel** saves nothing. Every key, Esc and Enter included, is recordable: only the buttons act. Suspend lasts from open until Cancel, or after Save until the chord is released (`WaitingRelease`).
- Screen-click (`ScreenClickBridge`): Esc cancels the armed session (point, color, or search area) and yields no result. With `hide_app_during_recording`, the main window may hide while screen-click or macro-action capture is armed; `recording_suppresses_shell` then skips normal shell input. The overlay/grab owns the click (`set_grab_owns_input` also blocks hook clicks).
- Global shell shortcuts stay off while `chord_record` or `macro_record` is open: command palette (Ctrl+K), zoom, tree clipboard / add-action chords (`handle_shortcuts`), and Delete on the macro tree (`tree_owns_delete`).
- Overlay macro buttons are cleared and the quick-access fan snaps shut while `screen_click` or `macro_record_bridge` is armed.
- The record prompt is a `show_prompt`: no title bar, and it blocks the window while open.
  `Test: crates/sqyre-ui/src/layout/dialogs.rs::prompt_blocks_clicks_underneath`

## Examples

- the one where macro-action capture receives `a` then Esc → recording stops, the event list has no Esc, and the review actions include `a` but not Esc  
  `Test: crates/sqyre-hotkeys/src/macro_record.rs::records_keys_until_esc`  
  `Test: crates/sqyre-hotkeys/src/macro_record.rs::esc_stops_recording`  
  `Test: crates/sqyre-ui/src/record/macro_record/mod.rs::macro_record_esc_finishes_resumes_and_omits_esc`
- the one where macro-action capture is cancelled → hotkeys resume, the UI closes, and no events remain  
  `Test: crates/sqyre-ui/src/record/macro_record/mod.rs::macro_record_cancel_resumes_hotkeys`
- the one where ctrl then ctrl+a are held and released → the prompt keeps ctrl+a; Save returns it and hotkeys resume  
  `Test: crates/sqyre-ui/src/record/chord.rs::released_chord_is_kept_until_save`
- the one where Esc is pressed in the record prompt → it stays open and records `esc`; Cancel saves nothing and hotkeys resume  
  `Test: crates/sqyre-ui/src/record/chord.rs::esc_is_recorded_and_cancel_dismisses`
- the one where single-key record sees `a` then `b` held → only `b` is saved  
  `Test: crates/sqyre-ui/src/record/chord.rs::key_target_keeps_the_newest_key`
- the one where nothing was pressed → Save does nothing  
  `Test: crates/sqyre-ui/src/record/chord.rs::save_waits_for_a_key`
- the one where Save is clicked with `a` still down → hotkeys stay suspended until `a` is released  
  `Test: crates/sqyre-ui/src/record/chord.rs::saved_chord_waits_for_release`
- the one where screen-click is armed (point, color, or search area) and Esc is pressed → the session cancels with no point, color, or area  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::esc_cancels_armed_session`
- the one where hide-during-recording is on and screen-click or macro-action capture is armed → the main window hides and the shell suppresses normal input; disarm shows it again; the setting off leaves the window up  
  `Test: crates/sqyre-app/src/app_run.rs::armed_recording_may_hide_main_window`
- the one where the selection grab owns input → hook clicks stay blocked until explicitly allowed  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::grab_owns_input_flag_roundtrip`  
  `Test: crates/sqyre-hotkeys/src/screen_click.rs::allow_hook_clicks_keeps_grab_flag`
- the one where Ctrl+K, zoom, or Ctrl+A is pressed with a recorder open → the palette stays closed, scale is unchanged, and Add Action stays closed; the same chords fire when every recorder is closed  
  `Test: crates/sqyre-app/src/ui_overlays/shortcuts.rs::shortcuts_do_not_fire_while_recorders_open`
- the one where the macro tree would own Delete, then a recorder opens → Delete is no longer owned  
  `Test: crates/sqyre-app/src/app_shell/macro_tree.rs::recorders_block_tree_delete`
- the one where an enabled overlay button exists and screen-click or macro-action capture is armed → the hosted button list is cleared and the quick-access fan closes  
  `Test: crates/sqyre-app/src/ui_overlays/shortcuts.rs::armed_recording_clears_overlay_buttons`
- the one where Android screen-pick loupe chrome is defined → corner/stroke come from the `sqyre_ui::theme` `RADIUS_*` / `STROKE_*` scales (loupe side/zoom stay named tool policy)  
  `Test: crates/sqyre-ui/src/screen_pick.rs::loupe_chrome_uses_theme_scales`
- the one where recording coords HUD chrome is defined → min width comes from `FLOATER_MIN_COMPACT` and stroke from the `sqyre_ui::theme` stroke scale; pads are named local constants (flip hysteresis stays named placement policy)  
  `Test: crates/sqyre-ui/src/record/hud.rs::hud_chrome_uses_shared_tokens`


## Out of scope

- Wait / move / tap / snap thresholds (Settings → Recording; runtime)
- Wayland / X11 grab implementation and overlay drawing
- Layer-stack Esc / Enter (see [keyboard-focus.md](keyboard-focus.md))

## Implementation note (not acceptance criteria)

Shared modal: `sqyre_ui::record::chord::ChordRecordUi` on `layout::show_prompt`, `sqyre_ui::widgets::confirm_cancel_buttons`. Shell gate: `ui_overlays::handle_shortcuts` and `tree_owns_delete`. Window hide: `update_recording_visibility` (`hide_app_during_recording`) and `recording_suppresses_shell` (early return in `SqyreApp::ui` while hidden and still armed). Overlay gate: `sync_macro_overlay` syncs an empty button list when `screen_click` or `macro_record_bridge` is armed. Grab ownership: `ScreenClickBridge::set_grab_owns_input` / `block_hook_clicks`, polled from `RecordingOverlay`. Capture overlay chrome: `overlay_chrome` (`HAIRLINE`, `PANEL_CORNER`, underlay) is shared by the Android loupe bar and the recording coords HUD; loupe side/zoom and HUD flip hysteresis stay surface policy.
