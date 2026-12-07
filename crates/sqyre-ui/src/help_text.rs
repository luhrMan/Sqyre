//! Static hover/tooltip strings for app chrome outside the action editor.
//!
//! Action-editor field help has its own registry in
//! [`crate::help`] (`h::`); this module is the same idea for
//! window, panel, picker, and shared-widget tooltips so the strings live in
//! one place instead of being inlined at each control. Dynamic tips
//! (`format!`, state-dependent text) stay inline at the call site.
//!
//! Convention: `ht::CONST`, one short sentence per string, grouped by surface.

// --- Number or variable fields ---

/// Appended to a number-or-variable field's hover help.
pub(crate) const NUM_OR_VAR_SWITCH: &str = "Right-click to switch between a number and a variable.";
/// Menu entry: show the numeric stepper.
pub(crate) const NUM_OR_VAR_NUMBER: &str = "Edit as a number.";
/// Menu entry when the current text is not a plain number.
pub(crate) const NUM_OR_VAR_NUMBER_REPLACE: &str = "Replace this with a number.";
/// Menu entry: show the variable text field.
pub(crate) const NUM_OR_VAR_VARIABLE: &str = "Edit as a variable or expression.";

// --- Action edit tooltip ---

/// Close button on the pinned action editor.
pub(crate) const EDIT_TIP_CLOSE: &str = "Close the editor without saving";

// --- Action logs ---

/// Copy button in the logs header.
pub(crate) const LOGS_COPY_FILTERED: &str = "Copy the filtered log lines";
/// Item row: opens the per-item detail view.
pub(crate) const LOGS_ITEM_STEPS: &str = "Click to view processing steps and where it was found";
/// Detail view navigation.
pub(crate) const LOGS_PREV_ITEM: &str = "Previous item (←)";
/// Detail view navigation.
pub(crate) const LOGS_NEXT_ITEM: &str = "Next item (→)";
/// Context screenshot thumbnail.
pub(crate) const LOGS_ZOOM_TIP: &str = "Click to zoom — wheel zooms, drag pans";
/// Zoom view reset (0 is the keyboard shortcut).
pub(crate) const LOGS_FIT_VIEW: &str = "Fit image in viewport (0)";

// --- Data editor ---

/// Mask upload button on the coordinate form.
pub(crate) const ED_UPLOAD_IMAGE: &str = "Replace this mask with a PNG from disk.";
/// Mask remove-image icon on the Masks form.
pub(crate) const ED_REMOVE_MASK_IMAGE: &str =
    "Delete the PNG and use shape geometry instead. Image mask mode hides shape fields while a PNG is on disk.";
/// Window pick control on the program form.
pub(crate) const ED_PICK_WINDOW: &str = "Pick window…";
/// Context menu on a disabled list row.
pub(crate) const ED_ROW_DISABLED: &str = "Disabled — right-click to enable.";
/// Split-pane divider.
/// Record floater on the point preview — arm a one-click X/Y capture.
pub(crate) const ED_REC_POINT: &str = "Click on screen to capture X/Y";
/// Record floater on the search-area preview — arm a two-click area capture.
pub(crate) const ED_REC_AREA: &str = "Two clicks: opposite corners of the area";
/// Collections form: icon that shows the saved capture on hover.
pub(crate) const ED_COLLECTION_IMAGE: &str =
    "Saved example of what this area usually shows — hover to preview";
/// Collections form: no PNG on disk yet.
pub(crate) const ED_COLLECTION_IMAGE_MISSING: &str =
    "No saved example yet — capture with the camera";
/// Collections form: re-capture from the tied search area.
pub(crate) const ED_REPLACE_COLLECTION_IMAGE: &str = "Capture a saved example of this search area";
/// Record floater on the capture-region preview — arm a two-click capture.
pub(crate) const ED_REC_CAPTURE: &str = "Two clicks: opposite corners of the capture region";
/// Record floater on the Match Check preview — arm a two-click area capture.
pub(crate) const ED_REC_SEARCH: &str = "Two clicks: opposite corners of the search area";
/// "Add running programs" icon right of the data-editor search toggle.
pub(crate) const ED_ADD_ALL_PROGRAMS: &str =
    "Add every program with an open window that has an icon, named after its process. Programs already in the list are skipped.";

