use super::*;

#[test]
fn a_signal_reads_the_flag_it_views() {
    let flag = Arc::new(AtomicBool::new(false));
    let signal = StopSignal::of(Arc::clone(&flag));
    let copy = signal.clone();
    assert!(!signal.is_stopped());
    flag.store(true, Ordering::SeqCst);
    assert!(signal.is_stopped());
    assert!(copy.is_stopped());
    assert!(!StopSignal::never().is_stopped());
}
