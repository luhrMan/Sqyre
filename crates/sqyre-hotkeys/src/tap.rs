//! A tap: the OS hooks' events handed to a caller instead of the bridges.
//!
//! The new tree routes hook events through its own router; a tap gives it
//! the same events [`crate::OsHotkeys`] would route, from the same OS watch.

use crate::{HookEvent, TapError};
use std::sync::Arc;

/// Where a tap's events go.
#[derive(Clone)]
pub struct HookTap {
    /// Each key, button and wanted move, on the hook thread.
    pub on_event: Arc<dyn Fn(HookEvent) + Send + Sync>,
    /// Whether pointer motion is wanted now. Asked before any work for a
    /// move, so it must be lock-free: a flood of moves stays cheap.
    pub wants_moves: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Why the watch ended before the tap was dropped.
    pub on_end: Arc<dyn Fn(TapError) + Send + Sync>,
}
