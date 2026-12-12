//! Catalog fixtures for tests, here and in other crates (through the
//! `test-support` feature, enabled from `[dev-dependencies]` only).

use crate::{EntityOp, ProgramCatalog, ProgramFields, ProgramItem};

/// The program [`game_catalog`] creates.
pub const GAME: &str = "Game";

/// Catalog at 1920x1080 holding program [`GAME`], then `ops` applied in order.
pub fn game_catalog(ops: &[EntityOp]) -> ProgramCatalog {
    let mut cat = ProgramCatalog::default();
    cat.set_resolution_key("1920x1080");
    let ops: Vec<_> = std::iter::once(EntityOp::create_program(GAME))
        .chain(ops.iter().cloned())
        .collect();
    cat.with(&ops).expect("fixture catalog ops apply")
}

/// Creates item `name` tagged `tags` in [`GAME`].
pub fn game_item(name: &str, tags: &[&str]) -> EntityOp {
    EntityOp::create_in(
        GAME,
        ProgramItem {
            name: name.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        },
    )
}

/// Creates program `name` bound to the process at `process_path` showing
/// window `window_title`.
pub fn bound_program(name: &str, process_path: &str, window_title: &str) -> [EntityOp; 2] {
    [
        EntityOp::create_program(name),
        EntityOp::update_program(
            name,
            ProgramFields {
                process_path: process_path.into(),
                window_title: window_title.into(),
                ..Default::default()
            },
        ),
    ]
}

/// Write `bytes` to `path`, making its folders: for fixtures in crates that
/// write no files themselves. Panics on failure.
pub fn write_file(path: &std::path::Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create fixture folder");
    }
    std::fs::write(path, bytes).expect("write fixture");
}
