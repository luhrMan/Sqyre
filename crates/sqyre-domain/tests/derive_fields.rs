//! `#[derive(Fields)]`: the table it builds, and the messages it gives.

use sqyre_domain::{
    kind, BindingRole, CoordRef, EntityKind, FieldKind, FieldRef, Fields, FormSide, ItemRef,
    ProgramEntityKind, PromptQuestion, PromptQuestionKind, Show, Visit,
};

#[test]
fn prompt_question_table_is_read_from_the_struct() {
    let fields = <PromptQuestion as Fields>::FIELDS;
    let facts: Vec<_> = fields
        .iter()
        .map(|f| {
            (
                f.key, f.label, f.kind, f.required, f.needed, f.show, f.side, f.unit,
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
                FormSide::Basic,
                None
            ),
            (
                "variablename",
                "Variable",
                FieldKind::Output(BindingRole::Output),
                false,
                true,
                Show::Tree,
                FormSide::Basic,
                None
            ),
            (
                "kind",
                "Ask for",
                FieldKind::Enum(PromptQuestionKind::CHOICES),
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presettext",
                "Preset text",
                FieldKind::Text,
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presetpoint",
                "Preset point",
                FieldKind::Coord(ProgramEntityKind::Point),
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presetsearcharea",
                "Preset search area",
                FieldKind::Coord(ProgramEntityKind::SearchArea),
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presetitems",
                "Preset items",
                FieldKind::Refs(EntityKind::Of(ProgramEntityKind::Item)),
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presetprogram",
                "Preset program",
                FieldKind::Ref(EntityKind::Program),
                false,
                false,
                Show::Never,
                FormSide::Basic,
                None
            ),
            (
                "presetatlas",
                "Preset atlas",
                FieldKind::Ref(EntityKind::Of(ProgramEntityKind::Atlas)),
                false,
                false,
                Show::Never,
                FormSide::Basic,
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
    assert_eq!(keys[..3], ["label", "variablename", "kind"]);
    assert_eq!(keys.len(), <PromptQuestion as Fields>::FIELDS.len());
    assert_eq!(seen[0].1, "Where?");
    assert!(!question.ignores(&PromptQuestion::LABEL));
}

#[test]
fn ids_name_their_fields_and_rules_reach_through_flattened_members() {
    use sqyre_domain::{ImageSearch, ItemSortBy, RepeatMode, WaitTilFoundConfig};
    assert_eq!(WaitTilFoundConfig::MAX_ITERATIONS.key, "maxiterations");
    assert_eq!(ImageSearch::SORT_THEN.label, "Then");
    assert_ne!(ImageSearch::SORT_THEN, ImageSearch::TAG_PRIORITY);

    let mut search = ImageSearch {
        sort_by: ItemSortBy::Manual,
        ..Default::default()
    };
    search.detection.wait.repeat_mode = RepeatMode::Once;
    assert!(search.ignores(&ImageSearch::SORT_THEN));
    assert!(search.ignores(&WaitTilFoundConfig::MAX_ITERATIONS));
    search.detection.wait.repeat_mode = RepeatMode::RepeatUntilFound;
    assert!(!search.ignores(&WaitTilFoundConfig::MAX_ITERATIONS));
    assert!(!search.ignores(&ImageSearch::BLUR));
}

#[test]
fn derive_messages() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/derive_fields/*.rs");
}

#[test]
fn a_prompt_question_has_the_preset_of_its_kind() {
    let question = |kind| PromptQuestion {
        kind,
        preset_text: "ten".into(),
        preset_point: CoordRef::<kind::Point>::parse("Game~Spot"),
        preset_search_area: CoordRef::<kind::SearchArea>::parse("Game~Grid@1,1-1,2"),
        preset_items: vec![ItemRef::parse("Game~Gem"), ItemRef::parse("Game~Sword")],
        preset_program: "Game".into(),
        preset_atlas: "Map".into(),
        ..Default::default()
    };
    for (kind, preset, used) in [
        (PromptQuestionKind::Text, "ten", 1),
        (PromptQuestionKind::Point, "Game~Spot", 1),
        (PromptQuestionKind::SearchArea, "Game~Grid@1,1-1,2", 1),
        (
            PromptQuestionKind::SearchAreaOnDesktop,
            "Game~Grid@1,1-1,2",
            1,
        ),
        (PromptQuestionKind::Item, "Game~Gem\nGame~Sword", 1),
        (PromptQuestionKind::Atlas, "Game~Map", 2),
    ] {
        let question = question(kind);
        assert_eq!(question.preset(), preset, "{kind:?}");
        let fields = <PromptQuestion as Fields>::FIELDS[3..].iter();
        let shown = fields.filter(|field| !question.ignores(field)).count();
        assert_eq!(shown, used, "{kind:?}");
    }
    let blank = PromptQuestion {
        kind: PromptQuestionKind::Atlas,
        ..Default::default()
    };
    assert_eq!(blank.preset(), "");
}
