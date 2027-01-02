//! Locks the macro and program YAML wire formats: every action type, and
//! every program entity kind, with every field set to a non-default value
//! must decode and re-encode byte-for-byte.

use sqyre_domain::{kind, ActionType, EntityName, Macro};
use sqyre_serialize::{
    decode_macro_from_map, decode_program_from_map, encode_macro_document, encode_program_to_map,
};

const EVERY_ACTION: &str = include_str!("fixtures/every_action.yaml");

/// The fixture's macro with its name. Not every value in it can run.
fn every_action_macro() -> (EntityName<kind::Macro>, Macro) {
    let mut entry: serde_yaml::Mapping = serde_yaml::from_str(EVERY_ACTION).expect("YAML");
    let name = entry.remove("name").expect("a name");
    let name = EntityName::new(name.as_str().expect("text"));
    let macro_ = decode_macro_from_map(&entry.into()).expect("decode fixture");
    (name, macro_)
}
const EVERY_ENTITY: &str = include_str!("fixtures/every_entity.yaml");

#[test]
fn every_action_fixture_reencodes_byte_for_byte() {
    let (name, macro_) = every_action_macro();
    let encoded = encode_macro_document(&name, &macro_).expect("encode fixture");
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

#[test]
fn every_entity_fixture_reencodes_byte_for_byte() {
    let program =
        decode_program_from_map(&serde_yaml::from_str(EVERY_ENTITY).expect("fixture is YAML"))
            .expect("decode fixture");
    let encoded = encode_program_to_map(&program).expect("encode fixture");
    let encoded = serde_yaml::to_string(&encoded).expect("write fixture");
    assert_eq!(encoded, EVERY_ENTITY);
}
