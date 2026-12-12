//! Clippy reads only the nearest `clippy.toml`, so sqyre-ui's repeats the
//! workspace's bans before adding its own.

use std::path::Path;

/// The `{ path = ... }` entries of the clippy config at `path`.
fn bans(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("{ path ="))
        .map(str::to_string)
        .collect()
}

#[test]
fn clippy_config_repeats_the_workspace_bans() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ours = bans(&crate_dir.join("clippy.toml"));
    let missing: Vec<_> = bans(&crate_dir.join("../../clippy.toml"))
        .into_iter()
        .filter(|ban| !ours.contains(ban))
        .collect();
    assert!(
        missing.is_empty(),
        "crates/sqyre-ui/clippy.toml lacks the workspace bans {missing:#?}"
    );
}
