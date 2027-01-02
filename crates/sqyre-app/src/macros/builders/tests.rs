//! Tests of the YAML and AI Macro Builders.

use sqyre_domain::{kind, ActionKind, EntityName, MacroMeta, NameKey};
use sqyre_persist::DataDir;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{
    app_with_macro, edit_action, edit_yaml, first_macro, fixture_app, macro_named, problems_at,
    tagged_macro, use_middle,
};
use crate::view::macros::MacroCenterKind;
use crate::SqyreApp;

/// The YAML builder completes `@` the same way (fields.md):
/// an unfinished `@…` offers the known variables, and picking
/// one replaces just that token.
#[test]
fn at_completion_in_the_yaml_builder_replaces_just_the_token() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    // Give the macro a known variable through a saved Set.
    harness.state_mut().apply(vec![Intent::Run(
        Path::root().child(Segment::Named("Set")),
        Command::New,
    )]);
    harness.run_steps(2);
    crate::test_support::show_right(&mut harness);
    let set_id = harness
        .state()
        .macros
        .selected_action()
        .expect("set inserted");
    edit_action(harness.state_mut(), |action| match &mut action.kind {
        ActionKind::SetVariable(set) => {
            set.assignments[0].variable_name = EntityName::<kind::Variable>::new("score");
            set.assignments[0].value = sqyre_domain::ScalarValue::String("1".into());
        }
        other => panic!("expected Set Variable, got {other:?}"),
    });
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(set_id), Command::Save)]);
    harness.run_steps(2);
    harness.state_mut().macros.center = MacroCenterKind::YamlBuilder;
    harness.run_steps(2);
    harness.state_mut().macros.builders.yaml.text = String::new();
    harness.type_into_text_box("Macro YAML", "@sco");
    harness.run_steps(3);
    assert!(
        harness.has_label("score"),
        "the unfinished `@` offers the known variable"
    );
    harness.click_button_label("score");
    harness.run_steps(2);
    assert_eq!(
        harness.state().macros.builders.yaml.text,
        "@score",
        "picking replaced just the token"
    );
}

/// The YAML builder open on `text` in a wide window.
fn yaml_builder(text: &str) -> (sqyre_ui::test::Harness<SqyreApp>, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.macros.center = MacroCenterKind::YamlBuilder;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(3);
    use_middle(&mut harness);
    harness.state_mut().macros.builders.yaml.text = text.to_string();
    harness.run_steps(2);
    (harness, dir)
}

/// What may stand at the text cursor is offered while it is typed, picked
/// with Enter, and never for moving through the text (fields.md).
#[test]
fn the_yaml_builder_offers_what_may_stand_there_while_typing() {
    use sqyre_ui::test::TestKey;

    let (mut harness, _dir) = yaml_builder("");
    let text = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        harness.state().macros.builders.yaml.text.clone()
    };
    harness.type_into_text_box("Macro YAML", "root:");
    harness.run_steps(2);
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(2);
    assert_eq!(text(&harness), "root:\n  ", "the new line is indented");
    harness.type_text("ty");
    harness.run_steps(3);
    assert!(harness.has_label("type"), "the key is offered");
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(3);
    assert_eq!(text(&harness), "root:\n  type: ");
    assert!(
        harness.has_label("imagesearch"),
        "its values follow at once"
    );
    harness.type_text("loo");
    harness.run_steps(3);
    assert!(!harness.has_label("imagesearch"));
    harness.press_test_key(TestKey::ArrowDown);
    harness.run_steps(2);
    harness.press_test_key(TestKey::Enter);
    harness.run_steps(3);
    assert_eq!(text(&harness), "root:\n  type: loopjump", "the second one");

    harness.type_text(" wai");
    harness.run_steps(2);
    harness.state_mut().macros.builders.yaml.text = "root:\n  type: wai".to_string();
    harness.run_steps(2);
    harness.press_test_key(TestKey::ArrowLeft);
    harness.press_test_key(TestKey::ArrowRight);
    harness.run_steps(3);
    assert!(!harness.has_label("wait"), "nothing for moving there");
}

