//! Tests of a program's running program: its window picker, its binding and its icon.

use std::sync::Arc;

use sqyre_domain::NameKey;
use sqyre_ports::{FocusError, RgbaIcon};

use crate::data::draft::DataDraft;
use crate::data::window_picker::ProgramIcon;
use crate::data::DataEdits;
use crate::test_support::{
    commit_bound_program, commit_program, data_view, fixture_app, open_data_editor, select_program,
    settle,
};
use crate::view::data::{running_program_path, ProgramListRow};
use crate::SqyreApp;

/// The selected program draft's binding.
fn program_binding(app: &SqyreApp) -> (String, String) {
    match app.data.edited() {
        Some(DataDraft::Program(open)) => (
            open.draft.value.process_path.clone(),
            open.draft.value.window_title.clone(),
        ),
        other => panic!("program draft open, got {}", other.is_some()),
    }
}

/// Open the window picker and wait for its list, which a job reads.
fn pick_window(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    harness.click_label("Pick window");
    settle(harness, "the window list", |app| {
        let picker = app.data.running.picker.as_ref();
        picker.is_some_and(|picker| picker.job.is_none())
    });
    harness.run_steps(2);
}

#[test]
fn an_unbound_program_row_leads_with_the_window_glyph_and_no_folder() {
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            sqyre_ports::test_support::window("Farm Game", "farm", "/games/farm"),
        ]));
    let harness = open_data_editor(app);
    assert_eq!(
        harness.value_of_label("Pick window").as_deref(),
        Some("(none)"),
        "the value is the window picker's button and names no window"
    );
    let state = harness.state();
    assert_eq!(program_binding(state), (String::new(), String::new()));
    assert!(
        state.data.running.icon.is_none(),
        "no loaded process icon stands for an empty binding"
    );
    assert!(
        !harness.has_label("/games/farm"),
        "no folder button stands without a process path"
    );
}

#[test]
fn running_program_leads_with_the_saved_process_icon_when_bound() {
    // A 1x1 red RGBA PNG, the saved icon on disk.
    const PNG: [u8; 70] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), PNG).expect("saved icon");
    let mut harness = open_data_editor(app);
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        matches!(&state.data.running.icon, Some(ProgramIcon::Saved(bytes)) if bytes.as_ref() == PNG.as_slice()),
        "the saved process icon is the leading icon while bound as saved"
    );
    assert!(harness.has_label("Pick window"));
}

/// The whole value opens the picker, and a name too long for it is cut short
/// before Clear and the folder.
#[test]
fn the_running_programs_value_opens_the_window_picker() {
    let title = "Farm Game ".repeat(30);
    let (mut app, _dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", &title);
    let mut harness = open_data_editor(app);
    crate::test_support::use_middle(&mut harness);
    let value = harness.label_rect("Pick window").expect("the value");
    let clear = harness.label_rect("Clear").expect("the eraser");
    let folder = harness.label_rect("/games/farm").expect("the folder");
    assert!(value[2] <= clear[0] && clear[2] <= folder[0]);
    assert!(
        value[2] - value[0] > folder[2] - value[2],
        "it has the room that the buttons leave"
    );
    harness.audit_shot("running-program");
    let middle = [(value[0] + value[2]) / 2.0, (value[1] + value[3]) / 2.0];
    harness.click_at(middle);
    harness.run_steps(2);
    assert!(harness.state().data.running.picker.is_some());
}

#[test]
fn window_picker_keeps_the_window_lists_own_order() {
    use sqyre_ports::test_support::window;
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            window("Zeta Farm", "zeta", "/games/zeta"),
            window("Alpha Fish", "alpha", "/games/alpha"),
        ]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    let state = harness.state();
    let picker = state.data.running.picker.as_ref().expect("picker open");
    let order: Vec<usize> = picker.rows.iter().map(|row| row.window).collect();
    assert_eq!(order, vec![0, 1], "the focuser's order, not A-Z");
    let zeta = *harness
        .rects_containing("Zeta Farm")
        .first()
        .expect("zeta row paints");
    let alpha = *harness
        .rects_containing("Alpha Fish")
        .first()
        .expect("alpha row paints");
    assert!(zeta[1] < alpha[1], "zeta's row stands above alpha's");
}

#[test]
fn window_picker_filter_matches_case_folding_subsequence() {
    use sqyre_ports::test_support::window;
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            window("Farm Game", "farm", "/games/farm"),
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    harness.type_into_label("Search windows", "FRM");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Farm Game"),
        "a case-folding subsequence keeps its row"
    );
    assert!(
        !harness.has_label_contains("Zeta Fish"),
        "the row it does not match goes"
    );
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(program_binding(harness.state()).1, "Farm Game");
}

