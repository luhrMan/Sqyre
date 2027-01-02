//! Tests of the optional parts: installing them, and what says one is missing.

use sqyre_domain::ActionType;
use sqyre_ports::test_support::{FakeParts, ScriptedPicker};
use sqyre_ui::{App, Intent, ProblemMark, Segment};

use super::*;
use crate::test_support::{app_with_macro, first_macro, insert_action, macro_rows, noto, wait_for};
use crate::view::macros::MacroListRow;
use crate::view::PageKind;
use crate::SqyreApp;

/// An app whose macro reads text, with no part installed.
fn app_that_reads() -> (SqyreApp, Arc<FakeParts>, tempfile::TempDir) {
    let (mut app, dir, ..) = app_with_macro();
    let parts = Arc::new(FakeParts::with_font(noto()));
    app.core.platform.adapters.parts = parts.clone();
    app.core.platform.adapters.ocr = parts.clone();
    insert_action(&mut app, ActionType::Ocr);
    app.refresh_derived();
    (app, parts, dir)
}

fn press(app: &mut SqyreApp, press: PartPress) {
    let path = Path::root().child(Segment::Field(press.field()));
    app.apply(vec![Intent::Edited(path)]);
    wait_for(app, "the part's job", |app| {
        app.poll();
        app.parts.is_idle()
    });
}

/// Whether the macro's row says that it cannot read text.
fn cannot_read_is_marked(app: &mut SqyreApp) -> bool {
    macro_mark(app).is_some_and(|mark| mark.text().contains("Text recognition is not installed"))
}

fn macro_mark(app: &mut SqyreApp) -> Option<ProblemMark> {
    let id = first_macro(app);
    macro_rows(app).iter().find_map(|row| match row {
        MacroListRow::Macro {
            id: of, problem, ..
        } if *of == id => problem.clone(),
        _ => None,
    })
}

#[test]
fn a_macro_that_reads_text_is_marked_until_text_recognition_is_installed() {
    let (mut app, _parts, _dir) = app_that_reads();
    assert!(cannot_read_is_marked(&mut app));
    let read = first_macro_ocr(&app);
    let marks = crate::test_support::macros_view(&mut app).rows.to_vec();
    let of_action = marks.iter().find(|row| row.node.owner() == read);
    let mark = of_action
        .and_then(|row| row.problem.clone())
        .expect("marked");

    app.apply(vec![Intent::GoTo(mark.target().clone())]);
    assert_eq!(app.page, PageKind::Settings);
    let shown = crate::test_support::settings_view(&mut app).selected;
    assert_eq!(shown, SettingsSection::Downloads);

    press(&mut app, PartPress::Install(OptionalPart::TextRecognition));
    assert!(!cannot_read_is_marked(&mut app));
    press(&mut app, PartPress::Remove(OptionalPart::TextRecognition));
    assert!(cannot_read_is_marked(&mut app));
}

#[test]
fn a_run_that_cannot_read_says_where_to_install_it_until_it_is() {
    let (mut app, _parts, _dir) = app_that_reads();
    let name = crate::test_support::macro_names(&app).remove(0);
    let action = first_macro_ocr(&app);
    let error = RunError::Action {
        macro_: sqyre_domain::EntityName::new(name),
        action,
        kind: ActionType::Ocr,
        source: Box::new(OcrError::NotInstalled.into()),
    };
    let problem = run_problem(Path::action(action), &error);
    let scope = Path::macro_(first_macro(&app));
    app.core.report.run_failed(scope, problem);
    let marked = |app: &SqyreApp| {
        let problems = app.core.report.problems.lock();
        ProblemMark::of(problems.iter()).map(|mark| mark.target().clone())
    };
    assert_eq!(marked(&app), Some(SettingsSection::Downloads.path()));
    press(&mut app, PartPress::Install(OptionalPart::TextRecognition));
    assert_eq!(marked(&app), None);
}

