//! `#[derive(Fields)]`: the table it builds, and the messages it gives.

use sqyre_next_domain::{
    BindingRole, FieldKind, FieldRef, Fields, PromptQuestion, PromptQuestionKind, Show, Visit,
};

#[test]
fn prompt_question_table_is_read_from_the_struct() {
    let fields = <PromptQuestion as Fields>::FIELDS;
    let facts: Vec<_> = fields
        .iter()
        .map(|f| {
            (
                f.key, f.label, f.kind, f.required, f.needed, f.show, f.advanced, f.unit,
            )
        })
        .collect();
    assert_eq!(
        facts,
        [
            (
                "label",
                "Label",
                FieldKind::Text,
                false,
                false,
                Show::Never,
                false,
                None
            ),
            (
                "variablename",
                "Variable",
                FieldKind::Output(BindingRole::Output),
                false,
                true,
                Show::Tree,
                false,
                None
            ),
            (
                "kind",
                "Ask for",
                FieldKind::Enum(PromptQuestionKind::KEYS),
                false,
                false,
                Show::Never,
                false,
                None
            ),
        ]
    );
    assert!(fields.iter().all(|f| !f.help.is_empty()));
    assert_eq!(fields[0].help, "The question the prompt shows.");
}

#[test]
fn visits_hand_out_the_table_entries_in_order() {
    let question = PromptQuestion {
        label: "Where?".into(),
        ..Default::default()
    };
    let mut seen = Vec::new();
    question.visit(&mut |spec, value| {
        if let FieldRef::Text(text) = value {
            seen.push((spec.key, text.to_string()));
        } else {
            seen.push((spec.key, String::new()));
        }
    });
    let keys: Vec<_> = seen.iter().map(|(k, _)| *k).collect();
    assert_eq!(keys, ["label", "variablename", "kind"]);
    assert_eq!(seen[0].1, "Where?");
    assert!(!question.ignores("label"));
}

#[test]
fn derive_messages() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/derive_fields/*.rs");
}
