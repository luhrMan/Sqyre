//! Tests of the YAML and AI Macro Builders.

use sqyre_domain::{kind, ActionKind, EntityName, MacroMeta, NameKey};
use sqyre_persist::DataDir;
use sqyre_ui::{App, Command, Intent, Path, Segment};

use crate::test_support::{app_with_macro, fixture_app, tagged_macro};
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
    let set_id = harness.state().selected_action.expect("set inserted");
    {
        let state = harness.state_mut();
        let draft = state.draft.as_mut().expect("draft");
        match &mut draft.value.kind {
            ActionKind::SetVariable(set) => {
                set.assignments[0].variable_name = EntityName::<kind::Variable>::new("score");
                set.assignments[0].value = sqyre_domain::ScalarValue::String("1".into());
            }
            other => panic!("expected Set Variable, got {other:?}"),
        }
        state.recompute_draft_dirty();
    }
    harness
        .state_mut()
        .apply(vec![Intent::Run(Path::action(set_id), Command::Save)]);
    harness.run_steps(2);
    harness.state_mut().macro_view = MacroCenterKind::YamlBuilder;
    harness.run_steps(2);
    harness.state_mut().yaml_text = "@sco".to_string();
    harness.run_steps(2);
    assert!(
        harness.has_label("score"),
        "the unfinished `@` offers the known variable"
    );
    harness.click_button_label("score");
    harness.run_steps(2);
    assert_eq!(
        harness.state().yaml_text,
        "@score",
        "picking replaced just the token"
    );
}

/// The YAML Builder loads the selected macro as a document;
/// Apply commits the edited document as one step.
#[test]
fn yaml_builder_applies_the_edited_document() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let macro_id = app.macro_names[0].0;
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert_eq!(state.macro_view, MacroCenterKind::YamlBuilder);
        assert!(
            state.yaml_text.contains("name: Farm"),
            "{}",
            state.yaml_text
        );
        assert!(
            state.yaml_text.contains("globaldelay: 0"),
            "{}",
            state.yaml_text
        );
        state.yaml_text = state.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
    }
    harness.run_steps(1);
    harness.click_label("Apply");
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
    assert!(harness.state_mut().undo_state().can_undo, "one undo step");
}

/// The YAML builder's Apply is click-only (surfaces.md): Enter in
/// the builder applies nothing and keeps the edit unapplied.
#[test]
fn yaml_apply_ignores_enter() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert!(
            state.yaml_text.contains("globaldelay: 0"),
            "{}",
            state.yaml_text
        );
        state.yaml_text = state.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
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
        state.yaml_text.contains("globaldelay: 7"),
        "the edit is still there, unapplied: {}",
        state.yaml_text
    );
}

/// Applying the YAML builder under a new name renames the macro
/// (shell.md), as one undo step.
#[test]
fn yaml_apply_under_a_new_name_renames() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert!(
            state.yaml_text.contains("name: Farm"),
            "{}",
            state.yaml_text
        );
        state.yaml_text = state.yaml_text.replace("name: Farm", "name: Barn");
    }
    harness.run_steps(1);
    harness.click_label("Apply");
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
    harness.click_label("Bad ⚠");
    harness.run_steps(2);
    {
        let state = harness.state_mut();
        assert_eq!(
            state.macro_view,
            MacroCenterKind::YamlBuilder,
            "builder opens"
        );
        assert!(
            state.yaml_text.contains("not_a_real_action"),
            "as written: {}",
            state.yaml_text
        );
        state.yaml_text = sqyre_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Bad"),
            &sqyre_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode fixed");
    }
    harness.run_steps(1);
    harness.click_label("Apply");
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

/// Invalid YAML is refused with a problem and commits nothing;
/// with no macro selected the builder imports a new one.
#[test]
fn yaml_builder_refuses_invalid_and_imports_new() {
    let (app, _dir, macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("YAML Macro Builder");
    harness.run_steps(2);
    harness.state_mut().yaml_text = "root: [broken\n".to_string();
    harness.run_steps(1);
    harness.click_label("Apply");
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
    // Import: no selection (fresh app), blank text replaced by a doc.
    let (mut app2, _dir2) = fixture_app();
    app2.macro_view = MacroCenterKind::YamlBuilder;
    app2.ensure_yaml_loaded();
    app2.yaml_text = sqyre_serialize::encode_macro_document(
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

/// The AI Builder: describe, generate a prompt naming the actions
/// and catalog, paste a reply, import it as a new selected macro;
/// a whole database as the reply is refused.
#[test]
fn ai_builder_generates_a_prompt_and_imports() {
    let (mut app, _dir) = fixture_app();
    tagged_macro(&mut app, "Farm", &[]);
    app.macro_view = MacroCenterKind::AiBuilder;
    app.ai_draft = "Click the start button when it appears".to_string();
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-generate")),
    )]);
    let prompt = app.ai_prompt.clone();
    assert!(prompt.contains("Click the start button"), "{prompt}");
    assert!(prompt.contains("Mouse Move"), "action table: {prompt}");
    assert!(prompt.contains("General"), "catalog named: {prompt}");
    assert!(prompt.contains("name: <the macro's name>"), "{prompt}");
    // Import a valid reply.
    app.ai_import = sqyre_serialize::encode_macro_document(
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
    assert_eq!(app.macro_view, MacroCenterKind::Tree, "shows the import");
    assert!(
        app.selected_macro.is_some_and(|id| app
            .macro_names
            .iter()
            .any(|(mid, name, _, _)| *mid == id && name == "Imported AI")),
        "import selected"
    );
    assert!(app.ai_import.is_empty(), "import text cleared");
    // A whole database is refused.
    app.macro_view = MacroCenterKind::AiBuilder;
    app.ai_import = "macros:\n  X: {}\nprograms: {}\n".to_string();
    let before = app.core.library.handle.library().macros().len();
    app.apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("ai-import")),
    )]);
    assert_eq!(
        app.core.library.handle.library().macros().len(),
        before,
        "nothing imported"
    );
    let messages: Vec<String> = app
        .core
        .report
        .problems
        .lock()
        .iter()
        .map(|p| p.message.clone())
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("AI import:")),
        "{messages:?}"
    );
}

/// The AI Macro Builder is one of the four centre views,
/// switched at the left panel's foot (shell.md).
#[test]
fn ai_builder_tab_click_shows_the_ai_view() {
    let (app, _dir, _macro_id, _action_id) = app_with_macro();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("AI Macro Builder");
    harness.run_steps(2);
    assert_eq!(harness.state().macro_view, MacroCenterKind::AiBuilder);
}
