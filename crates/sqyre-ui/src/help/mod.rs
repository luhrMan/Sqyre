//! Concise hover help for action editor fields.
//!
//! One short sentence per setting. Empty string means no description.
//! Field labels are semantic icons ([`label`]) whose tooltip is the field
//! `name`; the paired widget carries the description via [`tip`].

pub mod chrome;

use egui;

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
/// Put it in [`crate::layout::pair_labeled`] (field helpers already do) so the
/// glyph and the control share one frame.
pub fn label(ui: &mut egui::Ui, icon: &str, name: &str) -> egui::Response {
    let resp = ui
        .add(egui::Label::new(egui::RichText::new(icon)).sense(egui::Sense::hover()))
        .on_hover_text(name);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, name.to_string()));
    resp
}

// --- Shared / common ---

pub(crate) const NAME: &str = "Optional label shown in the tree.";

// --- Wait ---

pub(crate) const WAIT_TIME: &str = "Pause duration in milliseconds before the next action.";

// --- Click ---

pub(crate) const CLICK_BUTTON: &str =
    "Click a region on the mouse: left, right, middle (wheel), or scroll (body).";
pub(crate) const CLICK_STATE: &str =
    "Up = release; Down = press; Tap = press and release in one action.";

// --- Key ---

pub(crate) const KEY: &str = "Key name (e.g. enter, ctrl, a). Use Record to capture.";
pub(crate) const KEY_STATE: &str =
    "Up = release; Down = press; Tap = press and release in one action.";

// --- Type ---

pub(crate) const TYPE_TEXT: &str = "Text to type character by character. Supports {var} refs.";
pub(crate) const TYPE_DELAY: &str = "Milliseconds between each character.";

// --- Move ---

pub(crate) const MOVE_POINT: &str =
    "Target point from the Data Editor (program~name). Required to run.";
pub(crate) const MOVE_SMOOTH: &str = "Animate the cursor instead of teleporting.";
pub(crate) const MOVE_SMOOTH_LOW: &str = "Minimum smooth-move duration in seconds.";
pub(crate) const MOVE_SMOOTH_HIGH: &str = "Maximum smooth-move duration in seconds.";
pub(crate) const MOVE_SMOOTH_DELAY: &str =
    "Milliseconds between smooth-move steps (Linux). Windows uses a fixed 10 ms step.";

// --- Wait (timed / continue key) ---

pub(crate) const WAIT_TIMING: &str =
    "Sleep for a duration, or wait until you press a continue key.";
pub(crate) const WAIT_CONTINUE_MESSAGE: &str = "Message logged while waiting for the continue key.";
pub(crate) const WAIT_CONTINUE_KEYS: &str = "Keys that resume the macro (one chord per line).";
pub(crate) const WAIT_PASS_THROUGH: &str = "Let the continue key also reach the focused app.";

// --- Prompt ---

pub(crate) const PROMPT_MESSAGE: &str =
    "Optional heading shown above the questions while the macro runs.";
pub(crate) const PROMPT_ADD_QUESTION: &str =
    "Add another question. Right-click a question to remove it.";
pub(crate) const PROMPT_LABEL: &str = "Label shown next to this question in the run dialog.";
pub(crate) const PROMPT_VAR: &str = "Variable that receives the answer.";
pub(crate) const PROMPT_KIND: &str =
    "What to ask for: free text, or a catalog point, search area (with optional cells), items, or atlas.";

// --- Focus window ---

pub(crate) const FOCUS_TITLE: &str = "Window title to match (substring).";
pub(crate) const FOCUS_PROCESS: &str = "Executable path of the process that owns the window.";
pub(crate) const FOCUS_PREVIOUS: &str = "Go back to the window or app that was in front before this macro's last Focus Window step. Running it again switches back.";

// --- Run macro ---

pub(crate) const RUN_MACRO: &str = "Macro to run inline as a subroutine.";

// --- Set variable ---

pub(crate) const SET_VAR: &str = "Variable name to assign.";
pub(crate) const SET_VALUE: &str =
    "Plain text, {ref}, or a math expression. Use f(x) to insert functions.";
pub(crate) const SET_FX: &str = "Insert a math function, constant, or operator.";
pub(crate) const SET_ADD_ASSIGNMENT: &str =
    "Add another variable assignment. Right-click an assignment to remove it.";

// --- Save variable ---

pub(crate) const SAVE_VAR: &str = "Variable whose value is written out.";
pub(crate) const SAVE_DEST: &str = "File path, or clipboard to copy.";
pub(crate) const SAVE_APPEND: &str = "Append to the file instead of overwriting.";
pub(crate) const SAVE_NEWLINE: &str = "Add a newline after the value when appending.";

