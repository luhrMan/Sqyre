//! The new tree's ports over the kept crates.
//!
//! This is the one new crate that names a kept crate (I24), and, until the
//! switch-over, the old `sqyre-domain` and `sqyre-ports` types their API
//! speaks (`structure/plans/next-run.md` decision 11). Every old type is
//! mapped to its new one in [`map`], nowhere else. A kept crate's error
//! travels as the port error's typed source (decision 9).
//!
//! The kept crates keep their own globals (the shared capturer, the OCR
//! engine, the OS hooks); an adapter holds the handle one returns and adds
//! none of its own.

#![forbid(unsafe_code)]

mod capture;
mod env;
mod files;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod hooks;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod host;
mod input;
mod map;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod marks;
mod ocr;
#[cfg(target_os = "android")]
pub mod overlay_windows;
mod probe;
mod search;
mod shell;
mod tray;
mod window;

pub use capture::OsCapture;
pub use files::{OsFilePicker, OsPathRevealer};
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use hooks::{HooksError, OsHooks};
pub use input::{OsHeldInputs, OsInput};
pub use ocr::VisionOcr;
pub use probe::{
    open_system_shortcuts, portal_session, probe_permissions, request_share_screen,
    revoke_portal_grants, system_shortcuts_button, PermStatus, PermissionRow, ProbeError,
};
pub use search::VisionSearch;
pub use shell::{install_shell_handlers, DocumentPicks};
pub use tray::OsTray;
pub use window::OsWindows;
