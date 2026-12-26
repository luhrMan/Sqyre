use super::*;

#[test]
fn a_signal_sees_the_flag_but_cannot_lower_it() {
    let flag = StopFlag::new();
    let signal = flag.signal();
    assert!(!signal.is_stopped());
    flag.raise();
    assert!(flag.is_raised());
    assert!(signal.is_stopped());
    flag.lower();
    assert!(!signal.is_stopped());
}
