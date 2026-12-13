use super::*;
use sqyre_next_domain::KeyError;
use std::sync::atomic::AtomicBool;
use std::thread::{self, JoinHandle};

fn chord(keys: &[Key], hold_repeat: bool) -> ChordWait {
    ChordWait {
        keys: keys.to_vec(),
        hold_repeat,
    }
}

type Waiting = JoinHandle<Result<WaitOutcome<usize>, WaitError>>;

/// A wait on another thread, armed when this returns.
fn start(wait: &ContinueWait, chords: Vec<ChordWait>, stop: StopSignal) -> Waiting {
    let waiter = wait.clone();
    let handle = thread::spawn(move || waiter.wait_for_chord(&chords, false, &stop));
    while !wait.is_waiting() {
        thread::yield_now();
    }
    handle
}

fn press(wait: &ContinueWait, keys: &[Key]) {
    wait.on_pressed_keys(&keys.iter().copied().collect());
}

fn done(handle: Waiting) -> WaitOutcome<usize> {
    handle.join().expect("waiter").expect("wait")
}

#[test]
fn the_longest_held_chord_ends_the_wait() {
    let wait = ContinueWait::new(ContinueSource::Keys);
    let chords = vec![
        chord(&[Key::Space], false),
        chord(&[Key::Ctrl, Key::Space], false),
    ];
    let waiting = start(&wait, chords, StopSignal::never());
    press(&wait, &[Key::RCtrl, Key::Space]);
    assert_eq!(done(waiting), WaitOutcome::Done(1));
    assert!(!wait.is_waiting());
}

#[test]
fn a_chord_held_when_the_wait_starts_fires_on_its_next_press() {
    let wait = ContinueWait::new(ContinueSource::Keys);
    press(&wait, &[Key::Space]);
    let waiting = start(
        &wait,
        vec![chord(&[Key::Space], false)],
        StopSignal::never(),
    );
    press(&wait, &[Key::Space, Key::A]);
    assert!(!waiting.is_finished(), "still the same press");
    press(&wait, &[]);
    press(&wait, &[Key::Space]);
    assert_eq!(done(waiting), WaitOutcome::Done(0));
}

#[test]
fn a_held_hold_repeat_chord_fires_again() {
    let wait = ContinueWait::with_hold_repeat(ContinueSource::Keys, Duration::from_millis(1));
    let down = vec![chord(&[Key::Down], true)];
    let waiting = start(&wait, down.clone(), StopSignal::never());
    press(&wait, &[Key::Down]);
    assert_eq!(done(waiting), WaitOutcome::Done(0));
    // Still held: the next wait fires with no new key event.
    let again = wait.wait_for_chord(&down, false, &StopSignal::never());
    assert_eq!(again.expect("wait"), WaitOutcome::Done(0));
}

#[test]
fn a_stop_ends_the_wait_as_an_outcome() {
    let wait = ContinueWait::new(ContinueSource::Keys);
    let flag = Arc::new(AtomicBool::new(false));
    let waiting = start(
        &wait,
        vec![chord(&[Key::Space], false)],
        StopSignal::of(Arc::clone(&flag)),
    );
    flag.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(done(waiting), WaitOutcome::Stopped);
}

#[test]
fn a_continue_signal_ends_a_one_chord_wait() {
    let wait = ContinueWait::new(ContinueSource::Signal);
    let waiting = start(&wait, vec![chord(&[Key::Esc], false)], StopSignal::never());
    assert!(wait.continue_is_escape());
    wait.signal_continue();
    assert_eq!(done(waiting), WaitOutcome::Done(0));
    assert!(!wait.continue_is_escape(), "nothing waits");
    wait.signal_continue();
}

#[test]
fn a_wait_nothing_can_end_is_refused() {
    let never = StopSignal::never();
    let one = [chord(&[Key::Space], false)];
    let two = [chord(&[Key::Space], false), chord(&[Key::A], false)];
    let none = ContinueWait::new(ContinueSource::Unavailable);
    assert!(matches!(
        none.wait_for_chord(&one, false, &never),
        Err(WaitError::Unavailable)
    ));
    let signal = ContinueWait::new(ContinueSource::Signal);
    assert_eq!(signal.source(), ContinueSource::Signal);
    assert!(matches!(
        signal.wait_for_chord(&two, false, &never),
        Err(WaitError::Unavailable)
    ));
    let keys = ContinueWait::new(ContinueSource::Keys);
    assert!(matches!(
        keys.wait_for_chord(&[chord(&[], false)], false, &never),
        Err(WaitError::NoChords)
    ));
    let failsafe = [chord(&[Key::Esc, Key::Ctrl, Key::Alt, Key::RShift], false)];
    assert!(matches!(
        keys.wait_for_chord(&failsafe, false, &never),
        Err(WaitError::Chord(KeyError::WaitChordIsFailsafe))
    ));
    assert!(!keys.is_waiting());
}
