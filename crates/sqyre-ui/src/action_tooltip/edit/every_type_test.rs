//! Opens the edit tip for every action type, filled from the wire fixture,
//! blank, and in each mode that changes which fields show.
//!
//! Field rows expose their label only on the leading icon's hover, which
//! accesskit does not export, so only the pick buttons' labels are checked.

use super::super::test_harness::EditTipHost;
use sqyre_domain::{Action, ActionKind, ActionType, FieldKind, WaitMode};

const EVERY_ACTION: &str =
    include_str!("../../../../sqyre-serialize/tests/fixtures/every_action.yaml");

/// Every label the edit tip exposes to accessibility (icons carry their
/// field label there; text is not painted beside them).
fn labels(host: &mut EditTipHost) -> Vec<String> {
    let (_, out) = host.harness.frame_with(Vec::new(), |_| {});
    let update = out
        .platform_output
        .accesskit_update
        .expect("accesskit update");
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect()
}

fn actions() -> Vec<Action> {
    let macro_ = sqyre_serialize::decode_macro_from_yaml(EVERY_ACTION).expect("decode fixture");
    let mut out = Vec::new();
    macro_.root.walk(&mut |a| out.push(a.clone()));
    out.extend(ActionType::ALL.iter().map(|&t| Action::blank(t)));
    let mut continue_key = Action::blank(ActionType::Wait);
    if let ActionKind::Wait { mode, .. } = &mut continue_key.kind {
        *mode = WaitMode::ContinueKey;
    }
    out.push(continue_key);
    let mut previous = Action::blank(ActionType::FocusWindow);
    if let ActionKind::FocusWindow { previous: p, .. } = &mut previous.kind {
        *p = true;
    }
    out.push(previous);
    out
}

/// Every type and mode opens and keeps editing; the coordinate rows name
/// their pick button after the field's label in the table.
#[test]
fn every_type_opens_its_editor() {
    for action in actions() {
        let key = action.action_type().key();
        let mut host = EditTipHost::open(&action, egui::pos2(280.0, 160.0), false);
        host.harness.ctx.enable_accesskit();
        for _ in 0..3 {
            host.frame(Vec::new());
        }
        assert!(host.editing(), "{key}: edit tip open");
        let labels = labels(&mut host);
        for field in action.action_type().fields() {
            if matches!(field.kind, FieldKind::Coord(_)) {
                let pick = format!("Pick {}…", field.label);
                assert!(labels.contains(&pick), "{key}: {pick} in {labels:?}");
            }
        }
    }
}
