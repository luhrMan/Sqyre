use super::*;

fn set(keys: &[Key]) -> HashSet<Key> {
    keys.iter().copied().collect()
}

fn keys(events: &[RecordEvent]) -> Vec<(Key, bool)> {
    events
        .iter()
        .filter_map(|e| match e {
            RecordEvent::Key { key, pressed, .. } => Some((*key, *pressed)),
            _ => None,
        })
        .collect()
}

#[test]
fn nothing_records_until_armed() {
    let rec = Recording::new();
    rec.pointer_at(1, 2);
    rec.on_button(MouseButton::Left, true);
    rec.sync_pressed_keys(&set(&[Key::A]));
    assert!(rec.events().is_empty());
    assert_eq!(rec.status(), None);
    assert!(!rec.on_escape());
    assert!(!rec.is_active());
}

#[test]
fn a_recording_keeps_moves_clicks_and_key_edges() {
    let rec = Recording::new();
    rec.set_pointer(3, 4);
    rec.arm();
    assert!(rec.is_armed() && rec.wants_moves() && rec.started_at().is_some());
    rec.pointer_at(5, 6);
    rec.pointer_at(5, 6);
    rec.on_button(MouseButton::Right, true);
    rec.sync_pressed_keys(&set(&[Key::A, Key::Esc]));
    rec.sync_pressed_keys(&set(&[Key::A]));
    rec.sync_pressed_keys(&set(&[]));
    let events = rec.events();
    assert!(matches!(
        events[..2],
        [
            RecordEvent::Move { x: 5, y: 6, .. },
            RecordEvent::Button {
                button: MouseButton::Right,
                pressed: true,
                x: 5,
                y: 6,
                ..
            }
        ]
    ));
    assert_eq!(
        keys(&events),
        [(Key::A, true), (Key::A, false)],
        "a held key records once; Esc never"
    );
    rec.on_button(MouseButton::Mouse4, true);
    rec.sync_pressed_keys(&set(&[Key::Mouse4]));
    rec.on_button(MouseButton::Mouse4, false);
    rec.sync_pressed_keys(&set(&[]));
    assert_eq!(
        keys(&rec.events()),
        [(Key::A, true), (Key::A, false)],
        "a side button is recorded as a button, not as a key"
    );
    assert_eq!(
        rec.status(),
        Some(RecordingStatus {
            pointer: (5, 6),
            events: 6
        })
    );
}

#[test]
fn esc_finishes_a_recording_for_the_ui_to_take_once() {
    let rec = Recording::new();
    rec.arm();
    rec.pointer_at(1, 1);
    assert!(rec.take_finished().is_none());
    assert!(rec.on_escape());
    assert!(!rec.wants_moves());
    assert!(rec.is_active(), "finished, not yet taken");
    let (_, events) = rec.take_finished().expect("finished");
    assert_eq!(events.len(), 1);
    assert!(rec.take_finished().is_none());
    assert!(!rec.is_active());
    rec.sync_pressed_keys(&set(&[Key::A]));
}

#[test]
fn a_cancel_drops_the_recording() {
    let rec = Recording::new();
    rec.arm();
    rec.pointer_at(1, 1);
    rec.cancel();
    assert!(rec.events().is_empty());
    assert!(rec.take_cancelled());
    assert!(!rec.take_cancelled());
    assert!(rec.take_finished().is_none());

    rec.arm();
    rec.pointer_at(2, 2);
    rec.disarm();
    assert!(!rec.is_armed());
    assert_eq!(rec.events().len(), 1, "a disarm keeps the events");
}

#[test]
fn raw_motion_is_kept_with_the_position_reported_by_then() {
    let r = Recording::new();
    r.set_pointer_source(Arc::new(|| Some((40, 50))));
    r.nudged(1, 0);
    assert!(r.events().is_empty(), "nothing records");
    r.arm();
    r.nudged(3, 0);
    r.nudged(0, -2);
    r.nudged(1, 0);
    let events = r.events();
    let mut sum = (0, 0);
    for event in &events[1..] {
        let RecordEvent::Nudge { dx, dy, .. } = event else {
            panic!("expected raw motion, got {event:?}");
        };
        sum = (sum.0 + dx, sum.1 + dy);
    }
    assert!(matches!(events[0], RecordEvent::Move { x: 40, y: 50, .. }));
    assert_eq!(sum, (4, -2));
    assert_eq!(r.status().map(|status| status.events), Some(1));
}