// --- Loop ---

pub(crate) const LOOP_COUNT: &str = "How many times to run child actions (number or {var}).";
pub(crate) const LOOP_JUMP_MODE: &str =
    "Break exits the innermost loop; Continue skips to its next iteration.";

// --- While / If ---

pub(crate) const MATCH_ALL: &str = "All clauses must pass. Uncheck to require any one.";
pub(crate) const MAX_ITERATIONS: &str = "Hard stop for While (0 = use the default limit).";
pub(crate) const CLAUSE_LEFT: &str =
    "Left side of the comparison (text, {var}, or expression). Spaces are allowed in text.";
pub(crate) const CLAUSE_OP: &str = "Comparison operator.";
pub(crate) const CLAUSE_RIGHT: &str =
    "Right side of the comparison (text, {var}, or expression). Spaces are allowed in text.";
pub(crate) const CLAUSE_ADD: &str =
    "Add another condition clause. Right-click a clause to remove it.";

// --- For each row ---

pub(crate) const FOREACH_START: &str = "First row to process (1-based).";
pub(crate) const FOREACH_END: &str = "Last row to process (empty = through the end).";
pub(crate) const FOREACH_SOURCE: &str = "List text, {var}, or a file path when Is file is set.";
pub(crate) const FOREACH_OUTPUT: &str = "Variable that receives the current cell each row.";
pub(crate) const FOREACH_IS_FILE: &str = "Treat Source as a path and read lines from that file.";
pub(crate) const FOREACH_SKIP_BLANK: &str = "Skip empty lines in the source.";
pub(crate) const FOREACH_ADD_SOURCE: &str =
    "Add another column source. Right-click a source to remove it.";
pub(crate) const FOREACH_CELLS: &str =
    "Search-area cells to visit (1×1, row-major). A filled block or individual cells. Sets CellX/CellY and Cell Bounds vars.";

// --- Detection shared ---

pub(crate) const SEARCH_AREA: &str =
    "Screen region to scan (from the Data Editor). New actions default to a centered 25% square.";
pub(crate) const WAIT_MODE: &str =
    "Once = single try; Until appears / Until disappears = silent poll then one branch.";
pub(crate) const WAIT_LOOP_MODE: &str =
    "Advanced: run the then-branch each pass until found / while found (caps via Max iterations).";
pub(crate) const WAIT_SECONDS: &str =
    "How long to keep retrying (seconds). Required for wait modes.";
pub(crate) const WAIT_INTERVAL: &str = "Milliseconds between detection retries.";
pub(crate) const WAIT_MAX_ITER: &str = "Cap on repeat-as-loop iterations (0 = default 100).";
pub(crate) const OUT_X: &str = "Variable that receives the match X coordinate.";
pub(crate) const OUT_Y: &str = "Variable that receives the match Y coordinate.";
pub(crate) const ORDER_GROUPING: &str =
    "How multiple matches are grouped before ordering (Image Search, OCR occurrences, clustered Find Pixel).";
pub(crate) const ORDER_HORIZONTAL: &str = "Left-to-right or right-to-left among matches.";
pub(crate) const ORDER_VERTICAL: &str = "Top-to-bottom or bottom-to-top among matches.";
pub(crate) const ELSE_BRANCH: &str =
    "Child actions under Else run when the condition is false (If) or the target is not found. Disable hides this folder and keeps those actions.";

// --- Image search ---

pub(crate) const IS_ITEMS: &str = "Template images to find (from the Data Editor).";
pub(crate) const IS_TARGET_TAGS: &str =
    "Include (+) or exclude (−) catalog item tags. An item must match every + tag and none of the − tags (exact names, all programs). Click +/− on a chip to toggle.";
pub(crate) const IS_SEARCH_SORTING: &str =
    "Primary order for searching and displaying Items. Dragging an item switches Sort by to Manual.";
pub(crate) const IS_SORT_THEN: &str =
    "Secondary order within each Sort by group (e.g. Tags then Name A→Z).";
pub(crate) const IS_TAG_PRIORITY: &str =
    "When Sort by is Tags: drag chips to set priority. Unmatched items keep Then-order at the end.";
pub(crate) const IS_TOLERANCE: &str =
    "How close a match must be to count as a hit. Higher scores are better; values are usually between 0 and 1.";
pub(crate) const IS_TOLERANCE_SQDIFF: &str =
    "How different the screen can be from the template and still count as a hit. Lower scores are better; 0 is a perfect match.";
pub(crate) const IS_METHOD: &str =
    "How Sqyre scores a match. Default (recommended) works for most cases. Difference methods treat lower scores as better.";
