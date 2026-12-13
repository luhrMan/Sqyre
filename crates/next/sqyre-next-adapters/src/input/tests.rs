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

#[test]
fn a_stroke_is_down_or_up() {
    assert!(down(Stroke::Down));
    assert!(!down(Stroke::Up));
}
