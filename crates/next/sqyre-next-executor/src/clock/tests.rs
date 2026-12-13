use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[test]
fn a_sleep_ends_at_its_time_or_at_the_stop() {
    let clock = SystemClock;
    let start = clock.now();
    assert!(!clock.sleep(Duration::from_millis(15), &StopSignal::never()));
    assert!(clock.now() - start >= Duration::from_millis(15));

    let flag = Arc::new(AtomicBool::new(true));
    let start = Instant::now();
    assert!(clock.sleep(Duration::from_secs(60), &StopSignal::of(Arc::clone(&flag))));
    assert!(start.elapsed() < Duration::from_secs(1));
    flag.store(false, Ordering::SeqCst);
    assert!(!clock.sleep(Duration::ZERO, &StopSignal::of(flag)));
}
