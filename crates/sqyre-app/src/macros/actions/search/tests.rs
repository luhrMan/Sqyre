//! Tests of what the action tree's search finds.

use sqyre_domain::{Action, ActionKind, Conditional, ImageSearch, ItemRef, Loop, Wait};
use sqyre_ui::{TargetGroup, TargetTint, TreeRow};

use super::found;
use crate::view::summary::build_tree_rows;

fn action(name: &str) -> Action {
    Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: name.to_string(),
        ..Default::default()
    })))
}

/// The root, holding Wheat, and an If "Bag full" with a Loop "Drop all" of
/// Barley and a Wait; its Else holds Rope.
fn rows() -> Vec<TreeRow> {
    let mut test = Action::new(ActionKind::Conditional(Conditional {
        name: "Bag full".to_string(),
        subactions: vec![Action::new(ActionKind::Loop(Loop {
            name: "Drop all".to_string(),
            subactions: vec![
                action("Barley"),
                Action::new(ActionKind::Wait(Wait::default())),
            ],
            ..Default::default()
        }))],
        ..Default::default()
    }));
    test.enable_else_folder();
    let kids = test.else_children_mut().expect("an If has one");
    kids.push(action("Rope"));
    build_tree_rows(&Action::new(ActionKind::Loop(Loop {
        subactions: vec![action("Wheat"), test],
        ..Default::default()
    })))
}

/// The names of what `query` finds under the root, each with whether it
/// opens.
fn finds(query: &str) -> Vec<(String, bool)> {
    let found = found(&rows(), query).expect("a search");
    let under = found.into_iter().filter(|row| row.depth > 0);
    under.map(|row| (row.label, row.is_dir)).collect()
}

fn listed(rows: &[(&str, bool)]) -> Vec<(String, bool)> {
    let rows = rows.iter();
    rows.map(|(name, opens)| (name.to_string(), *opens))
        .collect()
}

#[test]
fn a_match_shows_with_the_actions_that_hold_it() {
    let held = [
        ("If: Bag full", true),
        ("Loop: Drop all", true),
        ("Image Search: Barley", false),
    ];
    assert_eq!(finds("barley"), listed(&held));
    let in_else = [
        ("If: Bag full", true),
        ("Else", true),
        ("Image Search: Rope", false),
    ];
    assert_eq!(finds(" ROPE "), listed(&in_else));
}

#[test]
fn a_found_action_does_not_bring_what_it_holds() {
    let drop_all = [("If: Bag full", true), ("Loop: Drop all", false)];
    assert_eq!(finds("drop all"), listed(&drop_all));
}

#[test]
fn nothing_typed_is_no_search_and_no_match_is_no_row() {
    assert!(found(&rows(), "  ").is_none());
    assert!(finds("zzz").is_empty());
}

#[test]
fn a_search_reads_what_a_row_shows_but_not_its_fields_names() {
    let root = Action::new(ActionKind::Loop(Loop {
        subactions: vec![action("Find")],
        ..Default::default()
    }));
    let mut rows = build_tree_rows(&root);
    rows[1].targets_tip = vec![TargetGroup {
        title: "Items".to_string(),
        tint: TargetTint::None,
        cells: Vec::new(),
        others: vec![ItemRef::item("Game", "Oak log"), ItemRef::parse("{held}")],
    }]
    .into();
    let hits = |query: &str| !found(&rows, query).expect("a search").is_empty();
    assert!(hits("image search"), "its type");
    assert!(hits("oak log"), "an item");
    assert!(hits("held"), "a variable");
    assert!(!hits("tolerance"), "a field's name");
}
