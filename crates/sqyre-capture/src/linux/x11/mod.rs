//! X11 backends: capture, focus, selection grab / outline, point markers, XTest keys.
//!
//! [`display`] and [`window`] are public so `sqyre-overlay` builds its button
//! windows on the same connection and window helpers.

pub(crate) mod capture;
pub mod display;
pub(crate) mod errors;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod input;
pub(crate) mod outline;
pub(crate) mod point_markers;
pub(crate) mod secondary;
pub(crate) mod snapshot_overlay;
pub mod window;
