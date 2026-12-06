//! Construction (sqyre-lite): concrete implementation that builds the UI.
//!
//! App run in [`app`]; concrete pages in [`pages`]; built on
//! [`crate::ui::layout`] + [`crate::ui::widgets`].

pub mod app;
pub mod nav;
pub mod pages;

pub use app::run;
pub use pages::mainpage::SqyreLite;