/// The box of the YAML fills the page, its Save stays in view, and a line
/// too long for it is broken or, with line wrapping off, scrolled to
/// (layout.md).
#[test]
fn the_yaml_fills_the_page_and_long_lines_wrap_or_scroll() {
    let long = format!(
        "name: {}\n{}",
        "long ".repeat(400),
        "tags: []\n".repeat(300)
    );
    let (mut harness, _dir) = yaml_builder(&long);
    assert!(
        harness.draws_text("1") && harness.draws_text("2"),
        "numbered"
    );
    let [left, _, right, _] = harness.text_box_rect("Macro YAML");
    assert!(right - left > 1000.0, "{left}..{right}");
    let save = harness.label_rect("Save macro").expect("Save");
    assert!(save[3] <= 800.0, "{save:?}");
    let bars = |harness: &sqyre_ui::test::Harness<SqyreApp>| harness.sideways_scrollbar_rects();
    assert!(bars(&harness).is_empty(), "the line is broken");

    harness.state_mut().core.settings.value.ui.line_wrap = false;
    harness.run_steps(4);
    let shown = bars(&harness);
    let [bar] = shown.as_slice() else {
        panic!("one sideways scrollbar, got {shown:?}");
    };
    assert!(
        bar[1] > 600.0 && bar[3] <= save[1],
        "in view at the foot: {bar:?}"
    );

    harness.state_mut().macros.builders.yaml.text = "name: Farm\n".to_string();
    harness.run_steps(4);
    assert!(bars(&harness).is_empty(), "nothing to scroll to");
}

/// Whether the line with a problem is in view: only then does it say what
/// is wrong after its text.
fn marked_line_shows(harness: &sqyre_ui::test::Harness<SqyreApp>) -> bool {
    harness.draws_text_where(|text| text.starts_with("Error: YAML"))
}

/// A refused Save marks the line that causes it, and scrolls to it
/// (fields.md).
#[test]
fn a_refused_yaml_save_marks_its_line() {
    let waits = "  - type: wait\n    time: 5\n".repeat(60);
    let text = format!(
        "name: Farm\nroot:\n  type: loop\n  name: root\n  subactions:\n  - type: wiat\n{waits}"
    );
    let (mut harness, _dir) = yaml_builder(&text);
    harness.click_label("Save macro");
    harness.run_steps(4);
    let problems = harness.state().core.report.problems.lock().clone();
    let [problem] = problems.iter().collect::<Vec<_>>()[..] else {
        panic!("one problem: {problems:?}");
    };
    assert_eq!(problem.scope.last_index(), Some(5));
    let mark = format!("Error: {}", problem.message);
    assert!(mark.contains("wiat"), "{mark}");
    assert!(harness.has_label(&mark));
    harness.audit_shot("yaml-builder-error");

    let below = text.replace("wiat", "wait") + "  - type: wiat\n";
    let last = below.lines().count() - 1;
    harness.state_mut().macros.builders.yaml.text = below;
    harness.run_steps(2);
    harness.click_label("Save macro");
    harness.run_steps(8);
    let problems = harness.state().core.report.problems.lock().clone();
    let scopes: Vec<_> = problems.iter().map(|one| one.scope.last_index()).collect();
    assert_eq!(scopes, [Some(last)], "only the new one");
    assert!(marked_line_shows(&harness), "scrolled to");

    // Gone to from the status line, with the edits kept and no list over it.
    harness.wheel_at([600.0, 400.0], 5000.0);
    harness.run_steps(20);
    assert!(!marked_line_shows(&harness), "scrolled away");
    let status = format!("1 problem(s): {}", problems.iter().next().unwrap().message);
    harness.click_label(&status);
    harness.run_steps(20);
    assert!(marked_line_shows(&harness), "scrolled back to");
    assert!(harness.state().macros.builders.yaml.is_dirty());
    assert!(harness.state().submenu.is_none());

    let renamed = text.replace("wiat", "wait").replace("Farm", "a/b");
    harness.state_mut().macros.builders.yaml.text = renamed;
    harness.run_steps(2);
    harness.click_label("Save macro");
    harness.run_steps(4);
    let problems = harness.state().core.report.problems.lock().clone();
    let scopes: Vec<_> = problems.iter().map(|one| one.scope.last_index()).collect();
    assert_eq!(scopes, [Some(0)], "the name's line");

    // A misspelled key is refused, not dropped.
    let misspelled = text.replace("wiat", "wait").replacen("time:", "tiem:", 1);
    let line = misspelled.lines().position(|line| line.contains("tiem"));
    harness.state_mut().macros.builders.yaml.text = misspelled;
    harness.run_steps(2);
    harness.click_label("Save macro");
    harness.run_steps(4);
    let problems = harness.state().core.report.problems.lock().clone();
    let scopes: Vec<_> = problems.iter().map(|one| one.scope.last_index()).collect();
    assert_eq!(scopes, [line]);
}

