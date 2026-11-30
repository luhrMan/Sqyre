//! Concise hover help for action editor fields.
//!
//! One short sentence per setting. Empty string means no description.
//! Field labels are semantic icons ([`label`]) whose tooltip is the field
//! `name`; the paired widget carries the description via [`tip`].

use eframe::egui;

/// Apply hover text when `help` is non-empty.
pub fn tip(resp: egui::Response, help: &str) -> egui::Response {
    if help.is_empty() {
        resp
    } else {
        resp.on_hover_text(help)
    }
}

/// Semantic icon standing in for a field's text label. Hovering shows the
/// field `name` so the icon always identifies what it labels; the field's
/// description lives on the paired widget via [`tip`]. The icon's accessible
/// name is `name`.
///
/// Put it in [`crate::widgets::pair_labeled`] (field helpers already do) so the
/// glyph and the control share one frame.
pub fn label(ui: &mut egui::Ui, icon: &str, name: &str) -> egui::Response {
    let resp = ui
        .add(egui::Label::new(egui::RichText::new(icon)).sense(egui::Sense::hover()))
        .on_hover_text(name);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, name.to_string()));
    resp
}

// --- Shared / common ---

pub const NAME: &str = "Optional label shown in the tree.";

// --- Wait ---

pub const WAIT_TIME: &str = "Pause duration in milliseconds before the next action.";

// --- Click ---

pub const CLICK_BUTTON: &str =
    "Click a region on the mouse: left, right, middle (wheel), or scroll (body).";
pub const CLICK_STATE: &str = "Up = release; Down = press; Tap = press and release in one action.";

// --- Key ---

pub const KEY: &str = "Key name (e.g. enter, ctrl, a). Use Record to capture.";
pub const KEY_STATE: &str = "Up = release; Down = press; Tap = press and release in one action.";

// --- Type ---

pub const TYPE_TEXT: &str = "Text to type character by character. Supports {var} refs.";
pub const TYPE_DELAY: &str = "Milliseconds between each character.";

// --- Move ---

pub const MOVE_POINT: &str = "Target point from the Data Editor (program~name). Required to run.";
pub const MOVE_SMOOTH: &str = "Animate the cursor instead of teleporting.";
pub const MOVE_SMOOTH_LOW: &str = "Minimum smooth-move duration in seconds.";
pub const MOVE_SMOOTH_HIGH: &str = "Maximum smooth-move duration in seconds.";
pub const MOVE_SMOOTH_DELAY: &str =
    "Milliseconds between smooth-move steps (Linux). Windows uses a fixed 10 ms step.";

// --- Wait (timed / continue key) ---

pub const WAIT_TIMING: &str = "Sleep for a duration, or wait until you press a continue key.";
pub const WAIT_CONTINUE_MESSAGE: &str = "Message logged while waiting for the continue key.";
pub const WAIT_CONTINUE_KEYS: &str = "Keys that resume the macro (one chord per line).";
pub const WAIT_PASS_THROUGH: &str = "Let the continue key also reach the focused app.";

// --- Prompt ---

pub const PROMPT_MESSAGE: &str = "Optional heading shown above the questions while the macro runs.";
pub const PROMPT_ADD_QUESTION: &str = "Add another question. Right-click a question to remove it.";
pub const PROMPT_LABEL: &str = "Label shown next to this question in the run dialog.";
pub const PROMPT_VAR: &str = "Variable that receives the answer.";
pub const PROMPT_KIND: &str =
    "What to ask for: free text, or a catalog point, search area (with optional cells), items, or atlas.";

// --- Focus window ---

pub const FOCUS_TITLE: &str = "Window title to match (substring).";
pub const FOCUS_PROCESS: &str = "Executable path of the process that owns the window.";
pub const FOCUS_PREVIOUS: &str = "Go back to the window or app that was in front before this macro's last Focus Window step. Running it again switches back.";

// --- Run macro ---

pub const RUN_MACRO: &str = "Macro to run inline as a subroutine.";

// --- Set variable ---

pub const SET_VAR: &str = "Variable name to assign.";
pub const SET_VALUE: &str =
    "Plain text, {ref}, or a math expression. Use f(x) to insert functions.";
pub const SET_FX: &str = "Insert a math function, constant, or operator.";
pub const SET_ADD_ASSIGNMENT: &str =
    "Add another variable assignment. Right-click an assignment to remove it.";

