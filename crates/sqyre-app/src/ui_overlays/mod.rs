//! Floating windows, overlays, and per-frame shell bookkeeping outside the main panels.

mod floating;
mod frame_state;
mod overlay_sync;
mod shortcuts;

pub use floating::show_floating_windows;
pub use frame_state::sync_frame_state;
pub use overlay_sync::sync_macro_overlay;
pub use shortcuts::{handle_shortcuts, show_command_palette};
