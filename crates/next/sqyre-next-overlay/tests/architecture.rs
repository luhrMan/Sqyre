//! Architecture lock for this crate: it never names the renderer
//! (`next-overlay` decision 1). The app architecture suite carries the
//! layer-edge row and the unsafe/feature locks for every new crate.

#[test]
fn manifest_names_no_sqyre_next_ui() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        !manifest.contains("sqyre-next-ui"),
        "sqyre-next-overlay must not depend on sqyre-next-ui"
    );
}