// --- Prompt builder ---

/// Generate button for the AI prompt draft.
pub(crate) const PROMPT_GENERATE: &str = "Build a schema-aware prompt for an external AI tool";
/// Copy the generated prompt to the clipboard.
pub(crate) const PROMPT_COPY: &str = "Copy prompt";
/// Validate pasted AI YAML before import.
pub(crate) const PROMPT_VALIDATE: &str = "Validate pasted YAML";
/// Import button for pasted YAML.
pub(crate) const PROMPT_IMPORT: &str = "Decode, validate, and add as a new macro";

// --- Macro recording review ---

/// Toggle controlling whether copied/saved steps are also cataloged.
pub(crate) const REC_SAVE_CATALOG: &str = "Save into catalog on Copy / Save selected";
/// Recorded click coordinates.
pub(crate) const REC_SCREEN_X: &str = "Screen X (physical pixels)";
/// Recorded click coordinates.
pub(crate) const REC_SCREEN_Y: &str = "Screen Y (physical pixels)";

// --- YAML builder ---

/// Check YAML against the macro schema.
pub(crate) const YAML_VALIDATE: &str = "Validate YAML";
/// Discard edits and reload the tree's current macro.
pub(crate) const YAML_RELOAD_TREE: &str = "Reload from Tree";
/// Restore the saved draft that no longer matches the tree.
pub(crate) const YAML_RESTORE_DRAFT: &str = "Restore Draft";
/// Import as a new macro.
pub(crate) const YAML_IMPORT_NEW: &str = "Add this YAML as a new macro";
/// Import over the selected macro.
pub(crate) const YAML_IMPORT_REPLACE: &str = "Replace the selected macro with this YAML";

// --- Permissions ---

/// Refresh button in the desktop panel.
pub(crate) const PERM_REFRESH: &str =
    "Re-run capability checks (portal dialogs may appear on Wayland).";
/// Open the OS shortcut settings for a hotkey conflict.
pub const PERM_SHORTCUT_SETTINGS: &str =
    "Open your desktop's shortcut settings to choose the keys that run your macros.";
/// Share-screen button under Wayland.
pub const PERM_PORTAL_PICKER: &str =
    "Open the desktop portal picker to choose which screens Sqyre can capture.";
/// Revoke the saved portal grant.
pub const PERM_FORGET_GRANT: &str =
    "Stop capturing and forget the saved portal grant. Sqyre will ask again the next time it needs screen access.";

// --- Pickers ---

/// Zoom view reset (no keyboard shortcut here).
pub(crate) const PICK_FIT_VIEW: &str = "Fit image in viewport";
/// Select-all toggle above a filtered grid.
pub(crate) const PICK_SELECT_ALL: &str =
    "Select all visible items, or deselect all if all visible are selected";
/// Screen-pick retry using the previous app.
pub(crate) const PICK_RETAKE_APP: &str = "Switch to the previous app and take a new picture of it";
/// App dropdown when no previous screen has been saved.
pub(crate) const PICK_CHOOSE_APP: &str = "Choose which app to take a screenshot of";

// --- Overlay panel ---

// --- Macro tree ---

/// Trailing grip on an action row — drag here (or the type icon) to reorder.
pub(crate) const ACTION_ROW_DRAG: &str = "Drag to reorder.";

// --- Macro list ---

/// Row context menu.
pub(crate) const MLIST_ROW_OPTIONS: &str = "Right-click for options.";
/// Search field hover.
pub(crate) const MLIST_SEARCH_TIP: &str =
    "Filter by macro name or tag. ↑↓ moves the selection, Enter edits it.";

// --- Toolbar ---

/// Command palette button.
pub(crate) const TB_PALETTE: &str = "Command palette (Ctrl+K)";

// --- Variables panel ---

/// Declared-variable row context menu.
pub(crate) const VARS_ROW_MENU: &str = "Right-click to edit or remove.";

