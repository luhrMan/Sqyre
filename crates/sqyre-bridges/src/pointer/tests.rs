use super::*;

#[test]
fn each_button_latches_on_its_own() {
    let buttons = PointerButtons::new();
    for button in [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::Mouse4,
        MouseButton::Mouse5,
    ] {
        buttons.set(button, true);
        assert!(buttons.is_down(button));
        buttons.set(button, false);
        assert!(!buttons.is_down(button));
    }
    buttons.set(MouseButton::Right, true);
    assert!(!buttons.is_down(MouseButton::Left));
    buttons.release_all();
    assert!(!buttons.is_down(MouseButton::Right));
}

#[test]
fn the_panic_key_is_shared() {
    let key = PanicKey::new(Some(Key::F12));
    let hook = key.clone();
    assert_eq!(hook.get(), Some(Key::F12));
    key.set(None);
    assert_eq!(hook.get(), None);
}
