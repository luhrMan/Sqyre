//! Locks the macro YAML wire format: every action type with every field set
//! to a non-default value must decode and re-encode byte-for-byte.

use sqyre_next_domain::ActionType;
use sqyre_next_serialize::{decode_macro_from_yaml, encode_macro_to_yaml};

const EVERY_ACTION: &str = include_str!("fixtures/every_action.yaml");

#[test]
fn every_action_fixture_reencodes_byte_for_byte() {
    let macro_ = decode_macro_from_yaml(EVERY_ACTION).expect("decode fixture");
    let encoded = encode_macro_to_yaml(&macro_).expect("encode fixture");
    assert_eq!(encoded, EVERY_ACTION);
}

#[test]
fn every_action_fixture_covers_every_type() {
    for t in ActionType::ALL {
        let line = format!("type: {}\n", t.key());
        assert!(
            EVERY_ACTION.contains(&line),
            "fixtures/every_action.yaml has no {t:?}; add one with non-default fields"
        );
    }
}
