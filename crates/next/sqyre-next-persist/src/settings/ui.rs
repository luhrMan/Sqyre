//! Appearance, layout chrome and list-order preferences.

use super::bounds;
use super::{ListSort, Retained};
use serde::{Deserialize, Serialize};
use sqyre_next_domain::CatalogItemSort;

/// Per-category action colours: a hex override per category, empty for the built-in.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, sqyre_next_domain::Fields)]
#[serde(default)]
pub struct ActionColorPrefs {
    /// The colour for mouse and keyboard actions.
    pub mouse_keyboard: String,
    /// The colour for detection actions.
    pub detection: String,
    /// The colour for variable actions.
    pub variables: String,
    /// The colour for control-flow actions.
    pub control_flow: String,
    /// The colour for miscellaneous actions.
    pub miscellaneous: String,
    /// The colour for wait actions.
    pub wait: String,
}

impl sqyre_next_domain::Unused for ActionColorPrefs {}

/// Appearance and shell-layout preferences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_next_domain::Fields)]
#[serde(default)]
pub struct UiSettings {
    /// Outline the desktop image a hovered preview shows.
    #[field(advanced)]
    pub preview_desktop_outline: bool,
    /// In program lists, show only the icon and child count for programs that have an icon.
    pub compact_program_headers: bool,
    /// Keep program headers with no entries for the current tab.
    pub show_empty_program_headers: bool,
    /// Gold border just inside the main window.
    pub window_border: bool,
    /// The window's OS title bar and resize borders.
    pub window_decorations: bool,
    /// Halo behind the Run button while a macro can run.
    pub run_button_glow: bool,
    /// Hide the main window while recording.
    pub hide_app_during_recording: bool,
    /// UI text size in points.
    #[field(kind = Bounded(bounds::UI_FONT_SIZE))]
    pub ui_font_size: i32,
    /// Multiplier on the display's own scale.
    #[field(kind = Bounded(bounds::UI_SCALE))]
    pub ui_scale: f64,
    /// Monospace text size in points (0 = the UI text size).
    #[field(kind = Bounded(bounds::MONO_FONT_SIZE))]
    #[field(advanced)]
    pub mono_font_size: i32,
    /// The UI text font family.
    pub ui_font_family: Retained<super::UiFontFamily>,
    /// UI accent colour as `#rrggbb` (empty = Sqyre gold).
    pub accent_color: String,
    /// Per-category action colour overrides.
    #[field(advanced)]
    pub action_colors: ActionColorPrefs,
    /// Data Editor item order.
    #[field(advanced)]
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
    /// Last main-window width in points (0 = startup default).
    #[field(skip)]
    pub window_width: f64,
    /// Last main-window height in points (0 = startup default).
    #[field(skip)]
    pub window_height: f64,
    /// Last main-window x position in points.
    #[field(skip)]
    pub window_pos_x: Option<f64>,
    /// Last main-window y position in points.
    #[field(skip)]
    pub window_pos_y: Option<f64>,
    /// Whether the window was maximized when Sqyre closed.
    #[field(skip)]
    pub window_maximized: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            preview_desktop_outline: false,
            compact_program_headers: true,
            show_empty_program_headers: false,
            window_border: true,
            window_decorations: true,
            run_button_glow: true,
            hide_app_during_recording: true,
            ui_font_size: 12,
            ui_scale: 1.0,
            mono_font_size: 0,
            ui_font_family: Retained::Known(super::UiFontFamily::Standard),
            accent_color: String::new(),
            action_colors: ActionColorPrefs::default(),
            data_editor_items_sort: Retained::Known(CatalogItemSort::NameAsc),
            data_editor_items_tag_priority: Vec::new(),
            macro_sort: Retained::Known(ListSort::Ascending),
            left_panel_open: true,
            right_panel_open: true,
            window_width: 0.0,
            window_height: 0.0,
            window_pos_x: None,
            window_pos_y: None,
            window_maximized: false,
        }
    }
}

impl sqyre_next_domain::Unused for UiSettings {}
