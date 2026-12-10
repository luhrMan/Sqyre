//! OS-facing port traits (capture, automation, focus), diagnostic logging, and
//! execution telemetry (action log, highlight, runtime vars) shared by adapters
//! and the macro executor.

mod action_log;
mod automation_error;
mod capture_error;
mod capture_status;
mod click_fx;
mod detection_span;
mod diag;
mod domain_ports;
mod ffi_guard;
mod highlight;
mod image_limits;
mod perm_status;
mod port_error;
mod portal_remote;
mod preview;
mod runtime_vars;
mod session_desktop;
mod solid_capturer;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod window;
mod x11_input;

pub use action_log::{
    lines_for, ActionLogEntry, ActionLogger, FindContext, ImageAnnotation, LogFind, LogImage,
    SharedActionLog, MAX_ENTRIES_PER_ACTION,
};
pub use automation_error::AutomationError;
pub use capture_error::{CaptureError, NotReady};
pub use capture_status::{
    desktop_cursor_position, install_capture_status, linux_session_capture_warning,
    nudge_portal_capture_after_ui_hide, pipewire_stream_waking, portal_cursor_position,
    portal_input_ready, portal_screencast_granted, portal_stream_frame_count,
    preferred_monitor_rects, release_capture_frame_cache, release_idle_capture_frame_cache,
    request_portal_screencast_picker, revoke_portal_grants, set_overlay_buttons_in_detection,
    set_pipewire_suspend_on_idle, shared_capturer_dead, shared_capturer_is_opening,
    shared_capturer_open_may_block, shared_capturer_ready, CaptureStatusHooks,
};
pub use click_fx::{ClickFxSink, SharedClickFx};
pub use detection_span::{overlay_macro_hide_held, set_overlay_macro_hide_hooks, OverlayMacroHide};
pub use diag::{
    cap_log, disk_logging_enabled, event_log, log_dir, mark_site, note, process_exiting,
    read_last_site, set_disk_logging, set_log_dir, set_process_exiting, CRASH_LOG_FILE,
    DIAG_LOG_FILE, LAST_SITE_FILE, SITE_HIST_FILE,
};
pub use domain_ports::{
    CollectionArea, ContinueKeyWaiter, CoordinateResolver, IconStore, MacroLookup, RunPrompt,
};
pub use ffi_guard::catch_ffi;
pub use highlight::{
    clear_highlights, highlight_clear, highlight_cursor, highlight_fill, ActionHighlighter,
    HighlightEvent, HighlightKind, HighlightSnapshot, SharedHighlighter,
};
pub use image_limits::{
    decode_image_bounded, image_decode_limits, read_file_capped, MAX_IMAGE_DECODE_ALLOC,
    MAX_IMAGE_DECODE_DIM, MAX_IMAGE_FILE_BYTES,
};
pub use perm_status::PermStatus;
pub use port_error::PortError;
pub use portal_remote::PortalRemoteInput;
pub use preview::PreviewCapturer;
pub use runtime_vars::{RuntimeVarSink, SharedRuntimeVars};
pub use session_desktop::{cosmic_desktop_session, desktop_name_is_cosmic, LinuxSessionKind};
pub use solid_capturer::SolidCapturer;
pub use window::{NoWindows, ProcessIcon, WindowDirectory, WindowInfo};
pub use x11_input::{LinuxInput, X11Input};

use image::RgbaImage;
use rayon::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// Human-readable application name (window titles, tray tooltip).
pub const APP_NAME: &str = "Sqyre";
/// Lowercase process/app-id name (`sqyre` binary, Wayland app_id, config dir).
pub const APP_ID: &str = "sqyre";
/// Per-user data directory name under the home directory.
pub const APP_DIR_NAME: &str = ".sqyre";

/// Fallback frame-identity token for backends with no frame counter: every call
/// is a new value, so equal tokens always mean identical pixels (never dedups).
pub fn unique_frame_token() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Mouse move options.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveOptions {
    pub smooth: bool,
    pub low: f64,
    pub high: f64,
    pub delay_ms: i32,
}

