use super::*;

fn vars(pairs: &[(&str, ScalarValue)]) -> VariableStore {
    let mut store = VariableStore::new();
    for (name, value) in pairs {
        store.set(*name, value.clone());
    }
    store
}

fn clause(left: &str, operator: ConditionOperator, right: &str) -> ConditionClause {
    ConditionClause {
        left: ScalarValue::String(left.into()),
        operator,
        right: ScalarValue::String(right.into()),
    }
}

#[test]
fn a_condition_compares_numbers_as_numbers_and_text_as_text() {
    let store = vars(&[
        ("Gold", ScalarValue::Int(9)),
        ("Name", ScalarValue::String("Bob".into())),
    ]);
    let check = |c: ConditionClause| {
        holds(
            &Condition {
                match_mode: MatchMode::All,
                clauses: vec![c],
            },
            &store,
        )
        .expect("resolves")
    };
    use ConditionOperator as Op;
    assert!(
        check(clause("{Gold}", Op::LessThan, "10")),
        "9 < 10, not \"9\" > \"10\""
    );
    assert!(check(clause("{Gold}", Op::LessOrEqual, "9")));
    assert!(check(clause("{Gold}", Op::GreaterOrEqual, "9")));
    assert!(!check(clause("{Gold}", Op::GreaterThan, "9")));
    assert!(check(clause("b", Op::GreaterThan, "a")));
    assert!(check(clause("{Name}", Op::Equals, "Bob")));
    assert!(check(clause("{Name}", Op::NotEquals, "Ann")));
    assert!(check(clause("{Name}", Op::Contains, "o")));
    assert!(check(clause("{Name}", Op::StartsWith, "B")));
    assert!(check(clause("{Name}", Op::EndsWith, "b")));
    assert!(check(clause("{Name}", Op::IsSet, "")));
    assert!(check(clause("Name", Op::IsSet, "")));
    assert!(!check(clause("{Missing}", Op::IsSet, "")));
    assert!(check(clause(" ", Op::IsEmpty, "")));
    assert!(holds(
        &Condition {
            match_mode: MatchMode::All,
            clauses: vec![clause("{Missing}", Op::Equals, "")],
        },
        &store
    )
    .is_err());
}

#[test]
fn all_needs_every_clause_and_any_one() {
    use ConditionOperator as Op;
    let store = VariableStore::new();
    let yes = clause("a", Op::Equals, "a");
    let no = clause("a", Op::Equals, "b");
    let with = |match_mode, clauses: Vec<ConditionClause>| {
        holds(
            &Condition {
                match_mode,
                clauses,
            },
            &store,
        )
        .expect("resolves")
    };
    assert!(!with(MatchMode::All, vec![yes.clone(), no.clone()]));
    assert!(with(MatchMode::Any, vec![no.clone(), yes.clone()]));
    assert!(!with(MatchMode::Any, vec![no]));
    assert!(with(MatchMode::All, vec![yes]));
    assert!(with(MatchMode::All, Vec::new()), "no clause: it holds");
    assert!(with(MatchMode::Any, Vec::new()));
}

#[test]
fn item_targets_read_a_variable_line_by_line() {
    let store = vars(&[(
        "Loot",
        ScalarValue::String("Game~Sword\n\nnot an item\nGame~Shield~Gold".into()),
    )]);
    let targets = [
        ItemRef::parse("{Loot}"),
        ItemRef::parse("Game~Gem"),
        ItemRef::parse("{Gone}"),
        ItemRef::Malformed("x".into()),
    ];
    let items: Vec<String> = item_targets(&targets, &store)
        .iter()
        .map(|t| {
            format!(
                "{}/{:?}",
                t.item.name.as_str(),
                t.variant.as_ref().map(|v| v.as_str())
            )
        })
        .collect();
    assert_eq!(items, ["Sword/None", "Shield/Some(\"Gold\")", "Gem/None"]);
}

#[test]
fn an_empty_output_writes_nothing() {
    let mut store = VariableStore::new();
    set_output(&mut store, &EntityName::new(""), ScalarValue::Int(1));
    assert!(store.iter().next().is_none());
    set_output(&mut store, &EntityName::new("X"), ScalarValue::Int(1));
    assert_eq!(store.get(&NameKey::of("x")), Some(&ScalarValue::Int(1)));
}