// --- Save variable ---

pub const SAVE_VAR: &str = "Variable whose value is written out.";
pub const SAVE_DEST: &str = "File path, or clipboard to copy.";
pub const SAVE_APPEND: &str = "Append to the file instead of overwriting.";
pub const SAVE_NEWLINE: &str = "Add a newline after the value when appending.";

// --- Loop ---

pub const LOOP_COUNT: &str = "How many times to run child actions (number or {var}).";
pub const LOOP_JUMP_MODE: &str =
    "Break exits the innermost loop; Continue skips to its next iteration.";

// --- While / If ---

pub const MATCH_ALL: &str = "All clauses must pass. Uncheck to require any one.";
pub const MAX_ITERATIONS: &str = "Hard stop for While (0 = use the default limit).";
pub const CLAUSE_LEFT: &str =
    "Left side of the comparison (text, {var}, or expression). Spaces are allowed in text.";
pub const CLAUSE_OP: &str = "Comparison operator.";
pub const CLAUSE_RIGHT: &str =
    "Right side of the comparison (text, {var}, or expression). Spaces are allowed in text.";
pub const CLAUSE_ADD: &str = "Add another condition clause. Right-click a clause to remove it.";

// --- For each row ---

pub const FOREACH_START: &str = "First row to process (1-based).";
pub const FOREACH_END: &str = "Last row to process (empty = through the end).";
pub const FOREACH_SOURCE: &str = "List text, {var}, or a file path when Is file is set.";
pub const FOREACH_OUTPUT: &str = "Variable that receives the current cell each row.";
pub const FOREACH_IS_FILE: &str = "Treat Source as a path and read lines from that file.";
pub const FOREACH_SKIP_BLANK: &str = "Skip empty lines in the source.";
pub const FOREACH_ADD_SOURCE: &str =
    "Add another column source. Right-click a source to remove it.";
pub const FOREACH_CELLS: &str =
    "Search-area cells to visit (1×1, row-major). A filled block or individual cells. Sets CellX/CellY and Cell Bounds vars.";

// --- Detection shared ---

pub const SEARCH_AREA: &str =
    "Screen region to scan (from the Data Editor). New actions default to a centered 25% square.";
pub const WAIT_MODE: &str =
    "Once = single try; Until appears / Until disappears = silent poll then one branch.";
pub const WAIT_LOOP_MODE: &str =
    "Advanced: run the then-branch each pass until found / while found (caps via Max iterations).";
pub const WAIT_SECONDS: &str = "How long to keep retrying (seconds). Required for wait modes.";
pub const WAIT_INTERVAL: &str = "Milliseconds between detection retries.";
pub const WAIT_MAX_ITER: &str = "Cap on repeat-as-loop iterations (0 = default 100).";
pub const OUT_X: &str = "Variable that receives the match X coordinate.";
pub const OUT_Y: &str = "Variable that receives the match Y coordinate.";
pub const ORDER_GROUPING: &str =
    "How multiple matches are grouped before ordering (Image Search, OCR occurrences, clustered Find Pixel).";
pub const ORDER_HORIZONTAL: &str = "Left-to-right or right-to-left among matches.";
pub const ORDER_VERTICAL: &str = "Top-to-bottom or bottom-to-top among matches.";
pub const ELSE_BRANCH: &str =
    "Child actions under Else run when the condition is false (If) or the target is not found. Disable hides this folder and keeps those actions.";

// --- Image search ---

pub const IS_ITEMS: &str = "Template images to find (from the Data Editor).";
pub const IS_TARGET_TAGS: &str =
    "Include (+) or exclude (−) catalog item tags. An item must match every + tag and none of the − tags (exact names, all programs). Click +/− on a chip to toggle.";
pub const IS_SEARCH_SORTING: &str =
    "Primary order for searching and displaying Items. Dragging an item switches Sort by to Manual.";
pub const IS_SORT_THEN: &str =
    "Secondary order within each Sort by group (e.g. Tags then Name A→Z).";
pub const IS_TAG_PRIORITY: &str =
    "When Sort by is Tags: drag chips to set priority. Unmatched items keep Then-order at the end.";
pub const IS_TOLERANCE: &str =
    "How close a match must be to count as a hit. Higher scores are better; values are usually between 0 and 1.";
