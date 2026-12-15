use super::*;

#[test]
fn a_jump_moves_at_once_and_a_smooth_move_keeps_its_speed() {
    let jump = move_options(Motion::Jump);
    assert!(!jump.smooth);
    let smooth = move_options(Motion::Smooth {
        low: 0.5,
        high: 2.0,
        step_delay_ms: 7,
    });
    assert!(smooth.smooth);
    assert_eq!((smooth.low, smooth.high, smooth.delay_ms), (0.5, 2.0, 7));
    let slow = move_options(Motion::Smooth {
        low: 1.0,
        high: 1.0,
        step_delay_ms: u32::MAX,
    });
    assert_eq!(slow.delay_ms, i32::MAX);
}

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

#[test]
fn a_stroke_is_down_or_up() {
    assert!(down(Stroke::Down));
    assert!(!down(Stroke::Up));
}
