//! Mouse, keys and the clipboard, over `sqyre-input`.

pub use sqyre_input::{OsHeldInputs, OsInput};

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_ports::{Input, Stroke};

    /// Opening the input backend needs no X server; the first key
    /// press is what fails without one (playback-input.md).
    #[cfg(target_os = "linux")]
    #[test]
    fn opening_input_needs_no_x_server_but_a_key_does() {
        // No other test in this binary reads DISPLAY, and the process
        // exits with the suite, so removing it afterwards is enough
        // (reading it back would breach the env-module rule).
        std::env::set_var("DISPLAY", ":sqyre-no-such-server");
        let input = OsInput::new().expect("opening the backend succeeds");
        let pressed = input.key(sqyre_next_domain::Key::F1, Stroke::Down);
        std::env::remove_var("DISPLAY");
        assert!(
            pressed.is_err(),
            "the key press fails without an X server: {pressed:?}"
        );
    }
}
