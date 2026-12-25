//! Android: accessibility screenshots or MediaProjection frames from the Kotlin shell,
//! plus app launch as focus.
//!
//! The display is the whole virtual desktop: one monitor at (0, 0) in physical pixels,
//! the same space accessibility gestures use.

use crate::AutomationError;
use crate::RgbCapture;
use crate::{
    crop_packed_rgba, crop_packed_rgba_to_rgb, CaptureError, NotReady, ProcessIcon, WindowInfo,
    PROCESS_ICON_TARGET_PX,
};
use image::RgbaImage;
use sqyre_android::{
    bridge, enter_screenshot_capture, frames, prefer_screenshot, screenshots_keep_up, AndroidError,
    Frame, LaunchableApp, Projection,
};
use sqyre_ports::{DesktopRect, HeldSpan};
use std::time::Duration;

/// How long one capture waits for the projection to deliver a frame.
const FRAME_WAIT: Duration = Duration::from_millis(500);

/// Stateless handle; frames live in [`sqyre_android::frames`].
///
/// `open` always succeeds: the shared slot caches its first result, and consent is
/// requested lazily by the first capture instead.
pub struct OsCapturer;

crate::define_shared_run_capturer!();

impl OsCapturer {
    pub fn open() -> Result<Self, CaptureError> {
        Ok(Self)
    }

    pub fn capture_rect_ref(&self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        to_rgba(&load_frame(false)?.1, rect)
    }

    pub fn capture_rect_fresh_ref(&self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        to_rgba(&load_frame(true)?.1, rect)
    }

    pub fn capture_rect_rgb_ref(&self, rect: DesktopRect) -> Result<RgbCapture, CaptureError> {
        to_rgb(&load_frame(false)?.1, rect)
    }

    pub fn capture_rect_rgb_fresh_ref(
        &self,
        rect: DesktopRect,
    ) -> Result<RgbCapture, CaptureError> {
        to_rgb(&load_frame(true)?.1, rect)
    }

    /// Search-area capture returning the frame's store generation as its token:
    /// a repeated token means byte-identical pixels, so detection can reuse the
    /// previous result instead of re-matching a static screen.
    pub fn capture_search_area_rgb_ref(
        &self,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        fresh: bool,
    ) -> Result<(RgbCapture, DesktopRect, u64), CaptureError> {
        let _omit = crate::detection_omit_guard();
        let fresh = fresh || crate::detection_omit_needs_fresh_frame();
        let vb = self.virtual_bounds_ref().ok();
        let rect = crate::clamp_search_rect(left, top, right, bottom, vb)?;
        let (generation, frame) = load_frame(fresh)?;
        Ok((to_rgb(&frame, rect)?, rect, generation))
    }

    /// Crop the backdrop (last screen seen while Sqyre was hidden) for editor previews.
    pub fn capture_backdrop_rect_ref(&self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        let (_, frame) = frames().backdrop().ok_or(CaptureError::NoSavedScreen)?;
        to_rgba(&frame, rect)
    }

    /// Frames are already deduplicated by the store, so every capture is "quiet".
    pub fn capture_rect_rgb_quiet_ref(
        &self,
        rect: DesktopRect,
    ) -> Result<(RgbCapture, bool), CaptureError> {
        self.capture_rect_rgb_ref(rect).map(|rgb| (rgb, true))
    }

    /// Drop the cached frame and stop copying until the next capture.
    pub fn release_cpu_frame_cache(&self) {
        frames().release();
    }

    /// The frame store reloads on demand — always false.
    pub fn is_dead(&self) -> bool {
        false
    }

    pub fn cpu_frame_cache_bytes(&self) -> usize {
        frames().cached_bytes()
    }

    pub fn virtual_bounds_ref(&self) -> Result<DesktopRect, CaptureError> {
        let (w, h) = bridge::display_size().map_err(projection_error)?;
        Ok(DesktopRect { x: 0, y: 0, w, h })
    }

    pub fn monitor_rects_ref(&self) -> Result<Vec<DesktopRect>, CaptureError> {
        Ok(vec![self.virtual_bounds_ref()?])
    }