// --- Shared widgets ---

/// Magnifier icon on the shared search field.
pub(crate) const FIELD_SEARCH: &str = "Search";
/// Tag chip in reorderable lists.
pub(crate) const TAG_CHIP_ORDER: &str = "Drag to reorder. Right-click for options.";
/// Tag chip on the action include/exclude picker.
pub(crate) const TAG_CHIP_TOGGLE: &str =
    "Click to toggle include/exclude. Right-click for more options.";

// --- Settings: macro run ---

/// Logs window entry cap.
pub(crate) const SET_LOG_CAP: &str =
    "Per-action cap for the Logs window; the oldest entries are dropped past it.";
/// Highlight the running action's tree row.
pub(crate) const SET_RUN_ROW_HL: &str = "Scroll and tint the tree row of the action running now.";
/// Gold click marker on the desktop.
pub(crate) const SET_CLICK_MARKER: &str =
    "During a run, a gold square briefly appears around each mouse press on the desktop (Click actions and Navigate selects).";
/// Release held keys/buttons on run end.
pub(crate) const SET_RELEASE_KEYS: &str =
    "When enabled, any key or mouse button still held from Down/hold actions is released when the macro finishes, stops, or errors.";
/// Overlay stop behavior.
pub(crate) const SET_OVL_STOP: &str =
    "While a macro is running, pressing an overlay button stops it. When off, a busy button lets the click through.";
/// Include overlay buttons in search captures.
pub(crate) const SET_CAPTURE_BUTTONS: &str =
    "When on, Image Search, Find Pixel, and OCR captures include the buttons. When off, the buttons stay hidden for the whole macro so those captures see the screen underneath.";
/// Button visibility while Sqyre is focused.
pub(crate) const SET_BUTTONS_FRONT: &str =
    "When off, buttons hide while the Sqyre window is in front. When on, General buttons stay on top of Sqyre. Buttons for another app still show only while that app is in front. Placing a button in the Overlay editor still shows it.";
/// Edge quick-access hub enable.
/// While-loop safety budget.
pub(crate) const SET_WHILE_BUDGET: &str =
    "While safety budget: used when a While action has max_iterations ≤ 0. Prevents runaway loops.";
/// Run Macro nesting cap.
pub(crate) const SET_RUN_DEPTH: &str =
    "Maximum nested Run Macro calls (including the top-level macro). Cycles are always rejected.";
/// Hide Sqyre windows while recording.
pub(crate) const SET_HIDE_ON_RECORD: &str =
    "When enabled, Sqyre windows are hidden before the desktop snapshot used by recording.";
/// Sync hotkey tags to the focused program's macro tags.
pub(crate) const SET_HOTKEY_TAGS: &str =
    "When enabled, focusing a Program sets the hotkey tag selection to that program's macro tags, including its name. Hotkeys turn off when no Program owns focus. When disabled, tag selection is manual only (macro list headers).";
/// Stop variant matching on first hit.
pub(crate) const SET_VARIANT_STOP: &str =
    "When enabled, stop trying later icon variants after one hits on the same search (or collection cell). Disable to match every variant.";
/// Image search duplicate distance.
pub(crate) const SET_DEDUP_PX: &str =
    "Image search close-match distance: ignore duplicate matches within this many pixels.";

// --- Settings: sound ---

/// Completion cue.
pub(crate) const SET_FINISH_CUE: &str =
    "Plays a short cue when a top-level macro run completes successfully.";
/// Add/delete cues.
pub(crate) const SET_ADD_DEL_CUES: &str =
    "Plays short cues when macros, actions, or data-editor entities are added or deleted.";
/// Cue volume slider.
pub(crate) const SET_CUE_VOLUME: &str = "Volume for finish and add/delete cue sounds.";

// --- Settings: data location & backups ---

/// Flatpak host-folder picker.
pub(crate) const SET_HOST_FOLDER: &str =
    "Opens a folder picker (portal grant). Select your host ~/.sqyre folder, or its parent (Home). For a permanent Flatpak permission you can also run:\nflatpak override --user --filesystem=~/.sqyre:create com.sqyre.app";
