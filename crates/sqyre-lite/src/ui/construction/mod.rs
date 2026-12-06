//! Construction (sqyre-lite): the concrete implementation that builds the UI.
//!
//! Composes [`crate::ui::layout`] panels + [`crate::ui::widgets`] constructors
//! into pages; contents are caller-provided.

pub mod page;

pub use page::sqyre_main_page;
