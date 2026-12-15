//! Architecture locks for this crate: it never names the renderer
//! (`next-overlay` decision 1) — neither in its manifest (the dependency
//! half, commit 1) nor in its sources (the source half, commit 3). The
//! app architecture suite carries the layer-edge row and the
//! unsafe/feature locks for every new crate.

#[test]
fn manifest_names_no_sqyre_next_ui() {
    let manifest = include_str!("../Cargo.toml");
    assert!(
        !manifest.contains("sqyre-next-ui"),
        "sqyre-next-overlay must not depend on sqyre-next-ui"
    );
}

#[test]
fn sources_name_no_sqyre_next_ui() {
    fn walk(dir: &std::path::Path, offenders: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, offenders);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if text.contains("sqyre_next_ui") {
                    offenders.push(path.display().to_string());
                }
            }
        }
    }
    let mut offenders = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut offenders,
    );
    assert!(
        offenders.is_empty(),
        "sqyre-next-overlay sources must not name sqyre-next-ui: {offenders:?}"
    );
}
