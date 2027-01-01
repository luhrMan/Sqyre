use super::*;
use crate::{ContinueSource, HookEvent, RecordEvent, Router};
use sqyre_domain::{EntityName, HotkeyTrigger};

fn bridges(macros: &[(&str, &[Key])]) -> Bridges {
    let bridges = Bridges::new(ContinueSource::Keys);
    let bindings = macros.iter().map(|(name, keys)| ChordBinding {
        macro_: EntityName::new(*name),
        chord: Chord::new(keys),
        trigger: HotkeyTrigger::Press,
    });
    bridges.chords.set_bindings(bindings.collect());
    bridges
}

fn suggested(bridges: &Bridges) -> Vec<(String, Option<String>)> {
    shortcut_offers(bridges)
        .into_iter()
        .map(|o| (o.id, o.chord.map(|c| c.to_string())))
        .collect()
}

fn key(router: &mut Router, key: Key, pressed: bool) -> Fired {
    router.route(HookEvent::Key { key, pressed }).run()
}

#[test]
fn the_desktop_is_offered_unshared_hotkeys_stop_failsafe_and_record() {
    let b = bridges(&[
        ("Farm", &[Key::Ctrl, Key::F1]),
        ("Fish", &[Key::F2]),
        ("Mine", &[Key::RCtrl, Key::F1]),
    ]);
    b.panic_key.set(Some(Key::Esc));
    let failsafe = Chord::new(FAILSAFE_KEYS).to_string();
    let row = |id: &str, chord: Option<&str>| (id.to_string(), chord.map(str::to_string));
    assert_eq!(
        suggested(&b),
        [
            row("macro:Fish", Some("f2")),
            row("stop", None),
            row("failsafe", Some(&failsafe)),
            row("record", None),
        ],
        "Farm and Mine share a chord, and a lone Esc is not suggested"
    );
    b.panic_key.set(Some(Key::F12));
    assert_eq!(suggested(&b)[1], row("stop", Some("f12")));
    let side = bridges(&[("Farm", &[Key::Mouse4]), ("Fish", &[Key::F2])]);
    assert_eq!(
        suggested(&side)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        ["macro:Fish", "stop", "failsafe", "record"],
        "a hotkey on a side button stays on the hook"
    );
    side.panic_key.set(Some(Key::Mouse4));
    assert_eq!(
        suggested(&side)[1],
        row("stop", None),
        "a panic key on a side button is not suggested"
    );
    let offers = shortcut_offers(&b);
    assert!(is_macro_offer(&offers[0]));
    assert!(!is_macro_offer(&offers[1]));
}

#[test]
fn a_delivered_macro_fires_once_and_the_hook_skips_it() {
    let b = bridges(&[("Farm", &[Key::F1])]);
    let mut hook = Router::new(b.clone());
    let mut desktop = DesktopShortcuts::new(b);
    desktop.set_owned(["macro:Farm", "stop"]);
    assert!(key(&mut hook, Key::F1, true).macros.is_empty());
    let fired = desktop.on_shortcut("macro:Farm", ShortcutEdge::Activated);
    assert_eq!(fired.macros, [EntityName::new("Farm")]);
    key(&mut hook, Key::F1, false);
    desktop.set_owned([]);
    assert_eq!(key(&mut hook, Key::F1, true).macros.len(), 1);
}

#[test]
fn stop_and_failsafe_raise_the_stop_and_the_hook_keeps_its_own() {
    for (id, stop) in [("stop", Stop::PanicKey), ("failsafe", Stop::Failsafe)] {
        let b = bridges(&[]);
        b.panic_key.set(Some(Key::F12));
        let mut hook = Router::new(b.clone());
        let mut desktop = DesktopShortcuts::new(b.clone());
        desktop.set_owned([id]);
        let fired = desktop.on_shortcut(id, ShortcutEdge::Activated);
        assert_eq!(fired.stop, Some(stop));
        assert!(b.stop.is_raised());
        b.stop.lower();
        desktop.on_shortcut(id, ShortcutEdge::Deactivated);
        assert!(!b.stop.is_raised(), "once per press");
        assert_eq!(key(&mut hook, Key::F12, true).stop, Some(Stop::PanicKey));
    }
}

#[test]
fn the_record_shortcut_starts_on_release_ends_on_press_and_records_neither() {
    let b = bridges(&[]);
    let mut hook = Router::new(b.clone());
    let mut desktop = DesktopShortcuts::new(b.clone());
    key(&mut hook, Key::Ctrl, true);
    key(&mut hook, Key::F9, true);
    assert!(
        !desktop
            .on_shortcut("record", ShortcutEdge::Activated)
            .record
    );
    key(&mut hook, Key::F9, false);
    assert!(
        desktop
            .on_shortcut("record", ShortcutEdge::Deactivated)
            .record
    );
    // The app arms while Ctrl is still down.
    b.recording.arm_over(b.chords.pressed_keys());
    key(&mut hook, Key::Ctrl, false);
    key(&mut hook, Key::A, true);
    key(&mut hook, Key::A, false);
    key(&mut hook, Key::Ctrl, true);
    key(&mut hook, Key::F9, true);
    assert!(
        !desktop
            .on_shortcut("record", ShortcutEdge::Activated)
            .record
    );
    key(&mut hook, Key::F9, false);
    let released = desktop.on_shortcut("record", ShortcutEdge::Deactivated);
    assert!(!released.record, "ending one starts no other");
    let (_, events) = b.recording.take_finished().expect("finished");
    let keys: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RecordEvent::Key { key, pressed, .. } => Some((*key, *pressed)),
            _ => None,
        })
        .collect();
    assert_eq!(keys, [(Key::A, true), (Key::A, false)]);
}

#[test]
fn the_record_shortcut_starts_nothing_while_a_recorder_has_the_keys() {
    let b = bridges(&[]);
    let mut desktop = DesktopShortcuts::new(b.clone());
    b.chords.suspend();
    desktop.on_shortcut("record", ShortcutEdge::Activated);
    assert!(
        !desktop
            .on_shortcut("record", ShortcutEdge::Deactivated)
            .record
    );
    assert_eq!(
        desktop.on_shortcut("gone", ShortcutEdge::Activated),
        Fired::default()
    );
}
