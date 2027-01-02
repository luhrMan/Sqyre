//! Tests of the templates: that each makes macros that run as they say, and
//! of their popup.

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, ActionKind, EntityName, Key, MouseButton, NameKey};
use sqyre_executor::Launch;
use sqyre_ports::test_support::{
    RecordingInput, ScriptedOcr, ScriptedPixels, ScriptedSearch, Sent,
};
use sqyre_ports::{DesktopRect, Hit, OcrOutput, OcrWord, SearchOutput, Stroke};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Command, Intent, Segment, Submenu};

use super::TEMPLATES;
use crate::test_support::{
    commit_item, commit_program, commit_variant, fixture_app, forget_run, macro_names, pretend_run,
    search_palette, wait_for,
};
use crate::view::macros::{templates_path, MacroCenterKind};
use crate::view::PageKind;
use crate::SqyreApp;

/// Pick the template named `name`.
fn pick(app: &mut SqyreApp, name: &str) {
    let mut templates = TEMPLATES.iter();
    let index = templates.position(|t| t.name == name).expect("a template");
    let path = templates_path().child(Segment::Index(index));
    app.apply(vec![Intent::Run(path, Command::New)]);
}

/// Run the template named `name` from its start to its end, each Prompt
/// answered with the next of `answers` and F8 pressed while it waits.
/// Returns what it sent to the mouse, the keyboard and the clipboard.
fn run(app: &mut SqyreApp, name: &str, answers: &[&[&str]]) -> Vec<Sent> {
    let input = Arc::new(RecordingInput::new());
    app.core.platform.adapters.input = input.clone();
    pick(app, name);
    app.launch(&EntityName::<kind::Macro>::new(name), Launch::Hotkey);
    let mut answers = answers.iter();
    let mut answered = None;
    wait_for(app, name, |app| {
        app.poll_run();
        let asked = app.core.platform.prompts.pending();
        if let Some(asked) = asked.filter(|asked| answered != Some(asked.id)) {
            let answer = answers.next().expect("no more Prompts than answers");
            let answer = answer.iter().map(ToString::to_string).collect();
            assert!(app.core.platform.prompts.answer(asked.id, answer));
            answered = Some(asked.id);
        }
        let waits = &app.core.platform.bridges.continue_wait;
        waits.on_pressed_keys(&HashSet::from([Key::F8]));
        waits.on_pressed_keys(&HashSet::new());
        !app.run.is_running()
    });
    assert!(
        answers.next().is_none(),
        "{name}: every answer was asked for"
    );
    let problems = app.core.report.problems.lock();
    let problems: Vec<_> = problems.iter().map(|p| p.message.clone()).collect();
    assert!(problems.is_empty(), "{name}: {problems:?}");
    input.sent()
}

/// Where the left button was clicked: after which move.
fn clicks(sent: &[Sent]) -> Vec<Option<(i32, i32)>> {
    let mut at = None;
    let mut clicks = Vec::new();
    for sent in sent {
        match sent {
            Sent::Move { x, y, .. } => at = Some((*x, *y)),
            Sent::Button(MouseButton::Left, Stroke::Down) => clicks.push(at),
            _ => {}
        }
    }
    clicks
}

/// What was typed, a Tab and an Enter as their characters.
fn typed(sent: &[Sent]) -> String {
    let typed = sent.iter().filter_map(|sent| match sent {
        Sent::Char(c) => Some(*c),
        Sent::Key(Key::Tab, Stroke::Down) => Some('\t'),
        Sent::Key(Key::Enter, Stroke::Down) => Some('\n'),
        _ => None,
    });
    typed.collect()
}