    pub fn monitor_sizes_ref(&self) -> Result<Vec<(i32, i32)>, CaptureError> {
        Ok(self
            .monitor_rects_ref()?
            .into_iter()
            .map(|r| (r.w, r.h))
            .collect())
    }
}

/// Screenshots for this thread until the span drops, when they keep up with
/// looks no closer together than `closest`; else its first look asks for
/// recording.
pub(crate) fn pace(closest: Option<Duration>) -> HeldSpan {
    let supported = bridge::screenshot_supported().unwrap_or_else(|e| {
        sqyre_ports::diag::note(&format!("cap: screenshot support unknown: {e}"));
        false
    });
    let shots = supported && screenshots_keep_up(closest);
    sqyre_ports::diag::note(&format!(
        "cap: run paced shots={shots} supported={supported} closest={closest:?}"
    ));
    if !shots {
        return HeldSpan::none();
    }
    let guard = enter_screenshot_capture();
    HeldSpan::new(move || drop(guard))
}

/// Projection stream when recording is up or this thread did not ask for screenshots.
fn load_frame(fresh: bool) -> Result<(u64, Frame), CaptureError> {
    if frames().projection() == Projection::Running || !prefer_screenshot() {
        return if fresh { fresh_frame() } else { latest_frame() };
    }
    screenshot_frame(fresh)
}

/// One accessibility screenshot. A recent cached frame satisfies a non-fresh read.
/// Failure is a real error: it must not look like consent is still pending.
fn screenshot_frame(fresh: bool) -> Result<(u64, Frame), CaptureError> {
    sqyre_ports::diag::mark_site(if fresh {
        "cap:shot:fresh"
    } else {
        "cap:shot:latest"
    });
    let request = frames().begin_shot(fresh);
    if let Some(hit) = request.cached {
        return Ok(hit);
    }
    bridge::take_screenshot().map_err(shot_error)?;
    frames()
        .wait_for_shot(request.generation, FRAME_WAIT)
        .map_err(shot_error)
}

fn shot_error(error: AndroidError) -> CaptureError {
    CaptureError::Projection(error.to_string())
}

fn latest_frame() -> Result<(u64, Frame), CaptureError> {
    sqyre_ports::diag::mark_site("cap:latest:req");
    let t = std::time::Instant::now();
    let r = frames()
        .latest(FRAME_WAIT)
        .map_err(start_projection_on_error);
    sqyre_ports::diag::mark_site(if r.is_ok() {
        "cap:latest:ok"
    } else {
        "cap:latest:err"
    });
    if t.elapsed() > Duration::from_millis(400) {
        sqyre_ports::diag::note(&format!(
            "cap: latest slow elapsed={}ms ok={}",
            t.elapsed().as_millis(),
            r.is_ok()
        ));
    }
    r
}

fn fresh_frame() -> Result<(u64, Frame), CaptureError> {
    sqyre_ports::diag::mark_site("cap:fresh:req");
    let t = std::time::Instant::now();
    let r = frames()
        .fresh(FRAME_WAIT)
        .map_err(start_projection_on_error);
    sqyre_ports::diag::mark_site(if r.is_ok() {
        "cap:fresh:ok"
    } else {
        "cap:fresh:err"
    });
    if t.elapsed() > Duration::from_millis(400) {
        sqyre_ports::diag::note(&format!(
            "cap: fresh slow elapsed={}ms ok={}",
            t.elapsed().as_millis(),
            r.is_ok()
        ));
    }
    r
}

/// Not-started projections ask the shell for consent; the caller retries on `NotReady`.
fn start_projection_on_error(e: AndroidError) -> CaptureError {
    match e {
        AndroidError::NotStarted => match bridge::request_projection() {
            Ok(()) => NotReady::AwaitingProjection.into(),
            Err(e) => projection_error(e),
        },
        AndroidError::NoFrame => NotReady::AwaitingFirstFrame.into(),
        other => projection_error(other),
    }
}

fn projection_error(e: AndroidError) -> CaptureError {
    CaptureError::Projection(e.to_string())
}

