use super::*;
use crate::{Chord, ChordBinding, ClickTarget, Picked, RecordEvent};
use sqyre_domain::HotkeyTrigger;
use sqyre_ports::{ChordWait, ContinueWaiter, WaitOutcome};
use std::sync::Arc;
use std::thread;

fn router(panic_key: Option<Key>) -> Router {
    let bridges = Bridges::new(ContinueSource::Keys);
    bridges.panic_key.set(panic_key);
    Router::new(bridges)
}

fn key(r: &mut Router, key: Key, pressed: bool) -> Fired {
    r.route(HookEvent::Key { key, pressed }).run()
}

fn tap(r: &mut Router, k: Key) -> Fired {
    let fired = key(r, k, true);
    key(r, k, false);
    fired
}

fn bind(r: &Router, name: &str, keys: &[Key]) {
    r.bridges().chords.set_bindings(vec![ChordBinding {
        macro_: EntityName::new(name),
        chord: Chord::new(keys),
        trigger: HotkeyTrigger::Press,
    }]);
}

#[test]
fn a_hook_only_sends_events_and_the_router_decides() {
    // No hook and no OS: plain events in, plain outcomes out.
    let mut r = router(Some(Key::F12));
    bind(&r, "Farm", &[Key::Ctrl, Key::F1]);
    key(&mut r, Key::Ctrl, true);
    assert_eq!(
        key(&mut r, Key::F1, true).macros,
        vec![EntityName::new("Farm")]
    );
    key(&mut r, Key::F1, false);
    key(&mut r, Key::Ctrl, false);
    assert_eq!(tap(&mut r, Key::F12).stop, Some(Stop::PanicKey));
    assert!(r.bridges().stop.is_raised());
    assert!(r
        .route(HookEvent::Move { x: 1, y: 2 })
        .run()
        .eq(&Fired::default()));
}

#[test]
fn esc_goes_to_the_first_taker() {
    let mut r = router(Some(Key::Esc));
    let b = r.bridges().clone();

    b.recording.arm();
    b.screen_click.arm(ClickTarget::Point);
    assert_eq!(tap(&mut r, Key::Esc).stop, None);
    assert!(b.recording.take_finished().is_some(), "recording took it");
    assert!(b.screen_click.is_armed(), "the screen click did not see it");

    assert_eq!(tap(&mut r, Key::Esc).stop, None);
    assert_eq!(b.screen_click.take(), Some(Picked::Cancelled));

    for m in [Key::RCtrl, Key::Alt, Key::RShift] {
        key(&mut r, m, true);
    }
    assert_eq!(key(&mut r, Key::Esc, true).stop, Some(Stop::Failsafe));
    for k in [Key::Esc, Key::RCtrl, Key::Alt, Key::RShift] {
        key(&mut r, k, false);
    }

    assert_eq!(tap(&mut r, Key::Esc).stop, Some(Stop::PanicKey));
}

#[test]
fn a_pause_on_a_lone_esc_resumes_and_does_not_stop() {
    let mut r = router(Some(Key::Esc));
    let wait = r.bridges().continue_wait.clone();
    let signal = r.bridges().stop.signal();
    let waiter = thread::spawn(move || {
        let esc = [ChordWait {
            keys: vec![Key::Esc],
            hold_repeat: false,
        }];
        wait.wait_for_chord(&esc, &signal)
    });
    while !r.bridges().continue_wait.continue_is_escape() {
        thread::yield_now();
    }
    assert_eq!(key(&mut r, Key::Esc, true).stop, None);
    let outcome = waiter.join().expect("waiter").expect("wait");
    assert_eq!(outcome, WaitOutcome::Done(0));
    assert!(!r.bridges().stop.is_raised());
    key(&mut r, Key::Esc, false);
    assert_eq!(
        tap(&mut r, Key::Esc).stop,
        Some(Stop::PanicKey),
        "no wait: Esc stops"
    );
}

#[test]
fn a_panic_key_stops_only_without_ctrl_or_shift() {
    let mut r = router(Some(Key::F12));
    assert_eq!(tap(&mut r, Key::F12).stop, Some(Stop::PanicKey));
    for modifier in [Key::Ctrl, Key::RCtrl, Key::Shift, Key::RShift] {
        key(&mut r, modifier, true);
        assert_eq!(tap(&mut r, Key::F12).stop, None, "{modifier:?} held");
        key(&mut r, modifier, false);
    }
    key(&mut r, Key::Alt, true);
    assert_eq!(
        tap(&mut r, Key::F12).stop,
        Some(Stop::PanicKey),
        "Alt does not hold it back"
    );
    key(&mut r, Key::Alt, false);

    let mut none = router(None);
    for k in [Key::Esc, Key::F12, Key::A] {
        assert_eq!(
            tap(&mut none, k).stop,
            None,
            "no panic key: {k:?} stops nothing"
        );
    }
    for m in [Key::Ctrl, Key::Alt, Key::Shift] {
        key(&mut none, m, true);
    }
    assert_eq!(key(&mut none, Key::Esc, true).stop, Some(Stop::Failsafe));
}

#[test]
fn a_stop_is_raised_before_the_wait_chords_and_recording_see_the_key() {
    let mut r = router(Some(Key::F12));
    let b = r.bridges().clone();
    bind(&r, "Farm", &[Key::F12]);
    b.recording.arm();
    let wait = b.continue_wait.clone();
    let signal = b.stop.signal();
    let waiter = thread::spawn(move || {
        let f12 = [ChordWait {
            keys: vec![Key::F12],
            hold_repeat: false,
        }];
        let outcome = wait.wait_for_chord(&f12, &signal);
        // However the wait ended, the stop was already up.
        (outcome, signal.is_stopped())
    });
    while !b.continue_wait.is_waiting() {
        thread::yield_now();
    }
    let fired = key(&mut r, Key::F12, true);
    assert_eq!(fired.stop, Some(Stop::PanicKey));
    assert_eq!(
        fired.macros,
        vec![EntityName::new("Farm")],
        "the chord still sees it"
    );
    let (outcome, stopped_first) = waiter.join().expect("waiter");
    assert!(outcome.is_ok());
    assert!(stopped_first);
    assert!(matches!(
        b.recording.events().as_slice(),
        [RecordEvent::Key {
            key: Key::F12,
            pressed: true,
            ..
        }]
    ));
}