/// Reset to the Flatpak sandbox path.
pub(crate) const SET_FLATPAK_RESET: &str =
    "Clear the custom path and return to the private Flatpak data directory (~/.var/app/com.sqyre.app/.sqyre).";
/// Automatic backup toggle.
pub(crate) const SET_AUTO_BACKUP: &str =
    "Periodically zip the data directory into the backups folder when Sqyre is running.";
/// Backup interval.
pub(crate) const SET_BACKUP_HOURS: &str = "Hours between automatic backups while Sqyre is open.";
/// Backup retention cap.
pub(crate) const SET_BACKUP_KEEP: &str =
    "Oldest managed sqyre-backup-*.zip files are deleted beyond this count.";

// --- Settings: updates ---

/// Check-on-startup toggle.
pub(crate) const SET_UPDATE_CHECK: &str =
    "Queries GitHub Releases for a newer Sqyre build when the app starts.";
/// "Check now" button.
pub(crate) const SET_UPDATE_NOW: &str = "Query GitHub Releases for a newer build.";

// --- Settings: appearance ---

/// Icon-only program headers.
pub(crate) const SET_ICON_HEADERS: &str =
    "When a program has a process icon, list headers show only the icon with the child count on the right (name on hover). Macro list tag headers attached to a program's Macro tags do the same.";
/// Keep empty program headers in lists.
pub(crate) const SET_KEEP_HEADERS: &str =
    "In the Data Editor lists, keep a header for every program even when it has nothing on that tab (for example, no items or no points).";
/// Main-window outline.
pub(crate) const SET_WIN_OUTLINE: &str =
    "Show a thin gold outline around the edge of the main window.";
/// OS title bar / decorations.
pub(crate) const SET_WIN_DECORATIONS: &str = "Show the system title bar around the main window. When off, drag the top bar to move, double-click it to maximize, and grab the window edges to resize.";
/// Run button glow.
pub(crate) const SET_RUN_GLOW: &str =
    "Show a green glow around the Run button when a macro is ready to run; it pulses while hovered.";
/// Preview desktop outline.
pub(crate) const SET_PREVIEW_OUTLINE: &str =
    "While an image preview tooltip is open, draw a gold box on the desktop at the point or search area it shows. Find markers pinned from the Logs window still outline.";
/// Font size.
pub(crate) const SET_FONT_SIZE: &str = "Base text size for labels, buttons, and form fields.";
/// UI scale.
pub(crate) const SET_UI_SCALE: &str =
    "Scale padding, icons, and other non-text UI elements relative to the display's own scale (1.0 = default). Ctrl+`+`/`-` adjusts it anywhere; Ctrl+`0` resets.";
/// Accent color picker.
pub(crate) const SET_ACCENT: &str =
    "Gold accent used for focused outlines, the Run glow, and overlay button defaults.";
/// UI font family.
pub(crate) const SET_FONT_FAMILY: &str =
    "Text font for the interface. Monospace uses the code font for everything.";
/// Monospace font size.
pub(crate) const SET_MONO_SIZE: &str =
    "Text size for code/YAML editors (and the whole interface when the font family is Monospace).";

// --- Settings: application ---

/// Idle screen-capture suspend.
pub(crate) const SET_SUSPEND_CAPTURE: &str =
    "After the screen sits still, Wayland screen sharing sleeps. The next capture shows a loading icon while it wakes. Turn this off to keep sharing ready.";
/// Shown while a slept screen-share stream is waking for a capture.
pub(crate) const CAPTURE_WAKE: &str = "Waking screen capture…";
/// Diagnostic log toggle.
pub(crate) const SET_DIAG_LOG: &str =
    "Append detailed diagnostics to diag.log in the data folder (same as SQYRE_DIAG=1). Helps troubleshoot capture and input problems.";
/// Memory log toggle.
pub(crate) const SET_MEM_LOG: &str =
    "Sample process memory to mem.log in the data folder (same as SQYRE_MEM=1).";
