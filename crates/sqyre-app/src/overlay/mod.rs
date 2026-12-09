//! Desktop overlays the app drives: the image match behind overlay-button
//! visibility gates, context-menu routing, the edge-docked quick-access hub
//! (overlay buttons only), and click-effect feedback. The gate scheduler and
//! the recording outline / grab / HUD live in `sqyre-overlay`.

#[cfg(feature = "native-runtime")]
pub(crate) mod click_fx;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod context;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod gate_match;
#[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
pub(crate) mod quick_access;
