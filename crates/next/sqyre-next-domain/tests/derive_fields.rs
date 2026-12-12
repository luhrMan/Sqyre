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
    assert!(!question.ignores(&PromptQuestion::LABEL));
}

#[test]
fn ids_name_their_fields_and_rules_reach_through_flattened_members() {
    use sqyre_next_domain::{ImageSearchData, ItemSortBy, RepeatMode, WaitTilFoundConfig};
    assert_eq!(WaitTilFoundConfig::MAX_ITERATIONS.key, "maxiterations");
    assert_eq!(ImageSearchData::SORT_THEN.label, "Then");
    assert_ne!(ImageSearchData::SORT_THEN, ImageSearchData::TAG_PRIORITY);

    let mut search = ImageSearchData {
        sort_by: ItemSortBy::Manual,
        ..Default::default()
    };
    search.detection.wait.repeat_mode = RepeatMode::Once;
    assert!(search.ignores(&ImageSearchData::SORT_THEN));
    assert!(search.ignores(&WaitTilFoundConfig::MAX_ITERATIONS));
    search.detection.wait.repeat_mode = RepeatMode::RepeatUntilFound;
    assert!(!search.ignores(&WaitTilFoundConfig::MAX_ITERATIONS));
    assert!(!search.ignores(&ImageSearchData::BLUR));
}

#[test]
fn derive_messages() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/derive_fields/*.rs");
}