#[test]
fn right_ctrl_is_its_own_key_and_a_chord_matches_either_side() {
    let mut r = router(None);
    let b = r.bridges().clone();
    b.recording.arm();
    bind(&r, "Farm", &[Key::Ctrl, Key::F1]);
    key(&mut r, Key::RCtrl, true);
    assert_eq!(
        key(&mut r, Key::F1, true).macros,
        vec![EntityName::new("Farm")]
    );
    assert!(matches!(
        b.recording.events().first(),
        Some(RecordEvent::Key {
            key: Key::RCtrl,
            pressed: true,
            ..
        })
    ));
    assert_eq!(b.chords.pressed_keys(), vec![Key::RCtrl, Key::F1]);
    key(&mut r, Key::F1, false);
    key(&mut r, Key::RCtrl, false);

    bind(&r, "Mine", &[Key::RCtrl, Key::F1]);
    key(&mut r, Key::Ctrl, true);
    assert_eq!(
        key(&mut r, Key::F1, true).macros,
        vec![EntityName::new("Mine")]
    );
}

#[test]
fn with_no_hook_motion_the_recorders_read_the_pointer() {
    let mut r = router(None);
    let b = r.bridges().clone();
    assert!(!b.wants_moves());
    b.recording.arm();
    b.screen_click.arm(ClickTarget::Point);
    assert!(b.wants_moves());

    // An evdev hook sends buttons without a spot and no motion; the UI reads
    // the real pointer into the recorders.
    b.recording.pointer_at(40, 50);
    b.screen_click
        .set_pointer_source(Some(Arc::new(|| Some((40, 50)))));
    r.route(HookEvent::Button {
        button: MouseButton::Left,
        pressed: true,
        at: None,
    })
    .run();
    assert!(matches!(
        b.recording.events().as_slice(),
        [
            RecordEvent::Move { x: 40, y: 50, .. },
            RecordEvent::Button {
                x: 40,
                y: 50,
                pressed: true,
                ..
            }
        ]
    ));
    assert_eq!(b.screen_click.take(), Some(Picked::Point { x: 40, y: 50 }));
    assert!(b.pointer.is_down(MouseButton::Left));
}

#[test]
fn hook_motion_reaches_the_recorders_unless_the_grab_owns_it() {
    let mut r = router(None);
    let b = r.bridges().clone();
    r.route(HookEvent::Move { x: 5, y: 5 }).run();
    assert_eq!(b.screen_click.pointer(), (0, 0), "nothing wants moves");

    b.screen_click.arm(ClickTarget::Area);
    r.route(HookEvent::Move { x: 5, y: 6 }).run();
    assert_eq!(b.screen_click.pointer(), (5, 6));

    b.screen_click.set_grab_owns_input(true);
    r.route(HookEvent::Move { x: 9, y: 9 }).run();
    assert_eq!(b.screen_click.pointer(), (5, 6), "the grab has the pointer");
    r.route(HookEvent::Button {
        button: MouseButton::Left,
        pressed: true,
        at: Some((7, 7)),
    })
    .run();
    assert_eq!(
        b.screen_click.draft().and_then(|d| d.first),
        None,
        "and its clicks"
    );

    b.screen_click.allow_hook_clicks();
    r.route(HookEvent::Button {
        button: MouseButton::Left,
        pressed: true,
        at: Some((7, 7)),
    })
    .run();
    assert_eq!(b.screen_click.draft().and_then(|d| d.first), Some((7, 7)));
    r.route(HookEvent::Button {
        button: MouseButton::Left,
        pressed: false,
        at: Some((7, 7)),
    })
    .run();
    assert!(
        b.screen_click.is_armed(),
        "a quick release does not finish an area"
    );
}

/// global-keys.md: mouse4 is a key for chords, and a recording still
/// sees the button.
#[test]
fn mouse4_is_a_key_and_still_a_recorded_button() {
    let mut r = router(None);
    let b = r.bridges().clone();
    bind(&r, "Farm", &[Key::Mouse4]);
    b.recording.arm();
    b.recording.pointer_at(10, 20);
    let fired = r
        .route(HookEvent::Button {
            button: MouseButton::Mouse4,
            pressed: true,
            at: None,
        })
        .run();
    assert_eq!(fired.macros, vec![EntityName::new("Farm")]);
    assert_eq!(b.chords.pressed_keys(), vec![Key::Mouse4]);
    assert!(b.pointer.is_down(MouseButton::Mouse4));
    assert!(matches!(
        b.recording.events().as_slice(),
        [
            RecordEvent::Move { x: 10, y: 20, .. },
            RecordEvent::Button {
                button: MouseButton::Mouse4,
                pressed: true,
                ..
            }
        ]
    ));
    assert!(
        !b.recording.events().iter().any(|event| matches!(
            event,
            RecordEvent::Key {
                key: Key::Mouse4,
                ..
            }
        )),
        "the side button is not also recorded as a key"
    );
    r.route(HookEvent::Button {
        button: MouseButton::Mouse4,
        pressed: false,
        at: None,
    })
    .run();
    assert!(b.chords.pressed_keys().is_empty());
}