pub const IS_TOLERANCE_SQDIFF: &str =
    "How different the screen can be from the template and still count as a hit. Lower scores are better; 0 is a perfect match.";
pub const IS_METHOD: &str =
    "How Sqyre scores a match. Default (recommended) works for most cases. Difference methods treat lower scores as better.";
pub const IS_BLUR: &str = "Blur radius applied before matching (reduces noise).";
pub const IS_MATCH_SCALE: &str =
    "Percent of the search area used for matching. 100% is full resolution; lower values shrink the search and template together (can help noisy or large areas).";
pub const IS_PLANE_FLIP: &str =
    "Mirror the template before searching. Horizontal flips left↔right; Vertical flips top↔bottom; Both does both. Use a second Image Search if you also need the upright template.";

// --- OCR ---

pub const OCR_TARGET: &str =
    "Text that must appear for the branch to run. Empty = always read once at search center. Multiple occurrences each run the branch.";
pub const OCR_OUTPUT: &str = "Variable that receives the recognized text.";
pub const OCR_MATCH: &str =
    "How the target must match recognized words. Exact = whole words only; Contains = a word may hold the target inside it; Loose fragment = clipped reads still hit; Regex = target is a regular expression.";
pub const OCR_CASE_SENSITIVE: &str =
    "Match letter-for-letter casing. Off folds both sides to lowercase.";
pub const OCR_BLUR: &str = "Blur radius before OCR.";
pub const OCR_MIN_THRESHOLD: &str =
    "Darkest pixels to keep before reading text (0–255). Raise to drop dim noise.";
pub const OCR_RESIZE: &str = "Scale factor applied to the region before OCR.";
pub const OCR_GRAYSCALE: &str = "Convert the region to grayscale before OCR.";
pub const OCR_OTSU: &str = "Auto-pick a black/white cutoff so text stands out before reading.";
pub const OCR_INVERT: &str =
    "Swap light and dark after the cutoff (for light text on dark backgrounds).";

// --- Find pixel ---

pub const PIXEL_COLOR: &str =
    "Target hex color (RRGGBB). Nearby matching pixels are clustered into one hit each; Match order applies. Use Record to sample the screen.";
pub const PIXEL_TOLERANCE: &str = "Allowed per-channel color distance from the target.";

// --- Navigate Select ---

pub const NAV_PROGRAM: &str = "Program whose Atlas this navigator uses.";
pub const NAV_ATLAS: &str = "Atlas name within the program (search areas and points).";
pub const NAV_CHORD_UP: &str = "Hotkey that moves selection up.";
pub const NAV_CHORD_DOWN: &str = "Hotkey that moves selection down.";
pub const NAV_CHORD_LEFT: &str = "Hotkey that moves selection left.";
pub const NAV_CHORD_RIGHT: &str = "Hotkey that moves selection right.";
pub const NAV_CHORD_SELECT: &str = "Hotkey that confirms the current cell.";
pub const NAV_CHORD_BACK: &str = "Hotkey that exits navigation.";
pub const NAV_WRAP: &str =
    "Wrap to the opposite edge of the current Collection when there is no connected neighbor.";
pub const NAV_MOVE_CURSOR: &str = "Move the mouse cursor to the selected cell.";
pub const NAV_SMOOTH: &str = "Smooth the cursor when Move cursor with nav is on.";
pub const NAV_PASS_THROUGH: &str = "Let navigation keys also reach the focused app.";
pub const NAV_HOLD_REPEAT: &str = "Repeat movement while a chord is held.";
pub const NAV_SELECT_DEVICE: &str = "mouse or keyboard for the Select action.";
pub const NAV_SELECT_BUTTON: &str = "Mouse button used when Select device is mouse.";
pub const NAV_SELECT_KEY: &str = "Key used when Select device is keyboard.";
pub const NAV_SELECT_PRESS: &str =
    "click = down+up; down or hold keeps the button/key down; up releases.";
pub const NAV_IN_ATLAS: &str =
    "Variable that supplies a starting Atlas name (empty = use the Atlas picker).";
pub const NAV_IN_ROW: &str = "Variable or number for the starting row (empty = 1).";
pub const NAV_IN_COL: &str = "Variable or number for the starting column (empty = 1).";
pub const NAV_IN_COLLECTION: &str =
    "Variable that supplies a starting Collection (empty = first in the Atlas).";
