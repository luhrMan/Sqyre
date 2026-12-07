//! Macro tree interaction (swipe-to-reveal, drag-and-drop) and shared row constants.

pub mod chrome;
pub(crate) mod dnd;
pub mod history;
pub mod state;
pub mod swipe;
pub mod view;

/// Right-click entry: skip the action when the macro runs.
pub(crate) const MENU_DISABLE: &str = "Disable";
/// Right-click entry: run a disabled action again.
pub(crate) const MENU_ENABLE: &str = "Enable";
/// Disabled rows stay in the tree at this opacity.
pub(crate) const DISABLED_ROW_OPACITY: f32 = 0.45;
