//! A serialize error keeps its cause: walking `source()` reaches it.

use std::error::Error;

use sqyre_next_serialize::{prepare_macro_yaml, MacroYamlError, SerializeError};

/// Each error in `error`'s chain, outermost first, by its message.
fn chain(error: &(dyn Error + 'static)) -> Vec<String> {
    std::iter::successors(Some(error), |&e| e.source())
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_refused_macro_keeps_the_validate_error_and_its_rule() {
    let yaml = "name: a~b\nroot:\n  type: loop\n  name: root\n  count: 1\n  subactions: []\n";
    let error = prepare_macro_yaml(yaml).unwrap_err();
    assert!(matches!(error, MacroYamlError::Semantic(_)), "{error:?}");
    let links = chain(&error);
    assert_eq!(links.len(), 3, "{links:?}");
    assert!(links[1].starts_with("macro name \"a~b\""), "{links:?}");
    assert!(links[2].contains("catalog key delimiter"), "{links:?}");
}

#[test]
fn unsafe_text_keeps_the_scan_error() {
    let error = prepare_macro_yaml("name: [unclosed").unwrap_err();
    let MacroYamlError::Unsafe(SerializeError::Parse(scan)) = &error else {
        panic!("{error:?}");
    };
    let links = chain(&error);
    assert_eq!(links.last(), Some(&scan.to_string()), "{links:?}");
    assert!(links.len() >= 2, "{links:?}");
}
