//! Program catalog fixtures shared by unit tests.

use sqyre_persist::{EntityOp, ProgramCatalog, ProgramItem};

/// The program [`game_catalog`] creates.
pub(crate) const GAME: &str = "Game";

/// Catalog at 1920x1080 holding program [`GAME`], then `ops` applied in order.
pub(crate) fn game_catalog(ops: &[EntityOp]) -> ProgramCatalog {
    let mut cat = ProgramCatalog::default();
    cat.set_resolution_key("1920x1080");
    let ops: Vec<_> = std::iter::once(EntityOp::create_program(GAME))
        .chain(ops.iter().cloned())
        .collect();
    cat.with(&ops).expect("fixture catalog ops apply")
}

/// Creates item `name` tagged `tags` in [`GAME`].
pub(crate) fn game_item(name: &str, tags: &[&str]) -> EntityOp {
    EntityOp::create_in(
        GAME,
        ProgramItem {
            name: name.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        },
    )
}