pub(crate) const IS_BLUR: &str = "Blur radius applied before matching (reduces noise).";
pub(crate) const IS_MATCH_SCALE: &str =
    "Percent of the search area used for matching. 100% is full resolution; lower values shrink the search and template together (can help noisy or large areas).";
pub(crate) const IS_PLANE_FLIP: &str =
    "Mirror the template before searching. Horizontal flips left↔right; Vertical flips top↔bottom; Both does both. Use a second Image Search if you also need the upright template.";

// --- OCR ---

pub(crate) const OCR_TARGET: &str =
    "Text that must appear for the branch to run. Empty = always read once at search center. Multiple occurrences each run the branch.";
pub(crate) const OCR_OUTPUT: &str = "Variable that receives the recognized text.";
pub(crate) const OCR_MATCH: &str =
    "How the target must match recognized words. Exact = whole words only; Contains = a word may hold the target inside it; Loose fragment = clipped reads still hit; Regex = target is a regular expression.";
pub(crate) const OCR_CASE_SENSITIVE: &str =
    "Match letter-for-letter casing. Off folds both sides to lowercase.";
pub(crate) const OCR_BLUR: &str = "Blur radius before OCR.";
pub(crate) const OCR_MIN_THRESHOLD: &str =
    "Darkest pixels to keep before reading text (0–255). Raise to drop dim noise.";
pub(crate) const OCR_RESIZE: &str = "Scale factor applied to the region before OCR.";
pub(crate) const OCR_GRAYSCALE: &str = "Convert the region to grayscale before OCR.";
pub(crate) const OCR_OTSU: &str =
    "Auto-pick a black/white cutoff so text stands out before reading.";
pub(crate) const OCR_INVERT: &str =
    "Swap light and dark after the cutoff (for light text on dark backgrounds).";

// --- Find pixel ---

pub(crate) const PIXEL_COLOR: &str =
    "Target hex color (RRGGBB). Nearby matching pixels are clustered into one hit each; Match order applies. Use Record to sample the screen.";
pub(crate) const PIXEL_TOLERANCE: &str = "Allowed per-channel color distance from the target.";

// --- Navigate Select ---

pub(crate) const NAV_PROGRAM: &str = "Program whose Atlas this navigator uses.";
pub(crate) const NAV_ATLAS: &str = "Atlas name within the program (search areas and points).";
pub(crate) const NAV_CHORD_UP: &str = "Hotkey that moves selection up.";
pub(crate) const NAV_CHORD_DOWN: &str = "Hotkey that moves selection down.";
pub(crate) const NAV_CHORD_LEFT: &str = "Hotkey that moves selection left.";
pub(crate) const NAV_CHORD_RIGHT: &str = "Hotkey that moves selection right.";
pub(crate) const NAV_CHORD_SELECT: &str = "Hotkey that confirms the current cell.";
pub(crate) const NAV_CHORD_BACK: &str = "Hotkey that exits navigation.";
pub(crate) const NAV_WRAP: &str =
    "Wrap to the opposite edge of the current Collection when there is no connected neighbor.";
pub(crate) const NAV_MOVE_CURSOR: &str = "Move the mouse cursor to the selected cell.";
pub(crate) const NAV_SMOOTH: &str = "Smooth the cursor when Move cursor with nav is on.";
pub(crate) const NAV_PASS_THROUGH: &str = "Let navigation keys also reach the focused app.";
pub(crate) const NAV_HOLD_REPEAT: &str = "Repeat movement while a chord is held.";
pub(crate) const NAV_SELECT_DEVICE: &str = "mouse or keyboard for the Select action.";
pub(crate) const NAV_SELECT_BUTTON: &str = "Mouse button used when Select device is mouse.";
pub(crate) const NAV_SELECT_KEY: &str = "Key used when Select device is keyboard.";
pub(crate) const NAV_SELECT_PRESS: &str =
    "click = down+up; down or hold keeps the button/key down; up releases.";
pub(crate) const NAV_IN_ATLAS: &str =
    "Variable that supplies a starting Atlas name (empty = use the Atlas picker).";
pub(crate) const NAV_IN_ROW: &str = "Variable or number for the starting row (empty = 1).";
pub(crate) const NAV_IN_COL: &str = "Variable or number for the starting column (empty = 1).";
pub(crate) const NAV_IN_COLLECTION: &str =
    "Variable that supplies a starting Collection (empty = first in the Atlas).";