fn clipboard(sent: &[Sent]) -> Vec<&str> {
    let texts = sent.iter().filter_map(|sent| match sent {
        Sent::Clipboard(text) => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

fn reads(words: &[(&str, DesktopRect)]) -> Arc<ScriptedOcr> {
    let words = words.iter().map(|(text, rect)| OcrWord {
        text: (*text).to_string(),
        rect: *rect,
    });
    Arc::new(ScriptedOcr::new(vec![Ok(OcrOutput {
        words: words.collect(),
        steps: Vec::new(),
    })]))
}

#[test]
fn each_template_makes_a_macro_that_can_run_in_one_step() {
    for template in TEMPLATES {
        let (mut app, _dir) = fixture_app();
        app.macros.show_center(MacroCenterKind::YamlBuilder);
        pick(&mut app, template.name);
        let names = macro_names(&app);
        assert_eq!(names.len(), 1 + template.runs.len(), "{names:?}");
        let id = app.macros.selected().expect("it is selected");
        let library = app.core.library.handle.library();
        let (name, _) = library.macros().by_id(id).expect("it is there");
        assert_eq!(name.as_str(), template.name);
        assert!(app.macros.shows(MacroCenterKind::Tree));
        for (id, name, _) in library.macros().entries() {
            assert!(matches!(library.runnable(id), Some(Ok(_))), "{name}");
            let findings = library.action_findings(id);
            let found = findings.map_or(0, |f| f.errors.len() + f.warnings.len());
            assert_eq!(found, 0, "{name}: {findings:?}");
        }
        app.core.undo();
        assert!(macro_names(&app).is_empty(), "one step took it all back");
    }
}

#[test]
fn a_template_picked_again_gets_free_names_and_runs_its_own_macros() {
    let (mut app, _dir) = fixture_app();
    pick(&mut app, "Run Two Macros in a Row");
    pick(&mut app, "Run Two Macros in a Row");
    let library = app.core.library.handle.library();
    let second = NameKey::of("Run Two Macros in a Row 2");
    let macro_ = library.macro_(&second).expect("the second");
    let runs = macro_
        .root
        .children()
        .iter()
        .map(|action| match &action.kind {
            ActionKind::RunMacro(run) => run.macro_name.as_str(),
            other => panic!("not a Run Macro: {other:?}"),
        });
    let runs: Vec<&str> = runs.collect();
    assert_eq!(runs, ["Save a Note 2", "Paste the Clipboard 2"]);
}

#[test]
fn the_auto_clicker_clicks_as_often_as_answered() {
    let (mut app, _dir) = fixture_app();
    let sent = run(&mut app, "Auto Clicker", &[&["3", "1"]]);
    assert_eq!(clicks(&sent), [None; 3], "where the pointer is");
}

#[test]
fn the_saved_message_is_typed_with_the_name() {
    let (mut app, _dir) = fixture_app();
    let sent = run(&mut app, "Type a Saved Message", &[&["Sam"]]);
    let message = "Hello Sam, thank you for your message. I will get back to you soon.";
    assert_eq!(typed(&sent), message);
}

#[test]
fn the_color_is_clicked_once_where_it_shows() {
    let (mut app, _dir) = fixture_app();
    let shows = vec![vec![], vec![(40, 50), (90, 50)]];
    app.core.platform.adapters.pixels = Arc::new(ScriptedPixels::new(shows));
    let answers: &[&[&str]] = &[&["General~Monitor 1", "#2ECC40"]];
    let sent = run(&mut app, "Click When a Color Appears", answers);
    assert_eq!(clicks(&sent), [Some((40, 50))]);
}

#[test]
fn the_text_read_goes_to_the_clipboard() {
    let (mut app, _dir) = fixture_app();
    let word = DesktopRect::new(0, 0, 10, 10);
    app.core.platform.adapters.ocr = reads(&[("Total", word), ("42", word)]);
    let answers: &[&[&str]] = &[&["General~Monitor 1"]];
    let sent = run(&mut app, "Read Text to Clipboard", answers);
    assert_eq!(clipboard(&sent), ["Total 42"]);
}

#[test]
fn each_find_of_the_item_is_clicked() {
    let (mut app, _dir) = fixture_app();
    let program = commit_program(&mut app, "Game");
    let item = commit_item(&mut app, program, "Bag");
    commit_variant(&mut app, item, "Original", b"icon");
    let hit = |x| Hit {
        x,
        y: 100,
        score: 1.0,
    };
    let search = ScriptedSearch::by(move |_| SearchOutput {
        hits: vec![hit(100), hit(300)],
        template_size: (20, 20),
        ..ScriptedSearch::nothing()
    });
    app.core.platform.adapters.templates = Arc::new(search);
    let answers: &[&[&str]] = &[&["Game~Bag", "General~Monitor 1"]];
    let sent = run(&mut app, "Find an Item and Click It", answers);
    assert_eq!(clicks(&sent), [Some((110, 110)), Some((310, 110))]);
}

#[test]
fn the_list_is_typed_from_the_row_answered() {
    let (mut app, _dir) = fixture_app();
    let sent = run(&mut app, "Fill In a List Row by Row", &[&["2"]]);
    assert_eq!(typed(&sent), "Bread\t1\nMilk\t2\n");
}

#[test]
fn every_picked_cell_is_clicked_in_its_middle() {
    let (mut app, _dir) = fixture_app();
    let answers: &[&[&str]] = &[&["General~Monitor 1@1,1-1,2"]];
    let sent = run(&mut app, "Click Every Cell in a Grid", answers);
    assert_eq!(clicks(&sent), [Some((480, 270)), Some((1440, 270))]);
}

#[test]
fn the_watched_text_is_clicked_or_saved_as_answered() {
    let ready = DesktopRect::new(100, 200, 20, 10);
    let words = [("Match", ready), ("Ready", ready)];
    for (click, clicked) in [("Yes", true), ("no", false)] {
        let (mut app, dir) = fixture_app();
        app.core.platform.adapters.ocr = reads(&words);
        let answers: &[&[&str]] = &[&["ready", "General~Monitor 1", click]];
        let sent = run(&mut app, "Watch for Text, Then Act", answers);
        let file = dir.path().join("data/variables/seen-text.txt");
        let saved = std::fs::read_to_string(file).ok();
        if clicked {
            assert_eq!(clicks(&sent), [Some((110, 205))]);
            assert_eq!(saved, None);
        } else {
            assert_eq!(clicks(&sent), []);
            assert_eq!(saved.as_deref(), Some("Match Ready\n"));
        }
    }
}

#[test]
fn the_chain_saves_the_note_then_pastes_it() {
    let (mut app, dir) = fixture_app();
    let sent = run(&mut app, "Run Two Macros in a Row", &[&["Buy milk"]]);
    let file = dir.path().join("data/variables/notes.txt");
    let notes = std::fs::read_to_string(file).expect("the notes");
    assert_eq!(notes, "Buy milk\n");
    assert_eq!(clipboard(&sent), ["Buy milk"]);
    let copied = sent.iter().position(|s| matches!(s, Sent::Clipboard(_)));
    let pasted = sent.iter().position(|s| matches!(s, Sent::Key(Key::V, _)));
    assert!(copied.is_some() && copied < pasted, "{sent:?}");
}

/// The way a new user takes: the empty list offers the templates, a search
/// narrows them and a click makes the macro.
#[test]
fn an_empty_list_offers_the_templates_and_a_pick_shows_its_macro() {
    let (app, _dir) = fixture_app();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    crate::test_support::show_list(&mut harness);
    harness.audit_shot("macros-empty");
    harness.click_label("Start from a template");
    harness.run_steps(3);
    assert!(harness.label_is_focused("Search templates"));
    for template in TEMPLATES {
        assert!(harness.has_label(template.name), "{}", template.name);
        assert!(harness.has_label(template.section), "{}", template.section);
    }
    harness.audit_shot("templates");
    // By what it is for, not only its name.
    harness.type_into_label("Search templates", "spreadsheet");
    harness.run_steps(2);
    assert!(!harness.has_label("Auto Clicker"));
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(3);
    assert_eq!(macro_names(harness.state()), ["Fill In a List Row by Row"]);
    assert!(!harness.has_label("Search templates"), "the pick closed it");
    assert!(!harness.has_label("Start from a template"));
    harness.audit_shot("template-picked");

    harness.click_label("Templates");
    harness.run_steps(3);
    assert!(harness.label_is_focused("Search templates"));
    harness.audit_shot("templates-from-the-bar");
    harness.click_label("Auto Clicker");
    harness.run_steps(3);
    assert_eq!(macro_names(harness.state()).len(), 2);
}

#[test]
fn templates_sort_inside_their_sections_and_the_pick_follows() {
    let (app, _dir) = fixture_app();
    let mut harness = Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    let bottom = |label: &str| harness.label_rect(label).expect(label)[3];
    let templates = bottom("Templates");
    for view in MacroCenterKind::LANDED {
        assert!(bottom(view.label()) < templates, "{}", view.label());
    }
    harness.click_label("Templates");
    harness.run_steps(3);
    harness.click_label("Sort templates: Own order");
    harness.run_steps(3);
    harness.click_label("Z to A");
    harness.run_steps(3);
    let top = |label: &str| harness.label_rect(label).expect(label)[1];
    let order = [
        "Basics",
        "Type a Saved Message",
        "Auto Clicker",
        "Look at the screen",
    ];
    assert!(order.map(top).is_sorted(), "{order:?}");
    let rows = ["Type a Saved Message", "Auto Clicker"];
    assert_eq!(harness.on_stripes(&rows), [false, true]);
    harness.audit_shot("templates-sorted");
    harness.click_label("Type a Saved Message");
    harness.run_steps(3);
    assert_eq!(macro_names(harness.state()), ["Type a Saved Message"]);
}

#[test]
fn the_palette_opens_the_templates_in_their_submenu() {
    let (mut app, _dir) = fixture_app();
    app.show_page(PageKind::Settings);
    app.palette.open();
    let rows = search_palette(&mut app, "from a template");
    assert_eq!(rows.len(), 1, "{rows:?}");
    app.edited(&crate::view::overlays::palette_path().child(Segment::Index(0)));
    assert!(app.page == PageKind::Macros);
    assert_eq!(app.submenu, Some(Submenu::Templates));
}

#[test]
fn a_template_is_not_added_while_a_macro_runs() {
    let (mut app, _dir) = fixture_app();
    pretend_run(&mut app);
    pick(&mut app, "Auto Clicker");
    assert!(macro_names(&app).is_empty());
    forget_run(&mut app);
}
