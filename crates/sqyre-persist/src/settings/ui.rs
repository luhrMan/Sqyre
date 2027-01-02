//! Appearance, layout chrome and list-order preferences.

use super::bounds;
use super::{ListSort, Retained};
use serde::{Deserialize, Serialize};
use sqyre_domain::CatalogItemSort;

/// Per-category action colours: a hex override per category, empty for the built-in.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct ActionColorPrefs {
    /// The colour for mouse and keyboard actions.
    #[field(kind = HexColor)]
    pub mouse_keyboard: String,
    /// The colour for detection actions.
    #[field(kind = HexColor)]
    pub detection: String,
    /// The colour for variable actions.
    #[field(kind = HexColor)]
    pub variables: String,
    /// The colour for control-flow actions.
    #[field(kind = HexColor)]
    pub control_flow: String,
    /// The colour for miscellaneous actions.
    #[field(kind = HexColor)]
    pub miscellaneous: String,
    /// The colour for wait actions.
    #[field(kind = HexColor)]
    pub wait: String,
}

impl sqyre_domain::Unused for ActionColorPrefs {}

/// Appearance and shell-layout preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct UiSettings {
    /// Draw a gold box on the desktop around each point and search area
    /// that is being edited, or that what is under the pointer names.
    #[field(advanced, section = "Recording")]
    pub preview_desktop_outline: bool,
    /// In the macro list, show a program's tag group as just its icon and
    /// count, when the program has an icon.
    #[field(section = "Lists")]
    pub compact_program_headers: bool,
    /// In the Data Editor, list programs that have nothing on the tab.
    pub show_empty_program_headers: bool,
    /// Gold border just inside the main window.
    #[field(section = "Window")]
    pub window_border: bool,
    /// The window's OS title bar and resize borders.
    pub window_decorations: bool,
    /// Open the right panel when the pointer rests on its edge, and close it
    /// when the pointer leaves, unless it was clicked. Off, a click on
    /// the edge opens it.
    pub open_panels_on_hover: bool,
    /// Hide the main window while recording.
    #[field(section = "Recording")]
    pub hide_app_during_recording: bool,
    /// UI text size in points.
    #[field(kind = Bounded(bounds::UI_FONT_SIZE), section = "Size and text")]
    pub ui_font_size: i32,
    /// Multiplier on the display's own scale.
    #[field(kind = Bounded(bounds::UI_SCALE))]
    pub ui_scale: f64,
    /// Spacing density: compact, normal, or spacious gaps.
    pub density: Retained<super::UiDensity>,
    /// Break long lines in large text boxes to fit. When off, the box
    /// scrolls sideways.
    #[field(label = "Line wrapping")]
    pub line_wrap: bool,
    /// Monospace text size in points (0 = the UI text size).
    #[field(kind = Bounded(bounds::MONO_FONT_SIZE))]
    #[field(advanced)]
    pub mono_font_size: i32,
    /// The UI text font family.
    pub ui_font_family: Retained<super::UiFontFamily>,
    /// UI accent colour as `#rrggbb` (empty = Sqyre gold).
    #[field(kind = HexColor, section = "Colors")]
    pub accent_color: String,
    /// Per-category action colour overrides.
    #[field(advanced)]
    pub action_colors: ActionColorPrefs,
    /// Data Editor item order.
    #[field(advanced, section = "Lists")]
    pub data_editor_items_sort: Retained<CatalogItemSort>,
    /// Tag priority when the item order sorts by tags.
    #[field(skip)]
    pub data_editor_items_tag_priority: Vec<String>,
    /// Macro list order.
    pub macro_sort: Retained<ListSort>,
    /// Whether the shell's left panel is open.
    #[field(skip)]
    pub left_panel_open: bool,
    /// Whether the shell's right panel is open.
    #[field(skip)]
    pub right_panel_open: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            preview_desktop_outline: true,
            compact_program_headers: true,
            show_empty_program_headers: false,
            window_border: true,
            window_decorations: true,
            open_panels_on_hover: true,
            hide_app_during_recording: true,
            ui_font_size: 12,
            ui_scale: 1.0,
            density: Retained::Known(super::UiDensity::Normal),
            line_wrap: true,
            mono_font_size: 0,
            ui_font_family: Retained::Known(super::UiFontFamily::Standard),
            accent_color: String::new(),
            action_colors: ActionColorPrefs::default(),
            data_editor_items_sort: Retained::Known(CatalogItemSort::NameAsc),
            data_editor_items_tag_priority: Vec::new(),
            macro_sort: Retained::Known(ListSort::Ascending),
            left_panel_open: true,
            right_panel_open: false,
        }
    }
}

impl sqyre_domain::Unused for UiSettings {}
