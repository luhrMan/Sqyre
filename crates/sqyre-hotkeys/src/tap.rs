//! Where an OS hook's events go.

use crate::TapError;
use sqyre_bridges::HookEvent;
use std::sync::Arc;

/// What a hook backend calls, on its own thread.
#[derive(Clone)]
pub(crate) struct HookTap {
    /// Each key, button and wanted move.
    pub on_event: Arc<dyn Fn(HookEvent) + Send + Sync>,
    /// Whether pointer motion is wanted now. Asked before any work for a
    /// move, so it must be lock-free: a flood of moves stays cheap.
    pub wants_moves: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Why the watch ended before its handle was dropped.
    pub on_end: Arc<dyn Fn(TapError) + Send + Sync>,
}
