use sqyre_domain::{ActionKind, Key, NavChords};

/// Where a saved [`crate::record::chord::ChordRecordUi`] chord should land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChordRecordTarget {
    /// Pause continue-key or Navigate Key chord when those drafts are open;
    /// otherwise the selected macro's global hotkey.
    #[default]
    Inferred,
    /// A Navigate Select direction / select / back chord on the open draft.
    NavSelect(NavChordSlot),
    /// One key: a Key action's key (or the Settings panic key, which applies
    /// it itself).
    Key,
}

/// Which [`NavChords`] field a Navigate Select recording targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavChordSlot {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
}

impl NavChordSlot {
    pub fn get_mut(self, chords: &mut NavChords) -> &mut Vec<Key> {
        match self {
            Self::Up => &mut chords.up,
            Self::Down => &mut chords.down,
            Self::Left => &mut chords.left,
            Self::Right => &mut chords.right,
            Self::Select => &mut chords.select,
            Self::Back => &mut chords.back,
        }
    }
}

/// Apply a recorded chord. Returns true when `kind` consumed it (so callers
/// should not fall through to the macro hotkey).
pub fn apply_recorded_chord(
    kind: &mut ActionKind,
    recorded: Vec<Key>,
    target: ChordRecordTarget,
) -> bool {
    match target {
        ChordRecordTarget::Inferred => match kind {
            ActionKind::Wait {
                mode: sqyre_domain::WaitMode::ContinueKey,
                continue_key,
                ..
            } => {
                *continue_key = recorded;
                true
            }
            ActionKind::NavigateKey { chord, .. } => {
                *chord = recorded;
                true
            }
            _ => false,
        },
        ChordRecordTarget::Key => match (kind, recorded.into_iter().next()) {
            (ActionKind::Key { key, .. }, Some(recorded)) => {
                *key = recorded;
                true
            }
            _ => false,
        },
        ChordRecordTarget::NavSelect(slot) => {
            if let ActionKind::NavigateSelect(data) = kind {
                *slot.get_mut(&mut data.chords) = recorded;
                true
            } else {
                false
            }
        }
    }
}

pub fn apply_recorded_color(kind: &mut ActionKind, recorded: String) {
    if let ActionKind::FindPixel(d) = kind {
        d.target_color = sqyre_domain::normalize_hex_rgb(&recorded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::PressState;

    #[test]
    fn inferred_applies_to_continue_key_wait_and_nav_key() {
        let mut wait = ActionKind::continue_key_wait("", Vec::new(), false);
        assert!(apply_recorded_chord(
            &mut wait,
            vec![Key::Enter],
            ChordRecordTarget::Inferred,
        ));
        match &wait {
            ActionKind::Wait { continue_key, .. } => {
                assert_eq!(continue_key, &[Key::Enter]);
            }
            other => panic!("unexpected {other:?}"),
        }

        let mut nav = ActionKind::NavigateKey {
            name: "branch".into(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        };
        assert!(apply_recorded_chord(
            &mut nav,
            vec![Key::F1],
            ChordRecordTarget::Inferred,
        ));
        match &nav {
            ActionKind::NavigateKey { chord, .. } => assert_eq!(chord, &[Key::F1]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn nav_select_slot_targets_correct_chord() {
        let mut kind = ActionKind::blank(sqyre_domain::ActionType::NavigateSelect);
        assert!(apply_recorded_chord(
            &mut kind,
            vec![Key::Up],
            ChordRecordTarget::NavSelect(NavChordSlot::Up),
        ));
        assert!(apply_recorded_chord(
            &mut kind,
            vec![Key::Left, Key::Alt],
            ChordRecordTarget::NavSelect(NavChordSlot::Left),
        ));
        match &kind {
            ActionKind::NavigateSelect(data) => {
                assert_eq!(data.chords.up, [Key::Up]);
                assert_eq!(data.chords.left, [Key::Left, Key::Alt]);
                // Default blank chords leave other slots at their starter values.
                assert_eq!(data.chords.down, [Key::Down]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn inferred_skips_unrelated_kinds() {
        let mut key = ActionKind::Key {
            key: Key::Ctrl,
            state: PressState::Tap,
        };
        assert!(!apply_recorded_chord(
            &mut key,
            vec![Key::A],
            ChordRecordTarget::Inferred,
        ));
    }
}
