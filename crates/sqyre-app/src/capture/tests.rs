//! Tests of recording a mouse path for a form.

use sqyre_domain::{kind, ActionKind, EntityName, FollowPath, NameKey, PathStep};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::Harness;
use sqyre_ui::{App, Intent, Path, Segment};

use crate::forms::ACTION_FORM;
use crate::test_support::{commit_program, fixture_app, show_right, tagged_macro};
use crate::view::data::DataSelection;
use crate::view::PageKind;
use crate::SqyreApp;

/// Move the mouse through `places` in the recording the button at `button`
/// starts, and press Esc. No hook runs in a test, so it starts none itself.
fn move_through(app: &mut SqyreApp, button: &Path, places: &[(i32, i32)]) {
    app.path_for = app.path_asked_at(button);
    assert!(app.path_for.is_some(), "the button asks for a path");
    let recording = app.core.platform.bridges.recording.clone();
    recording.arm();
    for (x, y) in places {
        recording.pointer_at(*x, *y);
    }
    assert!(recording.on_escape(), "esc finished it");
}

/// Each step's way, whenever it was.
fn ways(steps: &[PathStep]) -> Vec<(i32, i32)> {
    steps.iter().map(|step| (step.dx, step.dy)).collect()
}

/// The steps of the mouse path `name` of `program`.
fn saved(app: &SqyreApp, program: &str, name: &str) -> Vec<(i32, i32)> {
    let library = app.core.library.handle.library();
    let program = library.program(&NameKey::of(program)).expect("program");
    let path = program.mouse_paths.get(&NameKey::of(name)).expect("path");
    ways(path.track.as_ref().expect("its file reads"))
}

#[test]
fn a_follow_path_records_its_path_from_the_picker() {
    let (app, _dir) = fixture_app();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    tagged_macro(harness.state_mut(), "Farm", &[]);
    harness.run_steps(2);
    harness.click_label("Add action");
    harness.run_steps(1);
    harness.click_label("Follow Path");
    harness.run_steps(2);
    show_right(&mut harness);
    harness.open_picker("Path");
    harness.run_steps(3);
    harness.click_button_label("Record Path");
    harness.run_steps(2);
    let field = Path::root()
        .join(ACTION_FORM.iter().copied())
        .child(Segment::Field("path"))
        .child(Segment::Field("record-path"));
    move_through(harness.state_mut(), &field, &[(10, 10), (30, 20), (25, 60)]);
    harness.run_steps(2);

    let app = harness.state();
    assert!(!app.macros.asks_about_recording(), "no actions to add");
    let action = app.macros.edited_action().expect("the form is open");
    let ActionKind::FollowPath(FollowPath { path, start }) = &action.kind else {
        panic!("expected a Follow Path, got {action:?}");
    };
    assert_eq!(path.to_wire(), "temporary~Rec001");
    assert_eq!(start.to_wire(), "temporary~Rec001", "it had none");
    assert_eq!(saved(app, "Temporary", "Rec001"), [(20, 10), (-5, 40)]);

    // The field's icon and its box share its name.
    let named = harness.label_rects("Path").into_iter();
    let widest = named.max_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])));
    let [left, top, right, bottom] = widest.expect("the field shows");
    harness.hover_at([(left + right) / 2.0, (top + bottom) / 2.0]);
    harness.run_steps(3);
    assert!(
        harness.has_label_contains("2 steps, "),
        "its tooltip has it"
    );
    harness.audit_shot("follow-path-form");
}

#[test]
fn a_mouse_path_records_its_steps_from_its_form() {
    let (mut app, _dir) = fixture_app();
    let game = commit_program(&mut app, "Game");
    let place = InProgram {
        program: app
            .core
            .library
            .handle
            .library()
            .target(game)
            .expect("Game"),
        at: (),
        name: EntityName::<kind::MousePath>::new("Sweep"),
    };
    let made = Op::create(place, sqyre_domain::MousePath::default());
    assert!(app.core.commit(vec![made], &Path::root()));
    let library = app.core.library.handle.library();
    let (_, program) = library.programs().by_id(game).expect("Game");
    let sweep = program
        .mouse_paths
        .id(&NameKey::of("Sweep"))
        .expect("Sweep");
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.state_mut().show_page(PageKind::Data);
    let form = DataSelection::MousePath(sweep).path(game);
    harness
        .state_mut()
        .apply(vec![Intent::Select(form.clone())]);
    harness.run_steps(3);
    show_right(&mut harness);
    assert!(harness.has_label("Nothing is recorded yet"));

    let button = form.child(Segment::Field("record-path"));
    harness.click_button_label("Record path");
    harness.run_steps(2);
    move_through(harness.state_mut(), &button, &[(0, 0), (4, 3)]);
    harness.run_steps(3);
    assert_eq!(
        saved(harness.state(), "Game", "Sweep"),
        [(4, 3)],
        "saved at once"
    );
    assert!(harness.has_label("Mouse path"), "it is drawn");

    // A recording in which the mouse stood still changes nothing.
    move_through(harness.state_mut(), &button, &[(9, 9)]);
    harness.run_steps(2);
    assert_eq!(saved(harness.state(), "Game", "Sweep"), [(4, 3)]);

    // A turn outwards, for its drawing.
    let turn = |n: i32| {
        let (angle, far) = (f64::from(n) / 12.0, 3.0 * f64::from(n));
        let (x, y) = (far * angle.cos(), far * angle.sin());
        (500 + x as i32, 500 + y as i32)
    };
    move_through(
        harness.state_mut(),
        &button,
        &(0..200).map(turn).collect::<Vec<_>>(),
    );
    harness.run_steps(3);
    assert!(harness.has_label_contains(" steps, "));
    harness.audit_shot("mouse-path-form");
}
