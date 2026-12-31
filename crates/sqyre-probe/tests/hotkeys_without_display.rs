//! The hotkeys check runs the app's own hooks, so it fails where they would.
#![cfg(target_os = "linux")]

use std::process::Command;

/// `sqyre-probe --require hotkeys.start` in an X11 session whose display
/// cannot be opened, with `WAYLAND_DISPLAY` as given. A child process,
/// because the session is read from the environment.
fn probe_x11_session(wayland_display: Option<&str>) {
    let mut probe = Command::new(env!("CARGO_BIN_EXE_sqyre-probe"));
    probe
        .args(["--require", "hotkeys.start"])
        .env_remove("WAYLAND_DISPLAY")
        .env("XDG_SESSION_TYPE", "x11")
        .env("DISPLAY", ":9999");
    if let Some(name) = wayland_display {
        probe.env("WAYLAND_DISPLAY", name);
    }
    let out = probe.output().expect("run sqyre-probe");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("a JSON report");
    assert_eq!(report["session"]["type"], "x11");
    let hotkeys = &report["capabilities"]["hotkeys.start"];
    assert_eq!(hotkeys["status"], "fail", "{hotkeys}");
    let error = hotkeys["error"].as_str().unwrap_or_default();
    assert!(
        error.starts_with("the global key hooks stopped: the X11 input watch failed: "),
        "{error}"
    );
    assert!(!out.status.success(), "a required check failed");
}

#[test]
fn hotkeys_fail_when_the_display_cannot_be_opened() {
    probe_x11_session(None);
}

#[test]
fn an_x11_session_with_a_wayland_display_set_watches_x11() {
    probe_x11_session(Some("sqyre-test-no-such-socket"));
}
