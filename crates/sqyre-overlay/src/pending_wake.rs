//! Wake the egui loop when an overlay click is queued.
//!
//! Overlay fires only drain on a ROOT frame; see [`sqyre_ui::host::wake`] for why a single
//! `request_repaint` is not enough.

use sqyre_ui::host::wake::DrainWaker;

/// Nudges until the shared overlay pending queue drains.
pub(crate) static OVERLAY_WAKER: DrainWaker = DrainWaker::new("sqyre-overlay-wake");