/// Validated crop window inside a frame.
struct Window {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

fn window(frame: &Frame, rect: DesktopRect) -> Result<Window, CaptureError> {
    if rect.is_empty() {
        return Err(CaptureError::EmptyRect);
    }
    let (x, y, w, h) = (
        i64::from(rect.x),
        i64::from(rect.y),
        i64::from(rect.w),
        i64::from(rect.h),
    );
    if x < 0 || y < 0 || x + w > i64::from(frame.width()) || y + h > i64::from(frame.height()) {
        return Err(CaptureError::OutsideVirtualDesktop);
    }
    Ok(Window {
        x: x as usize,
        y: y as usize,
        w: w as usize,
        h: h as usize,
    })
}

fn to_rgba(frame: &Frame, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
    let win = window(frame, rect)?;
    let data = crop_packed_rgba(
        frame.rgba(),
        frame.width() as usize,
        win.x,
        win.y,
        win.w,
        win.h,
    );
    RgbaImage::from_raw(win.w as u32, win.h as u32, data).ok_or(CaptureError::GetImage {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
    })
}

fn to_rgb(frame: &Frame, rect: DesktopRect) -> Result<RgbCapture, CaptureError> {
    let win = window(frame, rect)?;
    let data = crop_packed_rgba_to_rgb(
        frame.rgba(),
        frame.width() as usize,
        win.x,
        win.y,
        win.w,
        win.h,
    );
    Ok(RgbCapture {
        width: win.w as u32,
        height: win.h as u32,
        data,
    })
}

/// Focus Window picker rows: one per launchable app (package as path, label as title).
pub fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    let apps =
        bridge::launchable_apps().map_err(|e| CaptureError::Message(format!("app list: {e}")))?;
    Ok(apps
        .iter()
        .map(|app| WindowInfo {
            icon: process_icon(&app.package),
            ..window_info(app)
        })
        .collect())
}

/// Launcher icon for the app package bound as `process_path`.
pub fn process_icon(process_path: &str) -> Option<ProcessIcon> {
    let package = process_path.trim();
    if package.is_empty() {
        return None;
    }
    match bridge::app_icon(package, PROCESS_ICON_TARGET_PX) {
        Ok(icon) => icon.map(|i| ProcessIcon {
            width: i.side,
            height: i.side,
            rgba: i.rgba,
        }),
        Err(e) => {
            sqyre_ports::diag::note(&format!("app icon {package}: {e}"));
            None
        }
    }
}

/// App that came to the front last (tracked by the accessibility service).
///
/// While Sqyre's activity is started, that package is the foreground app even if an
/// overlay window also belongs to it. The service ignores its own window events.
pub fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    if frames().shell_visible() {
        return Ok(Some(WindowInfo {
            title: crate::APP_NAME.into(),
            process_name: crate::APP_NAME.into(),
            process_path: crate::ANDROID_APP_PACKAGE.into(),
            icon: None,
        }));
    }
    let app = bridge::foreground_app()
        .map_err(|e| CaptureError::Message(format!("foreground app: {e}")))?;
    Ok(app.as_ref().map(window_info))
}

fn window_info(app: &LaunchableApp) -> WindowInfo {
    WindowInfo {
        title: app.label.clone(),
        process_name: app.short_name().to_string(),
        process_path: app.package.clone(),
        icon: None,
    }
}

/// Focus Window on Android: launch (or bring forward) the app whose package is the
/// bound process path. A non-empty title must equal the app label.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsWindowFocuser;

impl crate::WindowFocuser for OsWindowFocuser {
    fn focus(&self, process_path: &str, window_title: &str) -> Result<(), AutomationError> {
        let package = process_path.trim();
        if package.is_empty() {
            return Err(AutomationError::InvalidArg(
                "focus window: app package is empty".into(),
            ));
        }
        bridge::launch(package, window_title.trim()).map_err(|e| match e {
            AndroidError::AppNotFound | AndroidError::TitleMismatch => {
                AutomationError::WindowNotFound {
                    process_path: package.to_string(),
                    title: window_title.to_string(),
                }
            }
            other => AutomationError::Message(other.to_string()),
        })
    }

    fn focused(&self) -> Result<Option<crate::FocusedWindow>, AutomationError> {
        crate::focused_window_target()
    }
}