/// Absolute virtual-desktop rectangle (inclusive left/top, exclusive right/bottom
/// when used as x,y,w,h via helpers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DesktopRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// One display in sorted slot order (`index` is 1-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorSlot {
    pub index: u32,
    pub rect: DesktopRect,
}

impl DesktopRect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// Normalize two corners so left≤right and top≤bottom.
    pub fn normalize_corners(ax: i32, ay: i32, bx: i32, by: i32) -> (i32, i32, i32, i32) {
        let (left, right) = if ax <= bx { (ax, bx) } else { (bx, ax) };
        let (top, bottom) = if ay <= by { (ay, by) } else { (by, ay) };
        (left, top, right, bottom)
    }

    pub fn from_corners(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let (left, top, right, bottom) = Self::normalize_corners(left, top, right, bottom);
        Self {
            x: left,
            y: top,
            w: (right - left).max(0),
            h: (bottom - top).max(0),
        }
    }

    pub fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// Exclusive right edge.
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    /// Exclusive bottom edge.
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    /// Whether `(x, y)` lies inside (left/top inclusive, right/bottom exclusive).
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// Whether both rectangles are non-empty and share at least one pixel.
    pub fn overlaps(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Smallest rectangle covering both.
    pub fn union(self, other: Self) -> Self {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        Self {
            x: left,
            y: top,
            w: self.right().max(other.right()) - left,
            h: self.bottom().max(other.bottom()) - top,
        }
    }

    /// Smallest rectangle covering every non-empty rectangle; `None` when there is none.
    pub fn union_all(rects: impl IntoIterator<Item = Self>) -> Option<Self> {
        rects
            .into_iter()
            .filter(|r| !r.is_empty())
            .reduce(Self::union)
    }

    /// The rectangle in `rects` containing `(x, y)`, else the first (primary);
    /// `None` when `rects` is empty.
    pub fn containing(rects: &[Self], x: i32, y: i32) -> Option<Self> {
        rects
            .iter()
            .find(|r| r.contains(x, y))
            .or_else(|| rects.first())
            .copied()
    }
}

/// Packed RGB capture (no alpha) for search / OCR / find-pixel hot paths.
#[derive(Debug, Clone)]
pub struct RgbCapture {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbCapture {
    /// Strip alpha from an RGBA capture.
    pub fn from_rgba(img: &RgbaImage) -> Self {
        let width = img.width();
        let height = img.height();
        let mut data = vec![0u8; width as usize * height as usize * 3];
        data.par_chunks_exact_mut(3)
            .zip(img.as_raw().par_chunks_exact(4))
            .for_each(|(dst, src)| dst.copy_from_slice(&src[..3]));
        Self {
            width,
            height,
            data,
        }
    }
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

/// Mouse / keyboard / timing / clipboard.
pub trait AutomationBackend {
    fn milli_sleep(&mut self, ms: i32);
    fn move_to(&mut self, x: i32, y: i32, opts: MoveOptions);
    /// Cursor position in virtual-desktop pixels; `None` when the backend cannot
    /// read it. Used for click-effect feedback on presses with no prior move.
    fn cursor_position(&mut self) -> Option<(i32, i32)>;
    fn click(
        &mut self,
        button: sqyre_domain::MouseButton,
        down: bool,
    ) -> Result<(), AutomationError>;
    fn scroll(&mut self, up: bool) -> Result<(), AutomationError>;
    fn key_down(&mut self, key: sqyre_domain::Key) -> Result<(), AutomationError>;
    fn key_up(&mut self, key: sqyre_domain::Key) -> Result<(), AutomationError>;
    /// Type one character. Returns `Err` like the other key methods so a failed
    /// keystroke surfaces instead of silently dropping out of typed text.
    fn type_char(&mut self, ch: char) -> Result<(), AutomationError>;
    fn write_clipboard(&mut self, s: &str) -> Result<(), AutomationError>;
}

/// Screen capture in absolute virtual-desktop coordinates.
pub trait ScreenCapturer {
    fn capture_monitor(&mut self, display_index: i32) -> Result<RgbaImage, CaptureError>;
    fn capture_rect(&mut self, rect: DesktopRect) -> Result<RgbaImage, CaptureError>;
    fn virtual_bounds(&mut self) -> Result<DesktopRect, CaptureError>;

