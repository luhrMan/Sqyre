# Settings: preferences are saved and searchable; permissions show what is needed

## Story

A preference the user changes is saved once it settles and comes back next time, and a setting can be found by the everyday words for it. Settings → Permissions shows which permissions are still needed and what revoke does to portal rows.

## Rules

### Saved and searchable

- **Saved** — Changing a preference (checkbox, sort, scale, …) persists and restores on the next open/session. A save that fails says so on the surface that made the change ("Failed to save {what}: …" on its status line); a save with no surface (last selected macro, …) goes to the log. Nothing drops the error.
- **Saved only when settled** — Preferences and side-panel open state are written on a user gesture or an explicit settled lifecycle event — never by unconditional per-frame writes. The file is written in the background, so nothing on screen waits for the disk, and changes close together are written once. What still waits is written before Sqyre quits, makes a backup or restores one. Window geometry and panel widths are kept by the window framework's own storage and written on its periodic save and at exit.
- **The rewritten file has a new shape** — The new settings file's wire keys are its own; keys from the pre-rewrite file are not read (there is no compatibility shim), so a copied pre-rewrite file's preferences take the new defaults. The unusable-value rule above applies within the new shape.
- **Searchable** — A filter finds settings and sections by everyday keywords and reveals what it matches the way every list filter does ([lists.md](lists.md)): the sections are its groups, and so are the titled groups of settings in them. The other settings are hidden, and so are the other action types in Action defaults.
- The search also looks in a setting's help, for the query as it is typed. A section found only by its keywords shows whole.
- The search never opens or closes a side panel. A match among the advanced settings shows in the right panel; when there is none in the middle, the middle says where it is.
- A section opened from elsewhere (an update's notes, an overlay button's menu) drops the search.
- Spacing density is compact, normal, or spacious. It remaps the theme's space steps ([layout.md](layout.md)) and is saved with the other appearance preferences.

- The settings for new macros and new buttons fill each one made after them, and change none made before.

### Action defaults

