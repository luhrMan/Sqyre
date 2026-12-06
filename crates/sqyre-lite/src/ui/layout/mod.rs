//! Layouts (sqyre-lite): panel and top-toolbar arrangement.
//!
//! Pure structure over egui natives; contents are caller-provided. The page
//! layout that composes these lives in [`crate::ui::construction`].

pub mod panel;
pub mod top_toolbar;

pub use panel::sqyre_side_panel;
pub use top_toolbar::sqyre_top_toolbar;
