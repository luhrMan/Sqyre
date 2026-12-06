//! Layouts (sqyre-lite): page, panel, and top-toolbar arrangement.
//!
//! Pure structure over egui natives; contents are caller-provided. The concrete
//! page implementation that builds on these lives in [`crate::ui::construction`].

pub mod page;
pub mod panel;
pub mod top_toolbar;

pub use page::sqyre_main_page;
pub use panel::sqyre_side_panel;
pub use top_toolbar::sqyre_top_toolbar;
