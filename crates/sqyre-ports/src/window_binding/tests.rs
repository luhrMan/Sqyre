use super::*;
use crate::test_support::{window, ListedWindows};

fn binding(path: &str, title: &str) -> WindowBinding {
    WindowBinding {
        process_path: path.into(),
        window_title: title.into(),
    }
}

#[test]
fn a_process_matches_by_its_path_ignoring_case() {
    let game = window("Lobby", "DemoGame", "/opt/demo/bin/DemoGame");
    assert!(binding("/opt/demo/bin/DemoGame", "").matches(&game));
    assert!(binding(" /OPT/demo/bin/demogame ", "").matches(&game));
    let win = window("Lobby", "Game.exe", r"C:\Games\Demo\Game.exe");
    assert!(binding(r"c:\games\demo\GAME.EXE", "").matches(&win));
    assert!(!binding("/opt/other/OtherApp", "").matches(&game));
}

#[test]
fn a_process_matches_by_its_executable_name_on_every_os() {
    let game = window("Lobby", "DemoGame", "/opt/demo/bin/DemoGame");
    assert!(binding("DemoGame", "").matches(&game));
    assert!(binding("/elsewhere/demogame", "").matches(&game));
    let win = window("Lobby", "Game.exe", r"C:\Games\Demo\Game.exe");
    assert!(binding(r"D:\Copy\Game.exe", "").matches(&win));
    assert!(binding("/mnt/c/Games/Game.exe", "").matches(&win));
}

#[test]
fn a_window_without_a_path_matches_by_its_process_name() {
    let sandboxed = window("Lobby", "DemoGame", "");
    assert!(binding("demogame", "").matches(&sandboxed));
    assert!(binding("/opt/demo/bin/DemoGame", "").matches(&sandboxed));
    assert!(!binding("/opt/other/OtherApp", "").matches(&sandboxed));
}

#[test]
fn the_wine_preloaders_are_one_process() {
    let proton = window("Game", "", "/home/u/proton/bin/wine-preloader");
    assert!(binding("/home/u/proton/bin/wine64-preloader", "Game").matches(&proton));
    let by_name = window("Game", "wine64-preloader", "");
    assert!(binding("/x/wine-preloader", "Game").matches(&by_name));
}

#[test]
fn a_title_stored_as_the_process_key_matches_the_title() {
    let flatpak = window("Demo Game", "", "");
    assert!(binding("demo game", "").matches(&flatpak));
    let with_path = window("Demo Game", "demo", "/app/bin/demo");
    assert!(binding("Demo Game", "").matches(&with_path));
}

#[test]
fn a_title_must_match_exactly_when_the_binding_has_one() {
    let lobby = window("Lobby", "GameThread", "/opt/g/GameThread");
    assert!(binding("/opt/g/GameThread", " Lobby ").matches(&lobby));
    assert!(!binding("/opt/g/GameThread", "lobby").matches(&lobby));
    assert!(!binding("/opt/g/GameThread", "Match").matches(&lobby));
    assert!(binding("/opt/g/GameThread", "").matches(&lobby));
    assert!(
        binding("", "Lobby").matches(&lobby),
        "an empty path is any process"
    );
}

#[test]
fn pick_takes_the_first_window_that_matches() {
    let windows = [
        window("Match", "GameThread", "/opt/a/GameThread"),
        window("Lobby", "Launcher", "/opt/b/Launcher"),
        window("Lobby", "GameThread", "/opt/a/GameThread"),
    ];
    assert_eq!(
        binding("/opt/a/GameThread", "Lobby").pick(&windows),
        Some(&windows[2])
    );
    assert_eq!(
        binding("/opt/a/GameThread", "").pick(&windows),
        Some(&windows[0])
    );
    assert_eq!(binding("/opt/a/GameThread", "Menu").pick(&windows), None);
}

#[test]
fn focus_lists_picks_and_activates() {
    let focuser = ListedWindows::new(vec![
        window("Notes", "notes", "/usr/bin/notes"),
        window("Lobby", "game", "/opt/game"),
    ]);
    let got = focus(&focuser, &binding("/opt/game", "Lobby")).expect("focused");
    assert_eq!(got, window("Lobby", "game", "/opt/game"));
    assert_eq!(focuser.activated(), [window("Lobby", "game", "/opt/game")]);

    let err = focus(&focuser, &binding("/opt/game", "Menu")).unwrap_err();
    assert!(matches!(err, FocusError::NotFound { .. }));
    assert_eq!(
        err.to_string(),
        "no open window matches \"Menu\" of \"/opt/game\""
    );
    assert_eq!(focuser.activated().len(), 1, "nothing activated on a miss");
}

#[test]
fn a_binding_comes_from_a_focus_window_action() {
    let action = FocusWindow {
        process_path: "/opt/game".into(),
        window_title: "Lobby".into(),
        previous: false,
    };
    assert_eq!(WindowBinding::from(&action), binding("/opt/game", "Lobby"));
    assert_eq!(binding("/opt/game", "").to_string(), "\"/opt/game\"");
}
