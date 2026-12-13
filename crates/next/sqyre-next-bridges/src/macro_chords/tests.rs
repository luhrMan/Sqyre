use super::*;

fn binding(name: &str, keys: &[Key], trigger: HotkeyTrigger) -> ChordBinding {
    ChordBinding {
        macro_: EntityName::new(name),
        chord: Chord::new(keys),
        trigger,
    }
}

fn set(keys: &[Key]) -> HashSet<Key> {
    keys.iter().copied().collect()
}

fn names(fired: Vec<EntityName<kind::Macro>>) -> Vec<String> {
    fired.iter().map(|n| n.as_str().to_string()).collect()
}

#[test]
fn a_press_chord_fires_once_per_press() {
    let chords = MacroChords::new();
    chords.set_bindings(vec![
        binding("Farm", &[Key::Ctrl, Key::F1], HotkeyTrigger::Press),
        binding("Empty", &[], HotkeyTrigger::Press),
    ]);
    assert_eq!(chords.bindings().len(), 1, "an empty chord is dropped");
    assert!(chords.on_pressed_keys(&set(&[Key::Ctrl])).is_empty());
    assert_eq!(
        names(chords.on_pressed_keys(&set(&[Key::Ctrl, Key::F1]))),
        ["Farm"]
    );
    assert!(chords
        .on_pressed_keys(&set(&[Key::Ctrl, Key::F1, Key::A]))
        .is_empty());
    chords.on_pressed_keys(&set(&[Key::Ctrl]));
    assert_eq!(
        names(chords.on_pressed_keys(&set(&[Key::Ctrl, Key::F1]))),
        ["Farm"]
    );
}

#[test]
fn a_release_chord_fires_when_every_key_is_up() {
    let chords = MacroChords::new();
    chords.set_bindings(vec![binding(
        "Farm",
        &[Key::Ctrl, Key::F1],
        HotkeyTrigger::Release,
    )]);
    assert!(chords
        .on_pressed_keys(&set(&[Key::Ctrl, Key::F1]))
        .is_empty());
    assert!(
        chords.on_pressed_keys(&set(&[Key::Ctrl])).is_empty(),
        "one key still held"
    );
    assert!(
        chords
            .on_pressed_keys(&set(&[Key::Ctrl, Key::F1]))
            .is_empty(),
        "held again"
    );
    assert!(chords.on_pressed_keys(&set(&[Key::F1])).is_empty());
    assert_eq!(names(chords.on_pressed_keys(&set(&[]))), ["Farm"]);
    assert!(chords.on_pressed_keys(&set(&[])).is_empty());
}

#[test]
fn a_suspend_holds_every_chord_until_the_last_resume() {
    let chords = MacroChords::new();
    chords.set_bindings(vec![binding("Farm", &[Key::F1], HotkeyTrigger::Press)]);
    chords.suspend();
    chords.suspend();
    assert!(chords.is_suspended());
    assert!(chords.on_pressed_keys(&set(&[Key::F1])).is_empty());
    assert_eq!(
        chords.pressed_keys(),
        vec![Key::F1],
        "the pressed set is still kept"
    );
    assert!(!chords.released(&Chord::new(&[Key::F1])));
    chords.resume();
    assert!(chords.on_pressed_keys(&set(&[Key::F1])).is_empty());
    chords.resume();
    chords.resume();
    assert!(!chords.is_suspended());
    assert_eq!(names(chords.on_pressed_keys(&set(&[Key::F1]))), ["Farm"]);
    assert_eq!(chords.between_fires(|| 7), 7);
}

#[test]
fn a_desktop_shortcut_fires_on_its_trigger_edge_and_the_hook_skips_it() {
    let chords = MacroChords::new();
    chords.set_bindings(vec![
        binding("Farm", &[Key::F1], HotkeyTrigger::Press),
        binding("Mine", &[Key::F2], HotkeyTrigger::Release),
    ]);
    let farm = NameKey::of("farm");
    let mine = NameKey::of("Mine");
    assert_eq!(
        chords.on_desktop_shortcut(&farm, ShortcutEdge::Activated),
        None,
        "not the desktop's"
    );
    chords.set_desktop_owned(HashSet::from([farm.clone(), mine.clone()]));
    assert!(
        chords.on_pressed_keys(&set(&[Key::F1])).is_empty(),
        "the hook skips it"
    );
    let fired = |key: &NameKey, edge| {
        chords
            .on_desktop_shortcut(key, edge)
            .map(|n| n.as_str().to_string())
    };
    assert_eq!(
        fired(&farm, ShortcutEdge::Activated).as_deref(),
        Some("Farm")
    );
    assert_eq!(fired(&farm, ShortcutEdge::Deactivated), None);
    assert_eq!(fired(&mine, ShortcutEdge::Activated), None);
    assert_eq!(
        fired(&mine, ShortcutEdge::Deactivated).as_deref(),
        Some("Mine")
    );
    assert_eq!(fired(&NameKey::of("gone"), ShortcutEdge::Activated), None);
    chords.suspend();
    assert_eq!(fired(&farm, ShortcutEdge::Activated), None);
}
