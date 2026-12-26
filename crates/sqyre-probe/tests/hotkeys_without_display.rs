//! The hotkeys check runs the app's own hooks, so it fails where they would.
#![cfg(target_os = "linux")]

use std::process::Command;

/// `sqyre-probe --require hotkeys.start` on an X11 session whose display
/// cannot be opened. A child process, because the session is read from the
/// environment.
#[test]
fn hotkeys_fail_when_the_display_cannot_be_opened() {
    let out = Command::new(env!("CARGO_BIN_EXE_sqyre-probe"))
        .args(["--require", "hotkeys.start"])
        .env_remove("WAYLAND_DISPLAY")
        .env("XDG_SESSION_TYPE", "x11")
        .env("DISPLAY", ":9999")
        .output()
        .expect("run sqyre-probe");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a JSON report");
    let hotkeys = &report["capabilities"]["hotkeys.start"];
    assert_eq!(hotkeys["status"], "fail", "{hotkeys}");
    let error = hotkeys["error"].as_str().unwrap_or_default();
    assert!(
        error.starts_with("the global key hooks stopped: the X11 input watch failed: "),
        "{error}"
    );
    assert!(!out.status.success(), "a required check failed");
}
