//! Construction (sqyre-lite): concrete implementation that builds the UI.
//!
//! App run in [`main`]; concrete pages in [`pages`]; built on
//! [`crate::ui::layout`] + [`crate::ui::widgets`].

pub mod main;
pub mod pages;

pub use main::run;
pub use pages::page::SqyreLite;
