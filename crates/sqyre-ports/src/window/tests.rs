use super::*;
use crate::test_support::window;

#[test]
fn a_label_names_what_is_known() {
    assert_eq!(
        window("Lobby", "game", "/opt/game").label(),
        "Lobby  (game — /opt/game)"
    );
    assert_eq!(window("Lobby", "game", "").label(), "Lobby  (game)");
    assert_eq!(
        window("", "", "/opt/game").label(),
        "(untitled)  (/opt/game)"
    );
    assert_eq!(window(" Lobby ", "", "").label(), "Lobby");
}

#[test]
fn the_process_key_is_path_then_name_then_title() {
    assert_eq!(window("T", "n", "/p").process_key(), "/p");
    assert_eq!(window("T", "n", " ").process_key(), "n");
    assert_eq!(window("T", "", "").process_key(), "T");
    assert_eq!(window("", "", "").process_key(), "");
}

#[test]
fn a_window_is_the_same_with_or_without_its_icon() {
    let mut with_icon = window("T", "n", "/p");
    with_icon.icon = Some(ProcessIcon {
        width: 1,
        height: 1,
        rgba: vec![0; 4],
    });
    assert_eq!(with_icon, window("T", "n", "/p"));
}