#[test]
fn window_picker_pick_sets_the_draft_binding() {
    use sqyre_ports::test_support::window;
    let icon = RgbaIcon {
        width: 2,
        height: 2,
        rgba: [255, 0, 0, 255].repeat(4),
    };
    let mut farm = window("Farm Game", "farm", "/games/farm");
    farm.icon = Some(icon.clone());
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            farm.clone(),
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    harness.click_largest_label_containing("Farm Game");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(
        program_binding(state),
        ("/games/farm".to_string(), "Farm Game".to_string()),
        "the pick wrote the draft binding"
    );
    assert!(
        state.data.is_unsaved(DataEdits::Form),
        "the draft is dirty until Save"
    );
    assert!(
        state.data.running.picker.is_none(),
        "the picker closed on pick"
    );
    assert!(
        matches!(&state.data.running.icon, Some(ProgramIcon::Window(picked)) if *picked == icon),
        "the picked window's icon now leads the row"
    );
    assert!(
        harness.has_label("/games/farm"),
        "the folder appears, labelled with the path"
    );
}

#[test]
fn saving_a_picked_binding_saves_the_program_icon() {
    use sqyre_ports::test_support::window;
    let icon = RgbaIcon {
        width: 2,
        height: 2,
        rgba: [255, 0, 0, 255].repeat(4),
    };
    let mut farm = window("Farm Game", "farm", "/games/farm");
    farm.icon = Some(icon);
    let (mut app, dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![farm]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    harness.click_largest_label_containing("Farm Game");
    harness.run_steps(2);
    harness.click_label("Save program");
    harness.run_steps(2);
    let file = dir.path().join("data/images/process/Game.png");
    let bytes = std::fs::read(&file).expect("the picked icon saved with the binding");
    let decoded = image::load_from_memory(&bytes)
        .expect("the saved icon decodes")
        .to_rgba8();
    assert_eq!(decoded.dimensions(), (2, 2));
    assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
    let state = harness.state();
    assert!(
        state.core.cx.program_icon(&NameKey::of("Game")).is_some(),
        "the walk now reads the saved icon for Game"
    );
    harness.click_label("Undo");
    harness.run_steps(2);
    assert!(!file.exists(), "undoing the save takes the icon with it");
}

#[test]
fn saving_a_binding_with_no_icon_drops_the_stale_program_icon() {
    use sqyre_ports::test_support::window;
    let (mut app, dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let icons = dir.path().join("data/images/process");
    std::fs::create_dir_all(&icons).expect("icons folder");
    std::fs::write(icons.join("Game.png"), b"icon-bytes").expect("saved icon");
    app.refresh_derived();
    assert!(
        app.core
            .library
            .program_icons
            .contains_key(&NameKey::of("Game")),
        "the stale icon is loaded before the rebind"
    );
    app.core.platform.adapters.windows = Arc::new(sqyre_ports::test_support::ListedWindows::new(
        vec![window("Zeta Fish", "zeta", "/games/zeta")],
    ));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    harness.click_largest_label_containing("Zeta Fish");
    harness.run_steps(2);
    harness.click_label("Save program");
    harness.run_steps(2);
    assert!(
        !icons.join("Game.png").exists(),
        "the stale icon went with the new binding"
    );
    let state = harness.state();
    assert_eq!(
        program_binding(state),
        ("/games/zeta".to_string(), "Zeta Fish".to_string())
    );
    assert!(
        !state
            .core
            .library
            .program_icons
            .contains_key(&NameKey::of("Game")),
        "no icon stands for the new binding"
    );
}

#[test]
fn window_picker_rows_carry_the_window_icon() {
    use sqyre_ports::test_support::window;
    let icon = RgbaIcon {
        width: 1,
        height: 1,
        rgba: vec![0, 255, 0, 255],
    };
    let mut farm = window("Farm Game", "farm", "/games/farm");
    farm.icon = Some(icon.clone());
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            farm,
            window("Zeta Fish", "zeta", "/games/zeta"),
        ]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    let picker = harness
        .state()
        .data
        .running
        .picker
        .as_ref()
        .expect("picker open");
    assert_eq!(
        picker.rows[0].icon,
        Some(icon),
        "the farm row carries its icon"
    );
    assert!(picker.rows[1].icon.is_none(), "the zeta row carries none");
}

#[test]
fn window_picker_escape_closes_without_picking() {
    let (mut app, _dir) = fixture_app();
    let _game = commit_program(&mut app, "Game");
    select_program(&mut app, _game);
    app.core.platform.adapters.windows =
        Arc::new(sqyre_ports::test_support::ListedWindows::new(vec![
            sqyre_ports::test_support::window("Farm Game", "farm", "/games/farm"),
        ]));
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    harness.type_into_label("Search windows", "farm");
    harness.run_steps(2);
    harness.press_test_key(sqyre_ui::test::TestKey::Escape);
    harness.run_steps(2);
    let state = harness.state();
    assert!(state.data.running.picker.is_none(), "Esc closed the picker");
    assert_eq!(program_binding(state), (String::new(), String::new()));
    assert!(
        !state.data.is_unsaved(DataEdits::Form),
        "nothing was picked"
    );
}

#[test]
fn running_program_clear_empties_the_binding() {
    let (mut app, _dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    // The saved path is the draft's base, so the draft starts clean.
    let mut harness = open_data_editor(app);
    assert!(
        harness.has_label("/games/farm"),
        "the folder stands while bound"
    );
    harness.click_label("Clear");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(
        program_binding(state),
        (String::new(), String::new()),
        "clear emptied both fields"
    );
    assert!(
        state.data.is_unsaved(DataEdits::Form),
        "clearing is a draft edit"
    );
    assert!(state.data.running.icon.is_none(), "no icon stands unbound");
    assert!(
        !harness.has_label("/games/farm"),
        "the folder goes with the path"
    );
}

#[test]
fn running_program_folder_reveals_the_bound_path() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::new());
    app.core.platform.adapters.revealer = revealer.clone();
    let mut harness = open_data_editor(app);
    harness.click_label("/games/farm");
    harness.run_steps(2);
    assert_eq!(
        revealer.revealed(),
        vec![std::path::PathBuf::from("/games/farm")],
        "the folder revealed the tooltip path"
    );
    let problems = harness.state().core.report.problems.lock();
    assert!(
        problems.at(&running_program_path(game)).count() == 0,
        "a successful reveal reports no problem"
    );
}

