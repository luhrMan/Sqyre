//! Desktop overlays the app drives: overlay-button visibility polling and
//! context-menu routing, the edge-docked quick-access hub (overlay buttons only), and
//! click-effect feedback. The recording outline / grab / HUD is
//! [`sqyre_overlay::RecordingOverlay`].

#[cfg(feature = "native-runtime")]
pub(crate) mod click_fx;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod context;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod quick_access;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod visibility;
