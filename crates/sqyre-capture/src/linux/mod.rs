//! Linux backends: session detection, X11 (`x11/`) and Wayland (`wayland/`),
//! and the grab and marks front ends that pick between them.

pub mod app_scope;
pub mod capturer;
pub(crate) mod fd_poll;
pub(crate) mod grab;
mod input;
pub(crate) mod marks;
mod seam;
pub mod session;
pub mod wayland;
pub mod x11;

pub use crate::session_desktop::cosmic_desktop_session;
pub use capturer::{
    reset_shared_capturer, shared_capturer, shared_capturer_if_ready, shared_capturer_is_opening,
    shared_capturer_open_superseded, OsCapturer, SharedRunCapturer,
};
pub use input::linux_input;
pub use seam::{LinuxInput, PortalRemoteInput, X11Input};
pub use session::{LinuxCaptureBackend, LinuxSessionInfo};