/// The YAML builder's audit scene, its lines broken and not.
#[test]
fn audit_scene_yaml_builder_screenshot() {
    let mut text = String::from("name: Farm\ntags: [ore]\nvariables:\n  score:\n    type: number\n    initialvalue: \"3\"\n# The loop\nroot:\n  type: loop\n  name: root\n  count: 1\n  subactions:\n  - type: imagesearch\n    name: \"find {score}\"\n    targets:\n    - Shop~Potion\n    tolerance: 0.95\n  - type: type\n    disabled: true\n    text: |-\n      Two lines\n      of text\n");
    text.push_str(&format!(
        "  - type: focuswindow\n    name: {}\n    ",
        "a long name ".repeat(20)
    ));
    let (mut harness, _dir) = yaml_builder("");
    harness.type_into_text_box("Macro YAML", &text);
    harness.run_steps(3);
    harness.type_text("d");
    harness.run_steps(4);
    assert!(harness.has_label("disabled"));
    harness.audit_shot("yaml-builder");
    harness.state_mut().core.settings.value.ui.line_wrap = false;
    harness.run_steps(4);
    harness.audit_shot("yaml-builder-unwrapped");
    // The scrollbar shows while the pointer is over the box.
    harness.click_at([600.0, 600.0]);
    harness.run_steps(30);
    harness.audit_shot("yaml-builder-scrollbar");
}

/// The YAML Builder loads the selected macro as a document;
/// Apply commits the edited document as one step.
#[test]
fn yaml_builder_applies_the_edited_document() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = first_macro(&app);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert_eq!(state.macros.center, MacroCenterKind::YamlBuilder);
        assert!(
            state.macros.builders.yaml.text.contains("name: Farm"),
            "{}",
            state.macros.builders.yaml.text
        );
        assert!(
            state.macros.builders.yaml.text.contains("globaldelay: 0"),
            "{}",
            state.macros.builders.yaml.text
        );
        edit_yaml(state);
    }
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    {
        let state = harness.state();
        // Identity is the name: the document replaced the macro
        // wholesale under the same name (a fresh internal id).
        let macro_ = state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .expect("macro under its name");
        assert_eq!(macro_.meta.global_delay, 7, "edited document committed");
        let _ = macro_id;
    }
    assert!(harness.state().gate().undo.undo.is_some(), "one undo step");
}

/// The YAML builder's Apply is click-only (surfaces.md): Enter in
/// the builder applies nothing and keeps the edit unapplied.
#[test]
fn yaml_save_ignores_enter() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert!(
            state.macros.builders.yaml.text.contains("globaldelay: 0"),
            "{}",
            state.macros.builders.yaml.text
        );
        edit_yaml(state);
    }
    harness.run_steps(1);
    harness.press_test_key(sqyre_ui::test::TestKey::Enter);
    harness.run_steps(2);
    let state = harness.state();
    let macro_ = state
        .core
        .library
        .handle
        .library()
        .macro_(&NameKey::of("Farm"))
        .expect("macro under its name");
    assert_eq!(macro_.meta.global_delay, 0, "Enter applied nothing");
    assert!(
        state.macros.builders.yaml.text.contains("globaldelay: 7"),
        "the edit is still there, unapplied: {}",
        state.macros.builders.yaml.text
    );
}