pub const NAV_OUT_REF: &str = "Variable that receives the selected cell reference.";
pub const NAV_OUT_ATLAS: &str = "Variable that receives the current Atlas name.";
pub const NAV_OUT_ROW: &str = "Variable that receives the current row.";
pub const NAV_OUT_COL: &str = "Variable that receives the current column.";
pub const NAV_OUT_COLLECTION: &str = "Variable that receives the current collection.";
pub const NAV_KEY_CHILDREN: &str =
    "Nest Nav Key actions under this node for custom chord branches.";

// --- Nav Key ---

pub const NAV_KEY_EXIT: &str = "Leave Navigate Select after this branch finishes.";
pub const NAV_KEY_CHORD: &str = "Hotkey that triggers this branch.";

// --- Data editor ---

pub const DE_NAME: &str =
    "Unique name within this program. Cannot contain < > : \" / \\ | ? * or end with a period.";
pub const DE_RUNNING_PROGRAM: &str =
    "Process and window title that must own focus for this program's overlay buttons to show.";
pub const DE_MONITOR: &str = "Monitor slot the bounds read geometry from (1–8).";
pub const DE_PROGRAM_MACRO_TAGS: &str =
    "When Settings → Macros → Hotkeys → while focused is on, these tags become the hotkey selection while this program owns focus. The program name is always included and updates when you rename the program. Same labels as macro tags.";
pub const DE_PROGRAM_NAME_TAG: &str =
    "Matches this program's name. Renaming the program updates the tag on macros and hotkey filters.";
pub const DE_COLS: &str =
    "Grid columns this item occupies in a collection. Image Search uses this footprint (0 = 1).";
pub const DE_ROWS: &str =
    "Grid rows this item occupies in a collection. Image Search uses this footprint (0 = 1).";
pub const DE_STACK_MAX: &str = "Max stacked instances when capturing variants (0 = unset).";
pub const DE_MASK: &str = "Optional mask applied during image search.";
pub const DE_TAGS: &str = "Labels for filtering items in pickers.";
pub const DE_POINT_X: &str = "X coordinate (number or expression).";
pub const DE_POINT_Y: &str = "Y coordinate (number or expression).";
pub const DE_AREA_LEFT: &str = "Left edge X of the search area.";
pub const DE_AREA_TOP: &str = "Top edge Y of the search area.";
pub const DE_AREA_RIGHT: &str = "Right edge X of the search area.";
pub const DE_AREA_BOTTOM: &str = "Bottom edge Y of the search area.";
pub const DE_BOUNDS_PREVIEW: &str =
    "Bounds overlay the preview edges; they are relative to one monitor.";
#[cfg(feature = "native-runtime")]
pub const DE_SCREENCAP_REF: &str =
    "Optional. Picking a search area or collection cell loads its bounds into LeftX/TopY/RightX/BottomY and suggests a filename.";
pub const DE_SCREENCAP_NEW_ITEM: &str =
    "Create a catalog item in the selected program using Name, Tags, Cols/Rows/Stack max, and Mask, with the preview screenshot as the Original icon.";
#[cfg(feature = "native-runtime")]
pub const DE_MATCHCHECK_BOUNDS: &str =
    "Search-area bounds for the live template match preview; relative to one monitor; integers or {var}.";
pub const DE_COLLECTION_ROWS: &str = "Number of rows in this search area's grid.";
pub const DE_COLLECTION_COLS: &str = "Number of columns in this search area's grid.";
pub const DE_ATLAS_MEMBERS: &str =
    "Search areas and points in this atlas. Right-click one to edit it, disable it, or remove it from the atlas. Neighbors come from their on-screen positions.";
pub const DE_ATLAS_PLANE: &str =
    "Monitors behind search areas and points. Search areas use their saved example; points are a marker. Right-click a member to edit, disable, or remove it. Disabled members are skipped by neighbor arrows.";
pub const DE_MASK_SHAPE: &str =
    "Rectangle or circle geometry for the mask. Numeric fields accept literals or {var} expressions.";
pub const DE_MASK_IMAGE_MODE: &str =
    "Image mask mode — shape fields are hidden while a PNG is on disk.";
pub const DE_MASK_INVERSE: &str = "When on, only the shape region is kept; the rest is masked out.";
pub const DE_MASK_ITEMS: &str =
    "Program items with this mask applied as a live preview. Excluded pixels are dimmed.";
