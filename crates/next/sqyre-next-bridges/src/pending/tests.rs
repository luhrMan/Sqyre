use super::*;
use sqyre_next_domain::Key;

fn library() -> Entities<kind::Macro, Macro> {
    let mut macros = Entities::new();
    let with = |hotkey: Vec<Key>, trigger| {
        let mut m = Macro::new(0, hotkey);
        m.meta.hotkey_trigger = trigger;
        m
    };
    let press = HotkeyTrigger::Press;
    let release = HotkeyTrigger::Release;
    macros.insert("Farm".into(), with(vec![Key::Ctrl, Key::F1], press));
    macros.insert("Mine".into(), with(vec![Key::F1, Key::Ctrl], press));
    macros.insert("Fish".into(), with(vec![Key::Ctrl, Key::F1], release));
    macros.insert("Sell".into(), with(Vec::new(), press));
    macros
}

fn names(names: &[&str]) -> Vec<EntityName<kind::Macro>> {
    names.iter().map(|n| EntityName::new(*n)).collect()
}

#[test]
fn macros_sharing_a_chord_and_trigger_are_one_group() {
    let pending = partition_pending(&names(&["Farm", "Fish", "mine", "Farm"]), &library());
    let ctrl_f1 = Chord::new(&[Key::Ctrl, Key::F1]);
    assert_eq!(
        pending.groups,
        vec![
            ChordGroup {
                chord: ctrl_f1.clone(),
                trigger: HotkeyTrigger::Press,
                macros: names(&["Farm", "Mine"]),
            },
            ChordGroup {
                chord: ctrl_f1,
                trigger: HotkeyTrigger::Release,
                macros: names(&["Fish"]),
            },
        ],
        "different triggers stay apart; a repeated name shows once"
    );
    assert!(pending.direct.is_empty());
}

#[test]
fn macros_without_a_hotkey_start_directly() {
    let pending = partition_pending(&names(&["Sell", "Gone", "", "Sell", "Farm"]), &library());
    assert_eq!(pending.direct, names(&["Sell", "Gone"]));
    assert_eq!(pending.groups.len(), 1);
}
