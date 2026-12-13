//! The tap fed by hand, headless: the same effects as the bridges' own
//! router tests, from the kept hooks' events.

use super::*;
use sqyre_domain::Key as OldKey;
use sqyre_domain::MouseButton as OldButton;
use sqyre_hotkeys::HookEvent as Old;
use sqyre_next_bridges::{Chord, ChordBinding, ContinueSource, Stop};
use sqyre_next_domain::{EntityName, HotkeyTrigger, Key};

fn feed(panic_key: Option<Key>) -> (Arc<Feed>, Bridges, Arc<Mutex<Vec<Fired>>>) {
    let bridges = Bridges::new(ContinueSource::Keys);
    bridges.panic_key.set(panic_key);
    let fired = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&fired);
    let feed = Arc::new(Feed {
        router: Mutex::new(Router::new(bridges.clone())),
        on_fired: Arc::new(move |f| sink.lock().push(f)),
    });
    (feed, bridges, fired)
}

fn key(feed: &Feed, key: OldKey, pressed: bool) {
    deliver(feed, Old::Key { key, pressed });
}

#[test]
fn a_kept_hook_event_fires_a_chord_and_the_panic_key_through_the_router() {
    let (feed, bridges, fired) = feed(Some(Key::F12));
    bridges.chords.set_bindings(vec![ChordBinding {
        macro_: EntityName::new("Farm"),
        chord: Chord::new(&[Key::Ctrl, Key::F1]),
        trigger: HotkeyTrigger::Press,
    }]);
    key(&feed, OldKey::Ctrl, true);
    key(&feed, OldKey::F1, true);
    key(&feed, OldKey::F1, false);
    key(&feed, OldKey::Ctrl, false);
    key(&feed, OldKey::F12, true);
    key(&feed, OldKey::F12, false);
    let fired = fired.lock();
    assert_eq!(fired.len(), 2, "{fired:?}");
    assert_eq!(fired[0].macros, vec![EntityName::new("Farm")]);
    assert_eq!(fired[1].stop, Some(Stop::PanicKey));
    assert!(bridges.stop.is_raised());
}

#[test]
fn a_held_ctrl_alt_shift_esc_is_the_failsafe() {
    let (feed, bridges, fired) = feed(None);
    for k in [OldKey::Ctrl, OldKey::Alt, OldKey::Shift, OldKey::Esc] {
        key(&feed, k, true);
    }
    assert_eq!(
        fired.lock().last().and_then(|f| f.stop),
        Some(Stop::Failsafe)
    );
    assert!(bridges.stop.is_raised());
}

#[test]
fn buttons_and_moves_fire_nothing_and_moves_are_unwanted_until_a_bridge_asks() {
    let (feed, bridges, fired) = feed(Some(Key::F12));
    deliver(
        &feed,
        Old::Button {
            button: OldButton::Left,
            pressed: true,
            at: Some((3, 4)),
        },
    );
    deliver(&feed, Old::Move { x: 1, y: 2 });
    assert!(fired.lock().is_empty());
    assert!(!bridges.wants_moves());
}
