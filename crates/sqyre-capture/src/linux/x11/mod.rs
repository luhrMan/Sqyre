//! X11 backends: capture, focus, selection grab, marks, XTest input, RECORD input watch.
//!
//! [`display`] and [`window`] are public so `sqyre-overlay` builds its button
//! windows on the same connection and window helpers.

pub(crate) mod capture;
pub mod display;
pub(crate) mod errors;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod input;
pub(crate) mod marks;
pub mod record;
pub(crate) mod secondary;
pub(crate) mod snapshot_overlay;
pub mod window;
