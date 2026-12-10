//! Port value builders for tests, here and in other crates (through the
//! `test-support` feature, enabled from `[dev-dependencies]` only).

use crate::WindowInfo;

/// Window `title` of process `process_name` at `process_path`, no icon.
pub fn window(
    title: impl Into<String>,
    process_name: impl Into<String>,
    process_path: impl Into<String>,
) -> WindowInfo {
    WindowInfo {
        title: title.into(),
        process_name: process_name.into(),
        process_path: process_path.into(),
        icon: None,
    }
}
