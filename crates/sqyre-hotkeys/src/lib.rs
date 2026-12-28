//! The OS's global key and button hooks, feeding the bridges.

mod error;
mod system_shortcuts;

pub use error::HotkeyError;
pub use system_shortcuts::{
    open_system_shortcuts, system_shortcuts_configurable, system_shortcuts_status,
    SystemShortcutsStatus,
};

#[cfg(all(feature = "hooks", target_os = "linux"))]
mod hooks;

#[cfg(all(feature = "hooks", target_os = "linux"))]
mod linux_evdev;

#[cfg(all(feature = "hooks", any(target_os = "linux", target_os = "windows")))]
mod os_hooks;

#[cfg(all(feature = "hooks", any(target_os = "linux", target_os = "windows")))]
pub use os_hooks::{HookSink, HooksError, HotkeyBackend, OsHooks};

#[cfg(all(feature = "hooks", any(target_os = "linux", target_os = "windows")))]
mod tap;

#[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
mod linux_portal_shortcuts;

#[cfg(all(feature = "hooks", target_os = "linux"))]
pub use hooks::{linux_can_open_evdev, TapError};

#[cfg(all(feature = "hooks", target_os = "windows"))]
mod win_hooks;

#[cfg(all(feature = "hooks", target_os = "windows"))]
pub use win_hooks::TapError;
