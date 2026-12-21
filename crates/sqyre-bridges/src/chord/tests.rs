use super::*;

#[test]
fn a_chord_is_its_keys_in_order_without_repeats() {
    let a = Chord::new(&[Key::Shift, Key::A, Key::Ctrl, Key::A]);
    let b = Chord::new(&[Key::Ctrl, Key::Shift, Key::A]);
    assert_eq!(a, b);
    assert_eq!(a.keys().len(), 3);
    assert_eq!(a.to_string(), b.to_string());
    assert!(a.to_string().contains(" + "));
    assert!(Chord::new(&[]).is_empty());
}

#[test]
fn a_chord_matches_either_side_of_a_modifier() {
    let ctrl_a = Chord::new(&[Key::Ctrl, Key::A]);
    let rctrl_a = Chord::new(&[Key::RCtrl, Key::A]);
    let right = HashSet::from([Key::RCtrl, Key::A]);
    let left = HashSet::from([Key::Ctrl, Key::A]);
    assert!(ctrl_a.held_in(&right));
    assert!(rctrl_a.held_in(&left));
    assert!(!ctrl_a.released_in(&HashSet::from([Key::RCtrl])));
    assert!(ctrl_a.released_in(&HashSet::from([Key::B])));
    assert!(
        !Chord::new(&[]).held_in(&left),
        "an empty chord never fires"
    );
}
