//! Packed RGB capture and the helpers that crop a search area.

use crate::CaptureError;
use sqyre_next_ports::DesktopRect;
use std::sync::atomic::{AtomicU64, Ordering};

/// Packed RGB capture (no alpha) for search / OCR / find-pixel hot paths.
#[derive(Debug, Clone)]
pub struct RgbCapture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Fallback frame-identity token for backends with no frame counter: every call
/// is a new value, so equal tokens always mean identical pixels (never dedups).
pub fn unique_frame_token() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Clamp a search-area box to optional virtual-desktop bounds.
pub fn clamp_search_rect(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    vb: Option<DesktopRect>,
) -> Result<DesktopRect, CaptureError> {
    let mut rect = DesktopRect::from_corners(left, top, right, bottom);
    if rect.is_empty() {
        return Err(CaptureError::EmptySearchArea {
            left,
            top,
            right,
            bottom,
        });
    }
    if let Some(vb) = vb {
        let lx = left.max(vb.x);
        let ty = top.max(vb.y);
        let rx = right.min(vb.x + vb.w);
        let by = bottom.min(vb.y + vb.h);
        rect = DesktopRect::from_corners(lx, ty, rx, by);
        if rect.is_empty() {
            return Err(CaptureError::OutsideVirtualDesktop);
        }
    }
    Ok(rect)
}
