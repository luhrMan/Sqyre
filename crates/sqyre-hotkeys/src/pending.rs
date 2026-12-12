//! Group macro names queued by hotkey fires (and overlay clicks) by the chord
//! that fired them, so a host can offer a chooser when several macros share one.

use crate::MacroHotkeyBinding;
use sqyre_domain::HotkeyTrigger;
use sqyre_domain::Macro;
use std::collections::{BTreeMap, HashSet};

/// Macros sharing one chord: `(normalized chord, trigger, macro names)`.
pub type ChordGroup = (String, HotkeyTrigger, Vec<String>);

/// Normalized chord key (`"ctrl+f1"`) + trigger.
pub type ChordKey = (String, HotkeyTrigger);

fn macro_chord(m: &Macro) -> Option<ChordKey> {
    let trigger = m.hotkey_trigger;
    let chord = MacroHotkeyBinding::new(m.name.clone(), m.hotkey.clone(), trigger).chord;
    let name = sqyre_domain::join_keys(&chord, "+");
    (!chord.is_empty()).then_some((name, trigger))
}

/// Chord of the macro named `name`, if it has one.
pub fn chord_of(name: &str, macros: &[Macro]) -> Option<ChordKey> {
    macros.iter().find(|m| m.name == name).and_then(macro_chord)
}

/// Group pending macro names by normalized chord + trigger.
/// Returns groups of unique macro names (order preserved within each group).
fn group_pending_by_chord(pending: &[String], macros: &[Macro]) -> Vec<ChordGroup> {
    let by_name: BTreeMap<&str, &Macro> = macros.iter().map(|m| (m.name.as_str(), m)).collect();

    // Preserve first-seen chord order from pending.
    let mut order: Vec<ChordKey> = Vec::new();
    let mut groups: BTreeMap<ChordKey, Vec<String>> = BTreeMap::new();

    for name in pending {
        let Some((chord_key, trigger)) = by_name.get(name.as_str()).and_then(|m| macro_chord(m))
        else {
            continue;
        };
        let key = (chord_key.clone(), trigger);
        let entry = groups.entry(key.clone()).or_default();
        if !entry.iter().any(|n| n == name) {
            if entry.is_empty() {
                order.push((chord_key, trigger));
            }
            entry.push(name.clone());
        }
    }

    order
        .into_iter()
        .filter_map(|(chord_key, trigger)| {
            let names = groups.remove(&(chord_key.clone(), trigger))?;
            Some((chord_key, trigger, names))
        })
        .collect()
}

/// Split pending names into hotkey-chord groups vs direct starts.
///
/// Overlay button clicks share the hotkey queue. Chord grouping
/// skips macros with no chord, so those names (and unknown/case-mismatched
/// names) must still be started by exact name.
pub fn partition_pending(pending: &[String], macros: &[Macro]) -> (Vec<ChordGroup>, Vec<String>) {
    let groups = group_pending_by_chord(pending, macros);
    let in_group: HashSet<&str> = groups
        .iter()
        .flat_map(|(_, _, names)| names.iter().map(String::as_str))
        .collect();
    let mut seen = HashSet::new();
    let mut direct = Vec::new();
    for name in pending {
        let n = name.as_str();
        if n.trim().is_empty() || in_group.contains(n) || !seen.insert(n) {
            continue;
        }
        direct.push(name.clone());
    }
    (groups, direct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Macro;

    fn m(name: &str, hotkey: &[&str], trigger: &str) -> Macro {
        let mut macro_ = Macro::new(name, 0, Vec::new());
        macro_.hotkey = hotkey
            .iter()
            .map(|s| sqyre_domain::Key::try_parse(s).expect("known key"))
            .collect();
        macro_.hotkey_trigger = HotkeyTrigger::try_parse(trigger).expect("known trigger");
        macro_
    }

    #[test]
    fn groups_same_chord_together() {
        let macros = vec![
            m("A", &["ctrl", "a"], "press"),
            m("B", &["ctrl", "a"], "press"),
            m("C", &["ctrl", "b"], "press"),
        ];
        let pending = vec!["A".into(), "B".into(), "C".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 2);
        let ab = groups
            .iter()
            .find(|(_, _, names)| names.len() == 2)
            .expect("pair");
        assert_eq!(ab.2, vec!["A".to_string(), "B".to_string()]);
        let c = groups
            .iter()
            .find(|(_, _, names)| names.len() == 1)
            .unwrap();
        assert_eq!(c.2, vec!["C".to_string()]);
    }

    #[test]
    fn different_triggers_stay_separate() {
        let macros = vec![m("A", &["f1"], "press"), m("B", &["f1"], "release")];
        let pending = vec!["A".into(), "B".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn dedups_repeated_pending_names() {
        let macros = vec![m("A", &["f1"], "press"), m("B", &["f1"], "press")];
        let pending = vec!["A".into(), "A".into(), "B".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].2, vec!["A".to_string(), "B".to_string()]);
    }

    #[test]
    fn overlay_macros_without_hotkey_start_directly() {
        let macros = vec![
            m("Hot", &["f1"], "press"),
            Macro::new("NoKey", 0, Vec::new()),
        ];
        let pending = vec!["NoKey".into(), "Hot".into(), "NoKey".into()];
        let (groups, direct) = partition_pending(&pending, &macros);
        assert_eq!(direct, vec!["NoKey".to_string()]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].2, vec!["Hot".to_string()]);
    }

    #[test]
    fn unknown_pending_name_is_direct() {
        let macros = vec![m("Hot", &["f1"], "press")];
        let pending = vec!["Missing".into()];
        let (groups, direct) = partition_pending(&pending, &macros);
        assert!(groups.is_empty());
        assert_eq!(direct, vec!["Missing".to_string()]);
    }
}