pub(crate) const NAV_OUT_REF: &str = "Variable that receives the selected cell reference.";
pub(crate) const NAV_OUT_ATLAS: &str = "Variable that receives the current Atlas name.";
pub(crate) const NAV_OUT_ROW: &str = "Variable that receives the current row.";
pub(crate) const NAV_OUT_COL: &str = "Variable that receives the current column.";
pub(crate) const NAV_OUT_COLLECTION: &str = "Variable that receives the current collection.";
pub(crate) const NAV_KEY_CHILDREN: &str =
    "Nest Nav Key actions under this node for custom chord branches.";

// --- Nav Key ---

pub(crate) const NAV_KEY_EXIT: &str = "Leave Navigate Select after this branch finishes.";
pub(crate) const NAV_KEY_CHORD: &str = "Hotkey that triggers this branch.";

// --- Data editor ---

pub(crate) const DE_NAME: &str =
    "Unique name within this program. Cannot contain < > : \" / \\ | ? * or end with a period.";
pub(crate) const DE_RUNNING_PROGRAM: &str =
    "Process and window title that must own focus for this program's overlay buttons to show.";
pub(crate) const DE_MONITOR: &str = "Monitor slot the bounds read geometry from (1–8).";
pub(crate) const DE_PROGRAM_MACRO_TAGS: &str =
    "When Settings → Macros → Hotkeys → while focused is on, these tags become the hotkey selection while this program owns focus. The program name is always included and updates when you rename the program. Same labels as macro tags.";
pub(crate) const DE_PROGRAM_NAME_TAG: &str =
    "Matches this program's name. Renaming the program updates the tag on macros and hotkey filters.";
pub(crate) const DE_COLS: &str =
    "Grid columns this item occupies in a collection. Image Search uses this footprint (0 = 1).";
pub(crate) const DE_ROWS: &str =
    "Grid rows this item occupies in a collection. Image Search uses this footprint (0 = 1).";
pub(crate) const DE_STACK_MAX: &str = "Max stacked instances when capturing variants (0 = unset).";
pub(crate) const DE_MASK: &str = "Optional mask applied during image search.";
pub(crate) const DE_TAGS: &str = "Labels for filtering items in pickers.";
pub(crate) const DE_POINT_X: &str = "X coordinate (number or expression).";
pub(crate) const DE_POINT_Y: &str = "Y coordinate (number or expression).";
pub(crate) const DE_AREA_LEFT: &str = "Left edge X of the search area.";
pub(crate) const DE_AREA_TOP: &str = "Top edge Y of the search area.";
pub(crate) const DE_AREA_RIGHT: &str = "Right edge X of the search area.";
pub(crate) const DE_AREA_BOTTOM: &str = "Bottom edge Y of the search area.";
pub(crate) const DE_BOUNDS_PREVIEW: &str =
    "Bounds overlay the preview edges; they are relative to one monitor.";
pub(crate) const DE_SCREENCAP_REF: &str =
    "Optional. Picking a search area or collection cell loads its bounds into LeftX/TopY/RightX/BottomY and suggests a filename.";
pub(crate) const DE_SCREENCAP_NEW_ITEM: &str =
    "Create a catalog item in the selected program using Name, Tags, Cols/Rows/Stack max, and Mask, with the preview screenshot as the Original icon.";
pub(crate) const DE_MATCHCHECK_BOUNDS: &str =
    "Search-area bounds for the live template match preview; relative to one monitor; integers or {var}.";
pub(crate) const DE_COLLECTION_ROWS: &str = "Number of rows in this search area's grid.";
pub(crate) const DE_COLLECTION_COLS: &str = "Number of columns in this search area's grid.";
pub(crate) const DE_ATLAS_MEMBERS: &str =
    "Search areas and points in this atlas. Right-click one to edit it, disable it, or remove it from the atlas. Neighbors come from their on-screen positions.";
pub(crate) const DE_ATLAS_PLANE: &str =
    "Monitors behind search areas and points. Search areas use their saved example; points are a marker. Right-click a member to edit, disable, or remove it. Disabled members are skipped by neighbor arrows.";
pub(crate) const DE_MASK_SHAPE: &str =
    "Rectangle or circle geometry for the mask. Numeric fields accept literals or {var} expressions.";
pub(crate) const DE_MASK_IMAGE_MODE: &str =
    "Image mask mode — shape fields are hidden while a PNG is on disk.";
pub(crate) const DE_MASK_INVERSE: &str =
    "When on, only the shape region is kept; the rest is masked out.";
pub(crate) const DE_MASK_ITEMS: &str =
    "Program items with this mask applied as a live preview. Excluded pixels are dimmed.";
pub(crate) const DE_MASK_ITEMS_FILTER: &str =
    "Show every item in the program, or only items that already use this mask.";
