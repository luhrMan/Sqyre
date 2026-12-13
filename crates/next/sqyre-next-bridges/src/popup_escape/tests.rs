use super::*;

#[test]
fn a_claiming_popup_takes_esc_once() {
    let popup = PopupEscape::new();
    assert!(!popup.on_escape(), "unclaimed: Esc goes on");
    assert!(!popup.take());
    popup.claim(true);
    assert!(popup.on_escape());
    assert!(popup.take());
    assert!(!popup.take());
    popup.on_escape();
    popup.claim(true);
    assert!(popup.take(), "claiming again keeps the press");
    popup.on_escape();
    popup.claim(false);
    assert!(!popup.take(), "a release drops it");
}