/// Applying the YAML builder under a new name renames the macro
/// (shell.md), as one undo step.
#[test]
fn yaml_save_under_a_new_name_renames() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert!(
            state.macros.builders.yaml.text.contains("name: Farm"),
            "{}",
            state.macros.builders.yaml.text
        );
        let text = &mut state.macros.builders.yaml.text;
        *text = text.replace("name: Farm", "name: Barn");
    }
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Barn"))
            .is_some(),
        "the macro is Barn now"
    );
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Farm"))
            .is_none(),
        "Farm is gone"
    );
}

/// A broken macro opens in the YAML Builder as written (selecting
/// its row switches views); fixing the text and applying repairs it.
#[test]
fn yaml_builder_repairs_a_broken_macro() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(
        data.db_file(),
        "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
    )
    .expect("db");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Bad");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert_eq!(
            state.macros.center,
            MacroCenterKind::YamlBuilder,
            "builder opens"
        );
        assert!(
            state
                .macros
                .builders
                .yaml
                .text
                .contains("not_a_real_action"),
            "as written: {}",
            state.macros.builders.yaml.text
        );
        state.macros.builders.yaml.text = sqyre_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Bad"),
            &sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode fixed");
    }
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .broken_macros()
            .is_empty(),
        "repaired"
    );
    assert!(state
        .core
        .library
        .handle
        .library()
        .macro_(&NameKey::of("Bad"))
        .is_some());
}

/// A macro that does not load opens at the line that causes it, and a click
/// on the problem goes back there (fields.md).
#[test]
fn a_macro_that_does_not_load_opens_at_its_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    let waits = "      - type: wait\n        time: 5\n".repeat(60);
    let db = format!(
        "macros:\n  Bad:\n    root:\n      type: loop\n      name: root\n      subactions:\n{waits}    hotkey_off: true\nprograms: {{}}\n"
    );
    std::fs::write(data.db_file(), db).expect("db");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("Bad");
    harness.run_steps(6);
    use_middle(&mut harness);
    let text = harness.state().macros.builders.yaml.text.clone();
    let line = text.lines().position(|line| line.contains("hotkey_off"));
    let problems = harness.state().core.report.problems.lock().clone();
    let [problem] = problems.iter().collect::<Vec<_>>()[..] else {
        panic!("one problem: {problems:?}");
    };
    assert_eq!(problem.scope.last_index(), line);
    assert!(marked_line_shows(&harness), "scrolled to");
    harness.audit_shot("yaml-builder-not-loaded");

    let scroll_away = |harness: &mut sqyre_ui::test::Harness<SqyreApp>| {
        harness.wheel_at([600.0, 400.0], 5000.0);
        harness.run_steps(20);
        assert!(!marked_line_shows(harness), "scrolled away");
    };
    scroll_away(&mut harness);
    let row = Path::root().child(Segment::Index(0));
    harness.state_mut().apply(vec![Intent::GoTo(row)]);
    harness.run_steps(20);
    assert!(marked_line_shows(&harness), "back from the row's mark");

    // Typing goes where the click put the text cursor.
    scroll_away(&mut harness);
    let status = format!("1 problem(s): {}", problem.message);
    harness.click_label(&status);
    harness.run_steps(20);
    assert!(marked_line_shows(&harness), "back from the status line");
    harness.type_text("# ");
    harness.run_steps(3);
    let typed = &harness.state().macros.builders.yaml.text;
    assert_eq!(typed.lines().nth(line.unwrap()), Some("# hotkey_off: true"));
    assert!(harness.state().core.report.problems.lock().is_empty());
}

/// An entry kept from loading by another macro of its name is saved under
/// a name of its own; under its old one it is refused, and Farm stays.
#[test]
fn yaml_builder_refuses_a_twin_under_the_name_another_macro_has() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    let entry = "{ root: { type: loop, name: root } }";
    let db = format!("macros:\n  Farm: {entry}\n  farm: {entry}\nprograms: {{}}\n");
    std::fs::write(data.db_file(), db).expect("db");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("farm");
    harness.run_steps(2);
    let state = harness.state();
    let read = state.macros.builders.read_yaml(&state.core).expect("reads");
    assert!(matches!(read.name, super::YamlName::Refused(_)));
    let builders = &mut harness.state_mut().macros.builders;
    builders.yaml.text = builders.yaml.text.replace("farm", "Barn");
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    let library = harness.state().core.library.handle.library();
    let names: Vec<&str> = library.macros().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Barn", "Farm"]);
    assert!(library.broken_macros().is_empty());
}

