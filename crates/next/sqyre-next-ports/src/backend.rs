//! The cause a kept crate's error travels under.

use std::sync::Arc;

/// A kept crate's own error, carried as the `#[source]` of a ports error's
/// `Backend` variant so its cause is never flattened to text.
///
/// The ports cannot name a kept crate's types (I24), so the cause is a trait
/// object. This is the one named exception to the ban on `dyn Error` in an
/// API (owner, 2026-12-12, `structure/plans/next-run.md` decision 9). It lives
/// only here, and it ends at the switch-over, when the kept crates implement
/// these ports with typed errors of their own.
pub type BackendCause = Arc<dyn std::error::Error + Send + Sync>;