    /// Per-monitor (width, height) in display order.
    /// Default: one entry from [`Self::virtual_bounds`].
    fn monitor_sizes(&mut self) -> Result<Vec<(i32, i32)>, CaptureError> {
        let vb = self.virtual_bounds()?;
        Ok(vec![(vb.w, vb.h)])
    }

    /// Capture RGB (no alpha) for a desktop rect.
    ///
    /// **Override this on every shipping backend.** The default allocates a full
    /// RGBA frame via [`Self::capture_rect`] then strips alpha (`RgbCapture::from_rgba`),
    /// doubling pixel traffic versus a direct RGB path. X11, Windows GDI, and Portal
    /// already override; stubs and future adapters must do the same — do not rely on
    /// the default in production capture code.
    ///
    /// Checklist for a new `ScreenCapturer` impl:
    /// 1. Implement `capture_rect_rgb` (and preferably `capture_rect_rgb_fresh`) with a
    ///    native RGB or strip-in-place path — no RGBA round-trip for search crops.
    /// 2. Keep Win UI/preview BGRA→RGBA sequential (no Rayon on the glow/UI thread).
    /// 3. Prefer shared row kernels in `sqyre-capture::pixel_convert` when the layout
    ///    matches X11/Portal formats.
    fn capture_rect_rgb(&mut self, rect: DesktopRect) -> Result<RgbCapture, CaptureError> {
        Ok(RgbCapture::from_rgba(&self.capture_rect(rect)?))
    }

    /// RGB capture that waits for a newer compositor frame when the backend
    /// caches buffers (portal + PipeWire). Used for image search and wait/repeat
    /// retries — not the default one-shot OCR / find-pixel crop.
    /// Default: same as [`Self::capture_rect_rgb`].
    fn capture_rect_rgb_fresh(&mut self, rect: DesktopRect) -> Result<RgbCapture, CaptureError> {
        self.capture_rect_rgb(rect)
    }

    /// Capture a search-area rectangle after basic size checks.
    fn capture_search_area(
        &mut self,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    ) -> Result<(RgbaImage, DesktopRect), CaptureError> {
        let vb = self.virtual_bounds().ok();
        let rect = clamp_search_rect(left, top, right, bottom, vb)?;
        let img = self.capture_rect(rect)?;
        Ok((img, rect))
    }

    /// RGB search-area capture (preferred for image/OCR/pixel matching).
    ///
    /// `fresh` waits for a newer compositor frame on caching backends when the
    /// screen was dirtied by input, or on wait/repeat retries. Clean nested image
    /// searches crop the latest cache.
    ///
    /// The third return value is a frame-identity token: two captures that report
    /// the same token for the same rect carry byte-identical pixels, so a
    /// detection result computed for one can be reused for the other without
    /// re-matching. Backends without a frame counter return a unique token per
    /// call (see [`unique_frame_token`]) and never dedup.
    fn capture_search_area_rgb(
        &mut self,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        fresh: bool,
    ) -> Result<(RgbCapture, DesktopRect, u64), CaptureError> {
        let vb = self.virtual_bounds().ok();
        let rect = clamp_search_rect(left, top, right, bottom, vb)?;
        let img = if fresh {
            self.capture_rect_rgb_fresh(rect)?
        } else {
            self.capture_rect_rgb(rect)?
        };
        Ok((img, rect, unique_frame_token()))
    }
}

/// A window addressed the same way [`WindowFocuser::focus`] takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedWindow {
    pub process_path: String,
    pub window_title: String,
}

/// Bring a window to the front by executable path + title.
pub trait WindowFocuser: Send + Sync {
    fn focus(&self, process_path: &str, window_title: &str) -> Result<(), AutomationError>;
    /// The window that currently has focus, if it can be focused again by [`Self::focus`].
    fn focused(&self) -> Result<Option<FocusedWindow>, AutomationError>;
}

/// Live multi-monitor layout for catalog seeding and UI geometry.
///
/// Implemented by the capture crate (`OsMonitorLayout`). App leaf modules take
/// `&dyn MonitorLayout` instead of calling capture free functions directly.
pub trait MonitorLayout {
    /// Usable monitor rects in virtual-desktop coordinates (primary-first when known).
    fn preferred_rects(&self) -> Vec<DesktopRect>;