/// Invalid YAML is refused with a problem and commits nothing;
/// with no macro selected the builder imports a new one.
#[test]
fn yaml_builder_refuses_invalid_and_imports_new() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    harness.state_mut().macros.builders.yaml.text = "root: [broken\n".to_string();
    harness.run_steps(1);
    harness.click_label("Save macro");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state
            .core
            .library
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .is_some(),
        "macro untouched"
    );
    let messages: Vec<String> = state
        .core
        .report
        .problems
        .lock()
        .iter()
        .map(|p| p.message.clone())
        .collect();
    assert!(messages.iter().any(|m| m.contains("YAML:")), "{messages:?}");
    // The line that is not closed has the mark, until the text is edited.
    assert!(harness.has_label(&format!("Error: {}", messages[0])));
    harness.type_into_text_box("Macro YAML", "x");
    harness.run_steps(2);
    assert!(harness.state().core.report.problems.lock().is_empty());
    // Import: no selection (fresh app), blank text replaced by a doc.
    let (mut app2, _dir2) = fixture_app();
    app2.macros.center = MacroCenterKind::YamlBuilder;
    app2.sync_forms();
    app2.macros.builders.yaml.text = sqyre_serialize::encode_macro_document(
        &EntityName::<kind::Macro>::new("Imported"),
        &sqyre_domain::Macro::with_meta(MacroMeta::default()),
    )
    .expect("encode");
    app2.apply(vec![Intent::Run(Path::root(), Command::Save)]);
    assert!(app2
        .core
        .library
        .handle
        .library()
        .macro_(&NameKey::of("Imported"))
        .is_some());
}

/// `reply` pasted into the AI Builder and imported.
fn import_reply(app: &mut SqyreApp, reply: &str) {
    app.macros.center = MacroCenterKind::AiBuilder;
    app.macros.builders.ai.import = reply.to_string();
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-import")),
    )]);
}

/// `reply` is refused: nothing is imported, the reply stays to be
/// fixed, and the one problem reported is returned.
fn refused_reply(reply: &str) -> String {
    let (mut app, _dir) = fixture_app();
    import_reply(&mut app, reply);
    assert_eq!(app.core.library.handle.library().macros().len(), 0);
    assert_eq!(app.macros.builders.ai.import, reply, "the reply stays");
    assert_eq!(app.macros.center, MacroCenterKind::AiBuilder);
    let messages = problems_at(&app, &MacroCenterKind::AiBuilder.path());
    let [message] = messages.as_slice() else {
        panic!("one problem for {reply:?}: {messages:?}");
    };
    message.clone()
}

/// A blank macro as a document named `name`.
fn document(name: &str) -> String {
    sqyre_serialize::encode_macro_document(
        &EntityName::<kind::Macro>::new(name),
        &sqyre_domain::Macro::with_meta(MacroMeta::default()),
    )
    .expect("encode")
}

/// A reply in a Markdown code block imports like the YAML alone.
#[test]
fn a_reply_in_a_code_block_imports_like_a_bare_one() {
    let yaml = document("Imported AI");
    for reply in [
        yaml.clone(),
        format!("```yaml\n{yaml}```"),
        format!("```yml\n{yaml}```\n"),
        format!("\n```\n{yaml}\n```\n"),
    ] {
        let (mut app, _dir) = fixture_app();
        import_reply(&mut app, &reply);
        assert!(
            app.core
                .library
                .handle
                .library()
                .macro_(&NameKey::of("Imported AI"))
                .is_some(),
            "{reply:?}: {:?}",
            problems_at(&app, &Path::root())
        );
        assert!(
            app.macros.builders.ai.import.is_empty(),
            "import text cleared"
        );
    }
}

/// A whole database is refused as one, in a code block or not.
#[test]
fn a_whole_database_as_the_reply_is_refused_as_one() {
    let db = "macros:\n  X: {}\nprograms: {}\n";
    for reply in [db.to_string(), format!("```yaml\n{db}```")] {
        let message = refused_reply(&reply);
        assert!(message.contains("not a full db.yaml"), "{message}");
    }
}