/// Declared Variables section (Variables panel).
pub(crate) const VARS_DECLARED: &str =
    "Initial values seed the runtime store at macro start. Action outputs appear in Live runtime while running.";
pub(crate) const DE_COLLECTION_CELL_ZOOM: &str =
    "Scroll to zoom. Drag selects cells; right-drag deselects. Middle-drag pans when zoomed.";
pub(crate) const DE_OVERLAY_HUB: &str =
    "Built-in edge hub for New Point, New Search Area, Screen Cap, and Show/Hide. Drag it while this Overlay tab is open; it snaps to the nearest screen edge on release. Size and opacity update live. Disable it from the list if you do not want it.";
pub(crate) const DE_OVERLAY_HUB_SIZE: &str =
    "Hub face size (points). Satellites scale with it. Updates live while this Overlay tab is open.";
pub(crate) const DE_OVERLAY_HUB_OPACITY: &str =
    "How see-through the hub logo and its action buttons are (0 = invisible, 255 = solid). The logo keeps its own colors.";
pub(crate) const DE_OVERLAY_MACRO: &str =
    "Macro launched when the overlay button is clicked (also used as the button name).";
pub(crate) const DE_OVERLAY_ENABLED: &str =
    "When off, this button is hidden from the screen (still editable in the detail form).";
pub(crate) const DE_OVERLAY_POINT: &str =
    "Optional catalog point for button location. When set, X/Y are used only if the point cannot be resolved.";
pub(crate) const DE_OVERLAY_X: &str =
    "Button X on the desktop (pixels). Ignored when a point is set.";
pub(crate) const DE_OVERLAY_Y: &str =
    "Button Y on the desktop (pixels). Ignored when a point is set.";
pub(crate) const DE_OVERLAY_SIZE: &str = "Button size in pixels.";
pub(crate) const DE_OVERLAY_RADIUS: &str = "Corner roundness of the button.";
pub(crate) const DE_OVERLAY_BORDER: &str = "Border thickness of the button.";
pub(crate) const DE_OVERLAY_ICON: &str =
    "Optional Phosphor icon glyph on the button. Click the preview to choose from the library.";
pub(crate) const DE_OVERLAY_ICON_PICKER: &str =
    "Search Phosphor icons by name, then click to select.";
pub(crate) const DE_OVERLAY_ICON_HOVER: &str = "Icon color when the pointer is over the button.";
pub(crate) const DE_OVERLAY_GATE: &str =
    "When enabled, the button only appears while a matching image is found in the search area (checked in the background).";
pub(crate) const DE_OVERLAY_GATE_AREA: &str =
    "Catalog search area to capture each poll (program~name). Resolved with live monitor slots.";
pub(crate) const DE_OVERLAY_GATE_ITEMS: &str =
    "Catalog items (icon templates) to look for — same as Image Search targets.";
pub(crate) const DE_OVERLAY_GATE_INTERVAL: &str =
    "Milliseconds between capture+match polls. Polls run on a background thread so they do not wait for the main window.";
pub(crate) const DE_OVERLAY_ALPHA_NONE: &str = "Alpha 0 = fully transparent / none.";
pub(crate) const SETTING_LOG_META: &str =
    "When enabled, image search / OCR keep debug frames in action logs (in memory). Warning: can be very memory intensive.";

// --- Variables panel ---

pub(crate) const VAR_NAME: &str = "Name used as {name} in actions.";
pub(crate) const VAR_TYPE: &str = "auto = infer; text or number for strict typing.";
pub(crate) const VAR_INITIAL: &str = "Value seeded into the runtime store when the macro starts.";
pub(crate) const VAR_DESC: &str = "Optional note shown in the variables list.";
pub(crate) const VAR_TAB_RUNTIME: &str =
    "Live values while a macro runs (last snapshot when idle).";
pub(crate) const VAR_TAB_BUILTINS: &str =
    "Names set automatically by the runtime or certain actions.";

// --- Macro meta / list ---

pub(crate) const META_NAME: &str = "Display name of this macro (must be unique).";
pub(crate) const META_TAGS: &str =
    "Labels that group macros in the list. Use each tag's Hotkeys key icon to include that group in the hotkey filter; none are active until a key is filled.";
pub(crate) const META_HOTKEY_PRESS: &str =
    "Runs when the hotkey is pressed. Click to run on release instead.";
pub(crate) const META_HOTKEY_RELEASE: &str =
    "Runs when the hotkey is released. Click to run on press instead.";
pub(crate) const META_HOTKEY_CLEAR: &str = "Remove the global hotkey from this macro.";
