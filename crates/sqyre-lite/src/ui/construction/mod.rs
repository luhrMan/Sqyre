//! Construction (sqyre-lite): concrete implementation that builds the UI.
//!
//! Builds concrete pages/apps on top of [`crate::ui::layout`] +
//! [`crate::ui::widgets`]; contents are caller-provided.

pub mod page;

pub use page::{run, SqyreLite};
