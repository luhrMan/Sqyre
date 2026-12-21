//! Opening the input backend needs no X server; the first key
//! press is what fails without one (playback-input.md).
//!
//! Its own process: this test rewrites DISPLAY, which the rest of
//! the app suite must not see.

#![cfg(target_os = "linux")]

use sqyre_input::OsInput;
use sqyre_next_ports::{Input, Stroke};

#[test]
fn opening_input_needs_no_x_server_but_a_key_does() {
    // This binary has no other test, and the process exits with the
    // suite, so removing DISPLAY afterwards is enough (reading it
    // back would breach the env-module rule).
    std::env::set_var("DISPLAY", ":sqyre-no-such-server");
    let input = OsInput::new().expect("opening the backend succeeds");
    let pressed = input.key(sqyre_next_domain::Key::F1, Stroke::Down);
    std::env::remove_var("DISPLAY");
    assert!(
        pressed.is_err(),
        "the key press fails without an X server: {pressed:?}"
    );
}