    /// Display count for UI builtins; at least 1 when capture is unavailable.
    fn count(&self) -> usize {
        self.preferred_rects().len().max(1)
    }

    /// Slot-1 resolution key (`"{w}x{h}"`), or `None` when no display is ready.
    fn primary_resolution_key(&self) -> Option<String>;

    /// Primary monitor DPI scale (`dpi / 96`), or `None` when unknown.
    fn primary_scale(&self) -> Option<f32>;
}

/// A [`MonitorLayout`] with no displays (tests, builds without capture).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMonitors;

impl MonitorLayout for NoMonitors {
    fn preferred_rects(&self) -> Vec<DesktopRect> {
        Vec::new()
    }

    fn primary_resolution_key(&self) -> Option<String> {
        None
    }

    fn primary_scale(&self) -> Option<f32> {
        None
    }
}

/// Catalog item metadata (name, stack size, grid dimensions, tags) for icon lookups.
#[derive(Debug, Clone, Default)]
pub struct ItemMeta {
    pub name: String,
    pub stack_max: i32,
    pub cols: i32,
    pub rows: i32,
    pub tags: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::DesktopRect;

    fn r(x: i32, y: i32, w: i32, h: i32) -> DesktopRect {
        DesktopRect { x, y, w, h }
    }

    #[test]
    fn from_corners_normalizes_and_degenerate_corners_are_empty() {
        let a = DesktopRect::from_corners(10, 20, 5, 40);
        assert_eq!(a, r(5, 20, 5, 20));
        assert_eq!((a.right(), a.bottom()), (10, 40));
        assert!(!a.is_empty());
        assert!(DesktopRect::from_corners(1, 1, 1, 1).is_empty());
    }

    #[test]
    fn contains_is_inclusive_left_top_exclusive_right_bottom() {
        let a = r(10, 20, 5, 5);
        assert!(a.contains(10, 20));
        assert!(a.contains(14, 24));
        assert!(!a.contains(15, 20));
        assert!(!a.contains(10, 25));
        assert!(!a.contains(9, 20));
    }

    #[test]
    fn overlaps_needs_a_shared_pixel_and_non_empty_rects() {
        let a = r(0, 0, 10, 10);
        assert!(a.overlaps(r(9, 9, 5, 5)));
        assert!(!a.overlaps(r(10, 0, 5, 5)), "touching edges do not overlap");
        assert!(!a.overlaps(r(5, 5, 0, 3)), "empty rects never overlap");
        assert!(r(5, 5, 1, 1).overlaps(a));
    }

    #[test]
    fn union_covers_both_and_union_all_skips_empty() {
        assert_eq!(r(0, 0, 10, 10).union(r(20, 5, 5, 20)), r(0, 0, 25, 25));
        assert_eq!(
            DesktopRect::union_all([r(0, 0, 0, 0), r(-10, 0, 10, 10), r(5, 5, 5, 5)]),
            Some(r(-10, 0, 20, 10))
        );
        assert_eq!(DesktopRect::union_all([r(3, 3, 0, 4)]), None);
    }

    #[test]
    fn containing_picks_the_rect_under_the_point_then_the_first() {
        let rects = [r(0, 0, 1920, 1080), r(1920, 0, 2560, 1440)];
        assert_eq!(DesktopRect::containing(&rects, 2000, 10), Some(rects[1]));
        assert_eq!(DesktopRect::containing(&rects, -50, 10), Some(rects[0]));
        assert_eq!(DesktopRect::containing(&[], 0, 0), None);
    }
}