/// A reply that is no macro says what is wrong with it.
#[test]
fn a_bad_reply_says_what_is_wrong_and_stays() {
    let with = |action: &str| {
        format!("name: Bad\nroot:\n  type: loop\n  name: root\n  subactions:\n  - {action}\n")
    };
    for (reply, says) in [
        ("root: [broken\n".to_string(), "yaml parse error"),
        ("I cannot help with that.".to_string(), "mapping"),
        ("root: { type: loop, name: root }\n".to_string(), "\"name\""),
        (
            "name: Bad\nroot: { type: wait, time: 1 }\n".to_string(),
            "root must be a loop",
        ),
        (
            with("{ type: teleport }"),
            "unknown action type \"teleport\"",
        ),
        (with("{ type: wait, tiem: 1 }"), "unknown key \"tiem\""),
        (
            with("{ type: wait, waitmode: continuekey }"),
            "Wait: record Continue keys",
        ),
    ] {
        let message = refused_reply(&reply);
        assert!(message.starts_with("AI import: "), "{message}");
        assert!(message.contains(says), "{message}");
    }
}

/// An import is named like New (entities.md): a taken or reserved name
/// gets a counter, a blank one is "New Macro".
#[test]
fn an_import_gets_a_free_name_in_both_builders() {
    for (written, saved) in [
        ("demo", "demo 2"),
        ("quick access hub", "quick access hub 2"),
        ("", "New Macro"),
    ] {
        let by_ai = |app: &mut SqyreApp| import_reply(app, &document(written));
        let by_yaml = |app: &mut SqyreApp| {
            app.macros.center = MacroCenterKind::YamlBuilder;
            app.sync_forms();
            app.macros.builders.yaml.text = document(written);
            app.apply(vec![Intent::Run(Path::root(), Command::Save)]);
        };
        for import in [&by_ai as &dyn Fn(&mut SqyreApp), &by_yaml] {
            let (mut app, _dir) = fixture_app();
            tagged_macro(&mut app, "DEMO", &[]);
            app.macros.selection.loaded = None;
            import(&mut app);
            let library = app.core.library.handle.library();
            let names: Vec<&str> = library.macros().iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names.len(), 2, "{names:?}");
            assert!(names.contains(&"DEMO"), "{names:?}");
            assert!(names.contains(&saved), "{names:?}");
        }
    }
}

/// The AI Builder: describe, generate a prompt naming the actions
/// and catalog, paste a reply, import it as a new selected macro.
#[test]
fn ai_builder_generates_a_prompt_and_imports() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.macros.center = MacroCenterKind::AiBuilder;
    app.macros.builders.ai.draft = "Click the start button when it appears".to_string();
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-generate")),
    )]);
    let prompt = app.macros.builders.ai.prompt.clone();
    assert!(prompt.contains("Click the start button"), "{prompt}");
    assert!(prompt.contains("Mouse Move"), "action table: {prompt}");
    assert!(prompt.contains("General"), "catalog named: {prompt}");
    assert!(prompt.contains("name: <the macro's name>"), "{prompt}");
    // Import a valid reply.
    app.macros.builders.ai.import = sqyre_serialize::encode_macro_document(
        &EntityName::<kind::Macro>::new("Imported AI"),
        &sqyre_domain::Macro::with_meta(MacroMeta::default()),
    )
    .expect("encode");
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-import")),
    )]);
    assert!(
        app.core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("Imported AI"))
            .is_some(),
        "imported"
    );
    assert_eq!(app.macros.center, MacroCenterKind::Tree, "shows the import");
    assert_eq!(
        app.macros.selection.loaded,
        Some(macro_named(&app, "Imported AI")),
        "import selected"
    );
    assert!(
        app.macros.builders.ai.import.is_empty(),
        "import text cleared"
    );
}

/// The AI Macro Builder is one of the four centre views,
/// switched at the left bar's foot (shell.md).
#[test]
fn ai_builder_tab_click_shows_the_ai_view() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_list(&mut harness);
    harness.click_label("AI Macro Builder");
    harness.run_steps(2);
    assert_eq!(harness.state().macros.center, MacroCenterKind::AiBuilder);
}
