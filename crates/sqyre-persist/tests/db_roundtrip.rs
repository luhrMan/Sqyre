//! Golden `db.yaml` decode → validate → encode → decode (structural equality).

use sqyre_domain::Macro;
use sqyre_persist::Library;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/db")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn kind_keys(macro_: &Macro) -> Vec<&'static str> {
    let mut keys = Vec::new();
    macro_.root.walk(&mut |a| keys.push(a.type_key()));
    keys
}

fn macro_named<'a>(library: &'a Library, name: &str) -> &'a Macro {
    library
        .macros()
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("no macro {name:?}"))
}

fn assert_roundtrip(yaml: &str) {
    let first = Library::from_yaml(yaml).expect("decode fixture");
    assert!(
        first.broken().is_empty(),
        "fixture should load without broken macros: {:?}",
        first.broken()
    );
    assert!(!first.macros().is_empty(), "fixture should contain macros");

    for macro_ in first.macros() {
        sqyre_validate::validate_macro(macro_)
            .unwrap_or_else(|e| panic!("validate macro {:?}: {e}", macro_.name));
    }

    let encoded = first.to_yaml().expect("encode");
    let second = Library::from_yaml(&encoded).expect("decode encoded yaml");

    let names_a: BTreeSet<_> = first.macros().iter().map(|m| m.name.clone()).collect();
    let names_b: BTreeSet<_> = second.macros().iter().map(|m| m.name.clone()).collect();
    assert_eq!(names_a, names_b, "macro names");

    for a in first.macros() {
        let key = &a.name;
        let b = macro_named(&second, key);
        assert_eq!(kind_keys(a), kind_keys(b), "action kinds for {key}");
        assert_eq!(
            a.root.children().len(),
            b.root.children().len(),
            "root child count for {key}"
        );
    }

    let cat_a = first.catalog();
    let cat_b = second.catalog();
    let prog_a: BTreeSet<_> = cat_a.program_names().cloned().collect();
    let prog_b: BTreeSet<_> = cat_b.program_names().cloned().collect();
    assert_eq!(prog_a, prog_b, "program names");
    for name in &prog_a {
        let pa = cat_a.get(name).expect("program a");
        let pb = cat_b.get(name).expect("program b");
        assert_eq!(
            pa.items.keys().collect::<Vec<_>>(),
            pb.items.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            pa.points.keys().collect::<Vec<_>>(),
            pb.points.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            pa.search_areas.keys().collect::<Vec<_>>(),
            pb.search_areas.keys().collect::<Vec<_>>()
        );
    }
}

#[test]
fn minimal_db_roundtrip_validates() {
    assert_roundtrip(&fixture("minimal.yaml"));
}

#[test]
fn catalog_and_actions_roundtrip_validates() {
    assert_roundtrip(&fixture("catalog_and_actions.yaml"));
}

#[test]
fn vision_actions_roundtrip_validates() {
    assert_roundtrip(&fixture("vision_actions.yaml"));
    let library = Library::from_yaml(&fixture("vision_actions.yaml")).expect("load vision fixture");
    let keys = kind_keys(macro_named(&library, "Vision catalog"));
    assert!(
        keys.contains(&"imagesearch") && keys.contains(&"ocr") && keys.contains(&"findpixel"),
        "vision fixture kinds: {keys:?}"
    );
}

#[test]
fn broken_macro_fixture_keeps_both_entries() {
    let library =
        Library::from_yaml(&fixture("broken_macro.yaml")).expect("decode broken-macro fixture");
    assert!(library.macros().iter().all(|m| m.name != "Broken"));
    assert!(
        library.broken().contains_key("Broken"),
        "broken: {:?}",
        library.broken()
    );
    assert!(library.macro_name_taken("Broken", None));
    sqyre_validate::validate_macro(macro_named(&library, "Keep")).expect("validate Keep");
}
