use super::*;
use sqyre_next_domain::{kind, EntityName, ProgramMeta};

fn program() -> Program {
    Program {
        meta: ProgramMeta::default(),
        ..Program::default()
    }
}

/// A program document round-trips: its name first, then its entry.
#[test]
fn a_program_document_round_trips() {
    let program = program();
    let name = EntityName::<kind::Program>::new("Game");
    let yaml = encode_program_document(&name, &program).unwrap();
    assert!(yaml.starts_with("name: Game\n"), "{yaml}");
    let (decoded_name, decoded) = decode_program_document(&yaml).unwrap();
    assert_eq!(decoded_name.as_str(), "Game");
    assert_eq!(
        serde_yaml::to_string(&decoded).unwrap(),
        serde_yaml::to_string(&program).unwrap()
    );
}

/// A document without `name:` is refused: a program's name is its key.
#[test]
fn a_program_document_without_a_name_is_refused() {
    let err = decode_program_document("items: {}\n").unwrap_err();
    assert!(matches!(err, SerializeError::Schema(_)), "{err}");
    assert!(err.to_string().contains("name"), "{err}");
}

/// A broken key is reported by the schema report, at its path.
#[test]
fn a_broken_program_document_is_refused_by_the_schema_report() {
    let yaml = concat!(
        "name: Game\n",
        "coordinates:\n",
        "  1920x1080:\n",
        "    points:\n",
        "      Close: { x: [1, 2], y: 2 }\n",
    );
    let err = decode_program_document(yaml).unwrap_err();
    let message = err.to_string();
    assert!(message.contains("expected"), "{message}");
    assert!(
        message.contains("/coordinates/1920x1080/points/Close/x"),
        "{message}"
    );
}

/// A duplicate key is refused like a macro document's.
#[test]
fn a_program_document_with_a_duplicate_key_is_refused() {
    let err = decode_program_document("name: a\nname: b\n").unwrap_err();
    assert!(err.to_string().contains("duplicate"), "{err}");
}