fn first_macro_ocr(app: &SqyreApp) -> EntityId<kind::Action> {
    let library = app.core.library.handle.library();
    let (_, macro_) = library.macros().by_id(first_macro(app)).expect("there");
    let mut found = None;
    macro_.root.walk(&mut |action| {
        if matches!(action.kind, ActionKind::Ocr(_)) {
            found = Some(action.id);
        }
    });
    found.expect("the macro reads text")
}

#[test]
fn a_part_that_cannot_be_downloaded_says_why_and_can_be_added_from_a_file() {
    let (mut app, parts, _dir) = app_that_reads();
    parts.set_offline(true);
    press(&mut app, PartPress::Install(OptionalPart::ColourEmojis));
    let said = crate::test_support::problems_at(&app, &SettingsSection::Downloads.path());
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("no network"), "{said:?}");
    assert!(app.core.cx.emoji_font().is_none());

    let picked = Ok(PickOutcome::Picked(PathBuf::from("/tmp/font.ttf")));
    app.core.platform.adapters.picker = Arc::new(ScriptedPicker::new(vec![picked]));
    press(&mut app, PartPress::AddFile);
    let said = crate::test_support::problems_at(&app, &SettingsSection::Downloads.path());
    assert!(said.is_empty(), "{said:?}");
    assert!(
        app.core.cx.emoji_font().is_some(),
        "emojis have colours now"
    );
    press(&mut app, PartPress::Remove(OptionalPart::ColourEmojis));
    assert!(app.core.cx.emoji_font().is_none());
}

#[test]
fn nothing_is_removed_during_a_run() {
    let (mut app, parts, _dir) = app_that_reads();
    press(&mut app, PartPress::Install(OptionalPart::TextRecognition));
    crate::test_support::pretend_run(&mut app);
    press(&mut app, PartPress::Remove(OptionalPart::TextRecognition));
    assert!(parts.is_installed(OptionalPart::TextRecognition));
    crate::test_support::forget_run(&mut app);
}

#[test]
fn a_file_is_put_in_place_by_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let parts = PartsFolder::new(dir.path().join("parts"));
    let given = dir.path().join("renamed by the browser (1)");
    std::fs::write(&given, b"something else").unwrap();
    assert!(parts.add_file(&given).is_err());
    std::fs::write(&given, noto()).unwrap();
    parts.add_file(&given).expect("a part's file");
    assert!(parts.is_installed(OptionalPart::ColourEmojis));
    assert!(!parts.is_installed(OptionalPart::TextRecognition));
    assert_eq!(parts.emoji_font(), Some(noto()));

    std::fs::write(parts.path(&EMOJI_FONT[0]), b"damaged").unwrap();
    assert_eq!(parts.emoji_font(), None, "never drawn with");
    parts.remove(OptionalPart::ColourEmojis).expect("removed");
    parts
        .remove(OptionalPart::ColourEmojis)
        .expect("already gone");
    assert!(!parts.is_installed(OptionalPart::ColourEmojis));
}

/// Every button is one the section's presses are told by.
#[test]
fn each_button_of_the_section_is_its_press() {
    for press in PartPress::ALL {
        assert_eq!(PartPress::of(press.field()), Some(press));
    }
}

#[test]
fn audit_scene_optional_downloads_screenshot() {
    let (mut app, _parts, _dir) = app_that_reads();
    press(&mut app, PartPress::Install(OptionalPart::ColourEmojis));
    app.apply(vec![Intent::GoTo(SettingsSection::Downloads.path())]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    assert!(harness.has_label("Install Text recognition"));
    assert!(harness.has_label("Remove Colour emojis"));
    assert!(harness.has_label("Add a downloaded file"));
    harness.audit_shot("settings-optional-downloads");
    let read = first_macro_ocr(harness.state());
    harness
        .state_mut()
        .apply(vec![Intent::GoTo(Path::action(read))]);
    harness.run_steps(4);
    harness.audit_shot("ocr-not-installed");
}

/// Settings installs the files under the names OCR reads them by.
#[test]
fn the_installed_models_are_the_ones_ocr_reads() {
    let installed: Vec<&str> = TEXT_MODELS.iter().map(|file| file.name).collect();
    assert_eq!(installed, sqyre_vision::MODEL_FILES);
}