pub const DE_MASK_ITEMS_FILTER: &str =
    "Show every item in the program, or only items that already use this mask.";
/// Declared Variables section (Variables panel).
pub const VARS_DECLARED: &str =
    "Initial values seed the runtime store at macro start. Action outputs appear in Live runtime while running.";
pub const DE_COLLECTION_CELL_ZOOM: &str =
    "Scroll to zoom. Drag selects cells; right-drag deselects. Middle-drag pans when zoomed.";
pub const DE_OVERLAY_HUB: &str =
    "Built-in edge hub for New Point, New Search Area, Screen Cap, and Show/Hide. Drag it while this Overlay tab is open; it snaps to the nearest screen edge on release. Size and opacity update live. Disable it from the list if you do not want it.";
pub const DE_OVERLAY_HUB_SIZE: &str =
    "Hub face size (points). Satellites scale with it. Updates live while this Overlay tab is open.";
pub const DE_OVERLAY_HUB_OPACITY: &str =
    "How see-through the hub logo and its action buttons are (0 = invisible, 255 = solid). The logo keeps its own colors.";
pub const DE_OVERLAY_MACRO: &str =
    "Macro launched when the overlay button is clicked (also used as the button name).";
pub const DE_OVERLAY_ENABLED: &str =
    "When off, this button is hidden from the screen (still editable in the detail form).";
pub const DE_OVERLAY_POINT: &str =
    "Optional catalog point for button location. When set, X/Y are used only if the point cannot be resolved.";
pub const DE_OVERLAY_X: &str = "Button X on the desktop (pixels). Ignored when a point is set.";
pub const DE_OVERLAY_Y: &str = "Button Y on the desktop (pixels). Ignored when a point is set.";
pub const DE_OVERLAY_SIZE: &str = "Button size in pixels.";
pub const DE_OVERLAY_RADIUS: &str = "Corner roundness of the button.";
pub const DE_OVERLAY_BORDER: &str = "Border thickness of the button.";
pub const DE_OVERLAY_ICON: &str =
    "Optional Phosphor icon glyph on the button. Click the preview to choose from the library.";
pub const DE_OVERLAY_ICON_PICKER: &str = "Search Phosphor icons by name, then click to select.";
pub const DE_OVERLAY_ICON_HOVER: &str = "Icon color when the pointer is over the button.";
pub const DE_OVERLAY_GATE: &str =
    "When enabled, the button only appears while a matching image is found in the search area (checked in the background).";
pub const DE_OVERLAY_GATE_AREA: &str =
    "Catalog search area to capture each poll (program~name). Resolved with live monitor slots.";
pub const DE_OVERLAY_GATE_ITEMS: &str =
    "Catalog items (icon templates) to look for — same as Image Search targets.";
pub const DE_OVERLAY_GATE_INTERVAL: &str =
    "Milliseconds between capture+match polls. Polls run on a background thread so they do not wait for the main window.";
pub const DE_OVERLAY_ALPHA_NONE: &str = "Alpha 0 = fully transparent / none.";
pub const SETTING_LOG_META: &str =
    "When enabled, image search / OCR keep debug frames in action logs (in memory). Warning: can be very memory intensive.";

// --- Variables panel ---

pub const VAR_NAME: &str = "Name used as {name} in actions.";
pub const VAR_TYPE: &str = "auto = infer; text or number for strict typing.";
pub const VAR_INITIAL: &str = "Value seeded into the runtime store when the macro starts.";
pub const VAR_DESC: &str = "Optional note shown in the variables list.";
pub const VAR_TAB_RUNTIME: &str = "Live values while a macro runs (last snapshot when idle).";
pub const VAR_TAB_BUILTINS: &str = "Names set automatically by the runtime or certain actions.";

// --- Macro meta / list ---

pub const META_NAME: &str = "Display name of this macro (must be unique).";
pub const META_TAGS: &str =
    "Labels that group macros in the list. Use each tag's Hotkeys key icon to include that group in the hotkey filter; none are active until a key is filled.";
pub const META_HOTKEY_PRESS: &str =
    "Runs when the hotkey is pressed. Click to run on release instead.";
pub const META_HOTKEY_RELEASE: &str =
    "Runs when the hotkey is released. Click to run on press instead.";
pub const META_HOTKEY_CLEAR: &str = "Remove the global hotkey from this macro.";