#[test]
fn running_program_reveal_failure_is_reported_at_the_row() {
    let (mut app, _dir) = fixture_app();
    let game = commit_bound_program(&mut app, "Game", "/games/farm", "Farm Game");
    let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::scripted(
        vec![Err(sqyre_ports::RevealError::NotFound {
            path: std::path::PathBuf::from("/games/farm"),
        })],
    ));
    app.core.platform.adapters.revealer = revealer.clone();
    let mut harness = open_data_editor(app);
    harness.click_label("/games/farm");
    harness.run_steps(3);
    assert_eq!(
        revealer.revealed(),
        vec![std::path::PathBuf::from("/games/farm")],
        "the reveal was attempted at the path"
    );
    let state = harness.state();
    let problems = state.core.report.problems.lock();
    let row_path = running_program_path(game);
    let row_problems: Vec<String> = problems
        .at(&row_path)
        .map(|problem| problem.message.clone())
        .collect();
    assert!(
        row_problems
            .iter()
            .any(|message| message.contains("Could not open folder")),
        "the failure landed as a problem at the row: {row_problems:?}"
    );
    drop(problems);
    let listed = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        let rows = data_view(harness.state_mut()).lists.programs.programs;
        rows.iter().any(
            |row| matches!(row, ProgramListRow::Loaded { id, problem: Some(_), .. } if *id == game),
        )
    };
    assert!(listed(&mut harness), "beside its row in the form");
    crate::test_support::use_middle(&mut harness);
    harness.click_label("Points");
    harness.run_steps(3);
    assert!(
        listed(&mut harness),
        "with the form away, the program's list row has it"
    );
}

#[test]
fn running_program_android_package_reveals_as_app_info_path() {
    let (mut app, _dir) = fixture_app();
    let _game = commit_bound_program(&mut app, "Game", "com.example.game", "Farm Game");
    let revealer = Arc::new(sqyre_ports::test_support::RecordingRevealer::new());
    app.core.platform.adapters.revealer = revealer.clone();
    let mut harness = open_data_editor(app);
    assert!(
        harness.has_label("com.example.game"),
        "the folder's tooltip path is the package"
    );
    harness.click_label("com.example.game");
    harness.run_steps(2);
    assert_eq!(
        revealer.revealed(),
        vec![std::path::PathBuf::from("com.example.game")],
        "the package reached the revealer unchanged (its App info screen)"
    );
}

#[test]
fn window_picker_list_failure_is_reported_at_the_row() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    select_program(&mut app, game);
    app.core.platform.adapters.windows = Arc::new(
        sqyre_ports::test_support::ListedWindows::failing(FocusError::Unsupported),
    );
    let mut harness = open_data_editor(app);
    pick_window(&mut harness);
    let state = harness.state();
    let picker = state.data.running.picker.as_ref().expect("picker open");
    assert!(
        picker
            .error
            .as_deref()
            .is_some_and(|error| error.contains("not supported")),
        "the picker shows why the list failed: {:?}",
        picker.error
    );
    let problems = state.core.report.problems.lock();
    let row_path = running_program_path(game);
    let at_row: Vec<&str> = problems
        .at(&row_path)
        .map(|problem| problem.message.as_str())
        .collect();
    assert!(
        at_row
            .iter()
            .any(|message| message.contains("Could not list windows")),
        "and the failure is a problem at the row: {at_row:?} (all: {:?})",
        problems
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>()
    );
}
