//! Desktop overlays the app drives: overlay-button visibility polling and
//! context-menu routing, the edge-docked quick-access hub, the recording
//! outline / grab / HUD, and click-effect feedback.

#[cfg(feature = "native-runtime")]
pub(crate) mod click_fx;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod context;
pub(crate) mod quick_access;
#[cfg(feature = "native-runtime")]
pub(crate) mod recording;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod visibility;