/// Memory sample interval.
pub(crate) const SET_MEM_INTERVAL: &str = "Milliseconds between memory samples.";
/// Close-to-tray toggle.
pub(crate) const SET_CLOSE_TO_TRAY: &str =
    "Closing the window hides Sqyre in the system tray instead of quitting. Use Quit from the tray menu to exit.";
/// Start minimized toggle.
pub(crate) const SET_START_MINIMIZED: &str =
    "Start with the window hidden in the system tray instead of shown.";
/// Launch-on-login toggle.
pub(crate) const SET_AUTOSTART: &str =
    "Install a desktop autostart entry so Sqyre launches when you log in.";
/// Restore last macro toggle.
pub(crate) const SET_LAST_MACRO: &str =
    "Re-select the macro that was selected when Sqyre last closed.";

// --- Settings: playback defaults ---

/// Click marker duration.
pub(crate) const SET_CLICK_FLASH_MS: &str =
    "How long the click marker stays on the desktop, in milliseconds.";
/// Cursor restore toggle.
pub(crate) const SET_RESTORE_CURSOR: &str =
    "Move the mouse cursor back to where it was when the macro run ends.";
/// Default key/mouse delays for new macros.
pub(crate) const SET_DEFAULT_DELAYS: &str =
    "Delay after each key press / mouse action assigned to macros created from now on. Existing macros keep their own delays.";
/// Logged image size cap.
pub(crate) const SET_LOG_IMAGE_EDGE: &str =
    "Largest edge (pixels) for annotated images saved into the action log. Smaller values save memory.";
/// Reset saved action defaults.
pub(crate) const SET_RESET_ACTION_DEFAULTS: &str =
    "Forget the per-type default actions saved in the Add Action picker (right-click a tile there to edit them).";
/// Default trigger for new macro hotkeys.
pub(crate) const SET_DEFAULT_TRIGGER: &str =
    "Whether a new macro's hotkey fires on key press or on release.";
/// Panic/stop key.
pub(crate) const SET_PANIC_KEY: &str =
    "Key that stops a running macro (pressed alone, with no modifiers). Clear it to disable.";
/// Hotkey-while-running policy.
pub(crate) const SET_RETRIGGER: &str =
    "What pressing a running macro's hotkey does: ignore it, stop the run, or restart the macro.";

// --- Settings: recording ---

/// Recording wait threshold.
pub(crate) const SET_REC_WAIT: &str =
    "Pauses at least this long are written into the recording as Wait actions.";
/// Recording move distance.
pub(crate) const SET_REC_MOVE: &str =
    "Mouse moves shorter than this many pixels are dropped between recorded clicks.";
/// Recording tap cutoff.
pub(crate) const SET_REC_TAP: &str =
    "Press-and-release shorter than this is recorded as a click; longer becomes down/up.";
/// Recording snap radius.
pub(crate) const SET_REC_SNAP: &str =
    "Recorded clicks within this many pixels of a saved catalog point reuse that point.";

// --- Settings: sound files ---

/// Custom finish sound file.
pub(crate) const SET_FINISH_FILE: &str =
    "MP3 played when a macro finishes. Empty uses the built-in sound.";
/// Custom add sound file.
pub(crate) const SET_ADD_FILE: &str =
    "MP3 played when items are added. Empty uses the built-in sound.";
/// Custom delete sound file.
pub(crate) const SET_DELETE_FILE: &str =
    "MP3 played when items are deleted. Empty uses the built-in sound.";

// --- Settings: backup folder ---

/// Backup destination folder.
pub(crate) const SET_BACKUP_DIR: &str =
    "Folder that receives automatic and manual backup zips. Empty uses <data folder>/backups.";

// --- Settings: updates ---

/// Update check interval.
pub(crate) const SET_UPDATE_INTERVAL: &str =
    "Hours between automatic update checks while Sqyre is running. 0 checks once per launch.";
/// Prerelease update toggle.
pub(crate) const SET_UPDATE_PRERELEASE: &str =
    "Offer beta and release-candidate builds in addition to stable releases.";