- Action defaults lists the action types that have fields to set as Add action does ([action-tree.md](action-tree.md#add-action)), in sections by category and with their icons on their category's colour, and shows the selected type's fields as new actions of that type start: all but its name and the actions inside it. An edit is kept at once, like any setting, and changes no action made before. A click or a tap on empty space of the types unselects the type, and the right panel asks for one. The settings sections keep the one selected section.
- A type whose default is not the blank one says so in the list, and Reset to blank makes it blank again. A default that could not be loaded again is reported and not kept.

### Appearance

- UI scale multiplies the whole interface, the main window and the on-screen buttons alike. Ctrl/Cmd with + (or =) and - change it by a tenth and with 0 set it back to 1, everywhere but while keys are being recorded.
- The font setting puts all text in the monospace font. An action colour that is empty, or is not a colour, is the built-in one.
- Line wrapping is on at first: text boxes of several lines break a line that does not fit. With it off they scroll sideways ([layout.md](layout.md)).
- The accent colours the whole app: the window border, section titles, lines, what is selected or under the pointer, the toolbar's shield, the window and tray icons, the Quick Access Hub, overlay buttons with no colour of their own with their menus and tips, and the marks on the desktop. Each of these can have a colour of its own in Settings; one that is empty, or is not a colour, follows the accent. Status colours and action colours do not follow it.
- With the window border on, as it is at first, a thin rounded line in its colour runs just inside the main window's edge.
- With the title bar off, the window's edges resize it, the toolbar moves it (a double click maximizes it), and the toolbar's right end has minimize, maximize and close.
- Open panels on hover, on at first, opens the closed right panel when the pointer rests on its strip for half a second, and pops out the left panel when it rests on its icons for a fifth of a second; off, only a click opens either ([layout.md](layout.md)).

### Panic key

- **Unknown names say so** — The panic key row shows an error ("Unknown key "xyz": record a key or turn it off") until the user records a key or turns it off.

### Backups

- A backup is one archive of the whole data folder: the library, its images and the settings. Older backups, the trash, the logs and the optional downloads are not in it. Data has buttons to make one now, to restore one and to choose the folder they are kept in, and says when the last one was made.
- With scheduled backups on, one is made whenever the interval has passed since the last, also while the window is hidden, but not during a run. Only the newest are kept, as many as the setting says. One that fails says why and is tried again an hour later.
- Restoring asks for an archive, checks it, then asks how: **Merge** adds it to what is there, the archive's winning where both have something of one name; **Replace all** puts it in place of everything. Both take the archive's settings, except where this computer keeps its backups and when it last made one.
- An archive that is not a backup, or whose library or settings do not load, changes nothing, and neither does a restore that cannot finish. What a restore replaces stays in the trash like anything deleted. Undo does not reach past a restore.

### Updates

- With the setting on, Sqyre looks for a newer release once each launch, or whenever the interval has passed since the last look. Data has a button to look now, and says which version runs and what was found. A look that fails says why there and nowhere else, and is tried again an hour later.
- A newer release is offered in the status line, below any problem; Later closes the offer, and Data keeps it. Nothing is downloaded until the user says so.
- What's new is readable before installing: the offer opens Data, which lists what each version brings, newest first, from the running one up to the one found. With nothing newer found, Data lists what the running version brings, with or without a network. Notes that are not the ones the release was signed with are refused, and so is the update.
- On Linux an update replaces the AppImage Sqyre itself runs from, and the desktop's launcher starts that one. A Sqyre started by another program's AppImage leaves that program's file alone.
- An installed update is used from the next start. Restart Sqyre quits and starts it at once; not during a run.
- A copy that cannot replace itself says why instead: a Flatpak, a development build, Android.

### Optional downloads

- Text recognition, which OCR reads with, and the colour emojis are not part of Sqyre: each is downloaded when the user installs it here, and can be removed again, but not during a run. What a download holds is checked before it is used. One that fails says why.
- Without a network the files can be downloaded elsewhere and added here one at a time, whatever they are named. A file that is none of them is refused.
- While text recognition is not installed, every OCR action is marked with an error, in its macro's row and in the tree, and a click on the mark opens this section. A run ends at its first OCR action with the same error, and the same click ([search-detection.md](../runtime/search-detection.md)). Installing it clears them.
- While the colour emojis are not installed, emojis are drawn like the text around them, and as a box where no font has them ([fields.md](fields.md)).
- Backups leave both out, and a restore leaves them in place.

### Logging

- Logging has a checkbox for each type of line Sqyre writes to the terminal it was started from, in groups by what they are about. A change counts at once. Lines written before the settings are read always show.
- The types that repeat, during a run or all the time, start off; the others start on.
- A failure shows in the terminal whatever its type.
- The diagnostic log file has every line, whatever is ticked. Its own setting, in General, says whether it is written.

### Permissions

- Default state is not-running / not-all-granted until probes say otherwise.
- Permissions are grouped by what they let Sqyre do, in this order: see the screen, control the device, hotkeys and recording, run controls. A group with nothing to show has no title, whether the platform has no such permission or "Only needed" hides them all.
- "Only needed" filtering counts rows that still require action.
- Revoking portal permission marks related rows as needed again.
- On Android the permissions are screen recording, the accessibility service and notifications. Each has a button that opens the system prompt or settings page that grants it; a page that cannot open says why. Screen recording that is already running has no button.
- On Android, screen recording that has not started counts as asked when needed, not as needed: a run that needs it asks. Denied or stopped, it is needed.
- On Android the permissions are checked again whenever Sqyre returns to the front or screen recording starts or stops, with Settings open or not.

## Examples

- the one where Image Search's default is given tolerance 0.5 → the next one starts at 0.5; after Reset to blank, the next is blank  
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::a_new_action_starts_as_the_default_of_its_type`
- the one where that tolerance is set back by hand → the type is blank again, with nothing to reset  
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::a_default_like_the_blank_one_is_not_kept`
- the one where the settings search is given "image search", and once it is cleared Run macro's default is given a macro → Action defaults stays and lists Image Search without Run macro, its form has no Name, and the macro is picked in the form's place  
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::a_default_is_edited_and_its_reference_picked_in_settings`
- the one where Action defaults shows with Image Search selected → the types stand under their categories in Add action's order, → selects OCR, ← goes back, and ↑ goes on into Mouse & Keyboard  
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::the_types_stand_under_their_categories`
- the one where Image Search's default is selected and empty space of the types is clicked → none is selected, the right panel asks for one, and Action defaults stays
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::a_click_on_empty_space_unselects_the_action_type`
- the one where General is selected and empty space of the settings sections is clicked → General stays selected
  `Test: crates/sqyre-app/src/settings/tests.rs::a_click_on_empty_space_of_the_settings_sections_keeps_the_selection`
- the one where the default saved for Wait is a Press → it is reported, and the new Wait is blank  
  `Test: crates/sqyre-app/src/settings/action_defaults/tests.rs::a_saved_default_that_does_not_read_is_reported_and_the_action_is_blank`
- the one where the new-button size is 40 and the icon colour #102030 → a new button has both, and no border colour of its own; with the settings untouched it is the usual one  
  `Test: crates/sqyre-persist/src/settings/overlay.rs::a_new_button_takes_the_settings_and_untouched_ones_change_nothing`
- the one where Ctrl+= is pressed twice, Ctrl+0, then Ctrl+- nine times → 1.1, 1.2, 1, and no lower than 0.5  
  `Test: crates/sqyre-app/src/settings/tests.rs::zoom_shortcuts_edit_the_ui_scale`
- the one where the wait colour is #102030, the detection colour nonsense, the font monospace, line wrapping and the title bar off and the scale 99 → each shows, the detection colour is the built-in one and the scale is 2.5  
  `Test: crates/sqyre-app/src/settings/tests.rs::the_look_follows_the_appearance_settings`  
  `Test: crates/sqyre-ui/src/shell.rs::zoom_font_and_title_bar_follow_the_look`
- the one where the accent is #285ae6, and then each themed part in turn #102030, then "nonsense" → every part is the accent but the one with its own colour, and with "nonsense" that one is too  
  `Test: crates/sqyre-app/src/settings/tests.rs::every_part_follows_the_accent_unless_it_has_its_own_colour`  
  `Test: crates/sqyre-theme/src/palette.rs::a_parts_own_colour_reaches_what_it_draws`
- the one where the window border is on, then turned off → one rounded line runs around the window, then none  
  `Test: crates/sqyre-ui/src/window_frame.rs::the_window_border_is_a_rounded_line_at_the_edge_while_it_is_on`  
  `Test: crates/sqyre-app/src/settings/tests.rs::the_look_follows_the_appearance_settings`
- the one where Open panels on hover starts on, is turned off, then on → resting on the right strip opens the panel, then only a click does, then resting does again  
  `Test: crates/sqyre-app/src/settings/tests.rs::open_panels_on_hover_picks_what_opens_a_closed_panel`
- the one where the title bar is turned off → the toolbar has Minimize, Maximize and Close window, and a press at the window's corner resizes it both ways  
  `Test: crates/sqyre-app/src/settings/tests.rs::the_toolbar_has_the_windows_buttons_while_the_title_bar_is_off`  
  `Test: crates/sqyre-ui/src/window_frame.rs::a_window_edge_resizes_that_way_and_a_corner_both`
- the one where Back up now is pressed, a macro is added and a setting changed, and that backup is restored with Replace all → the macro is gone and the setting is back  
  `Test: crates/sqyre-app/src/backups/tests.rs::restoring_asks_how_and_brings_back_macros_and_settings`
- the one where daily backups are turned on → one is made at once, none 23 hours later, and one at 24  
  `Test: crates/sqyre-app/src/backups/tests.rs::a_backup_is_made_when_due_and_not_before`
- the one where the backups folder cannot be written → Data says why, and the backup is tried again later  
  `Test: crates/sqyre-app/src/backups/tests.rs::a_failed_backup_says_so_and_waits_before_trying_again`
- the one where four backups are made and two are kept → the two newest are left, and other files in the folder  
  `Test: crates/sqyre-persist/src/backup/tests.rs::only_the_newest_backups_are_kept`
- the one where the user keeps backups inside the data folder, and has a part installed → a backup holds neither, and a restore leaves both there  
  `Test: crates/sqyre-persist/src/backup/tests.rs::a_backup_holds_the_data_and_none_of_the_folders_that_stay`
- the one where a backup with "farm" and "New" is merged into a library with "Farm" and "Solo" → Farm is the backup's, New is added, Solo stays  
  `Test: crates/sqyre-persist/src/backup/tests.rs::merging_prefers_the_archive_and_keeps_the_rest_under_its_own_spelling`
- the one where everything is replaced → the old images are in the trash, and the backups folder is still this computer's  
  `Test: crates/sqyre-persist/src/backup/tests.rs::overwriting_keeps_what_it_replaced_in_the_trash_and_this_machines_settings`
- the one where the archive has no library, a broken one, broken settings, or a file that would land outside the data folder → nothing changes  
  `Test: crates/sqyre-persist/src/backup/tests.rs::an_archive_that_is_no_backup_changes_nothing`
- the one where a file cannot be moved halfway through a restore → everything is put back  
  `Test: crates/sqyre-persist/src/backup/tests.rs::a_restore_that_cannot_finish_puts_everything_back`
- the one where Sqyre stays open for weeks, then the interval is set to 24 hours → one look, then one a day  
  `Test: crates/sqyre-app/src/updates/tests.rs::updates_are_looked_for_once_a_launch_or_as_often_as_the_setting_says`
- the one where there is no network → Data says so, no problem shows, and an hour later it looks again  
  `Test: crates/sqyre-app/src/updates/tests.rs::a_check_that_fails_is_quiet_and_tried_again_an_hour_later`
- the one where 3.1.0 is found and installed, and Restart is pressed during a run, then after it → refused; then Sqyre quits and the new one starts  
  `Test: crates/sqyre-app/src/updates/tests.rs::an_update_is_offered_then_installed_then_started_after_quitting`
- the one where 3.1.0 is found and What's new is pressed → Data lists what 3.1 brings; nothing is installed and the offer stays  
  `Test: crates/sqyre-app/src/updates/tests.rs::whats_new_is_read_before_an_update_is_installed`
- the one where 3.0.4 finds 3.2.1 → the notes of 3.2, 3.1 and 3.0 show; 3.1.6 found by 3.1.0 shows 3.1's  
  `Test: crates/sqyre-app/src/changelog.rs::an_update_over_several_versions_shows_the_notes_of_each`
- the one where the changelog was changed after the release was signed → it is refused  
  `Test: crates/sqyre-update/src/lib.rs::a_changelog_the_signed_checksums_do_not_name_is_refused`
- the one where the offer is closed, and the one in a Flatpak → Data still offers it; Data says where updates come from and never looks  
  `Test: crates/sqyre-app/src/updates/tests.rs::a_closed_notice_stays_closed_and_a_copy_that_cannot_update_never_asks`
- the one where the downloaded file is changed before it is installed → it is refused and the old one stays  
  `Test: crates/sqyre-update/src/lib.rs::apply_rejects_staged_payload_swapped_after_download`
- the one where Sqyre runs from its AppImage, then as a plain program started from another app's AppImage → the update is for its AppImage, then never for the other app's  
  `Test: crates/sqyre-update/src/lib.rs::an_appimage_is_ours_only_when_we_run_from_its_mount`
- the one where the probe finds one permission needed and one granted → the Permissions nav row warns, both rows show, and "Only needed" hides the granted one  
  `Test: crates/sqyre-app/src/settings/permissions/tests.rs::permissions_section_rows_and_only_needed`
- the one where a screen permission is granted and an input one is needed → each sits under its own group title, no title shows for the empty groups, and "Only needed" drops the screen group with its row  
  `Test: crates/sqyre-app/src/settings/permissions/tests.rs::permissions_group_by_purpose`
- the one where the page a row's button opens is not there → the page says so  
  `Test: crates/sqyre-app/src/settings/permissions/tests.rs::permission_fix_button_reports_a_page_that_cannot_open`
- the one where Android's screen recording was denied, accessibility is off and notifications are on → the first two are needed, and each row sits in its group with its own button  
  `Test: crates/sqyre-probe/src/android_rows.rs::each_row_sits_in_its_section_and_offers_its_fix`
- the one where Android's screen recording has not started → it is asked when needed, not needed  
  `Test: crates/sqyre-probe/src/android_rows.rs::recording_not_started_is_asked_when_needed`
- the one where an Android permission cannot be read → it is unknown and says why  
  `Test: crates/sqyre-probe/src/android_rows.rs::a_failed_check_is_unknown_and_says_why`
- the one where the portal grants are revoked → the portal rows are needed again, the rest untouched  
  `Test: crates/sqyre-app/src/settings/permissions/tests.rs::revoke_marks_portal_rows_needed`
- the one where the settings search is given an everyday word for a setting → only the section holding it stays, with the selection moved there
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_search_and_reload`
- the one where the settings search is given "volume", then "sound", then "window" → Sound shows its volume alone, then all of Sound shows, then Appearance shows its Window group without the UI scale
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_search_hides_the_settings_it_does_not_find`
- the one where the right panel is closed and the settings search is given "diagnostic" → the panel stays closed, and the middle says the setting found is in the advanced settings; Data asked for by an update's notes then shows whole
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_search_leaves_the_right_panel_closed_on_an_advanced_match`
- the one where the settings search is given "tray" → a help text that only holds those letters apart is no match
  `Test: crates/sqyre-ui/src/widgets/list.rs::a_sentence_matches_only_the_whole_query`
- the one where spacing density is set to compact and the settings file is loaded again → the density is still compact
  `Test: crates/sqyre-persist/src/settings/mod.rs::spacing_density_saves_and_loads`
- the one where the settings file cannot be written and a preference changes → the change reports "Failed to save settings: …" instead of dropping the error
  `Test: crates/sqyre-app/src/settings/tests.rs::settings_save_failure_is_reported`
- the one where the loop limit is set to 5, 6 and 7 at once → none is written while the UI waits, then the file holds 7
  `Test: crates/sqyre-app/src/core/tests.rs::changes_close_together_are_written_once_in_the_background`
- the one where a setting changes and Sqyre quits at once → the change is there at the next start
  `Test: crates/sqyre-app/src/settings/tests.rs::quitting_writes_the_settings_that_still_wait`
- the one where a pre-rewrite settings file holds flat `loop_limit: 5` and `panic_key: F9` → every preference takes its new default; the old keys are not read
  `Test: crates/sqyre-persist/src/settings/mod.rs::pre_rewrite_keys_are_not_read`
- the one where `panic_key` holds "nonsensekey" → its row reads 'Unknown key "nonsensekey": record a key or turn it off'
  `Test: crates/sqyre-app/src/settings/tests.rs::unknown_panic_key_row_says_so`
- the one where Settings → Permissions opens before any probe reports → it says "No permission data yet" and nothing shows granted
  `Test: crates/sqyre-app/src/settings/permissions/tests.rs::permissions_default_to_nothing_granted_until_probed`
- the one where a macro has an OCR action and text recognition is not installed → its row and the action are marked; a click on the mark opens Optional downloads, and installing it there clears the marks
  `Test: crates/sqyre-app/src/parts/tests.rs::a_macro_that_reads_text_is_marked_until_text_recognition_is_installed`
- the one where a run ended at such an action → its error's mark opens Optional downloads, and goes once text recognition is installed
  `Test: crates/sqyre-app/src/parts/tests.rs::a_run_that_cannot_read_says_where_to_install_it_until_it_is`
- the one where the colour emojis are installed without a network, then added from a file, then removed → it says why not; emojis have colours; they have none
  `Test: crates/sqyre-app/src/parts/tests.rs::a_part_that_cannot_be_downloaded_says_why_and_can_be_added_from_a_file`
- the one where Remove is pressed during a run → the part stays
  `Test: crates/sqyre-app/src/parts/tests.rs::nothing_is_removed_during_a_run`
- the one where the emoji font is added under another name, and then another file → it is installed; the other is refused
  `Test: crates/sqyre-app/src/parts/tests.rs::a_file_is_put_in_place_by_what_it_holds`
- the one where Modifier keys is ticked in Logging → its lines show in the terminal, and Input frames' still do not  
  `Test: crates/sqyre-app/src/settings/tests.rs::a_log_type_ticked_in_settings_shows_in_the_terminal`
- the one where the settings are untouched → the types that repeat are off  
  `Test: crates/sqyre-persist/src/settings/logging.rs::the_types_that_repeat_start_off`
- the one where a type is hidden and the diagnostic log is on → the terminal still shows its failures, and the file has its lines  
  `Test: crates/sqyre-ports/src/diag/tests.rs::diag_writes_only_where_and_when_asked`

## Out of scope

- First-run permissions intro wizard chrome (shell lifecycle)
- Which shell layout state persists (see [shell.md](shell.md))
- Catalog / program data persistence
- Advanced placement (see [layout.md](layout.md))
- Brand / theme redesigns
