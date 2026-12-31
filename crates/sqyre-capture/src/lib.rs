//! Screen capture in absolute virtual-desktop coordinates.

#[cfg(target_os = "android")]
mod android;
mod automation_error;
mod error;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod grab_stub;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod marks;
#[cfg(target_os = "linux")]
use linux::marks as platform_marks;
#[cfg(target_os = "windows")]
use win::marks as platform_marks;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod marks_stub;
mod pixel_convert;
mod ports;
mod rgb;
mod selection_grab;
mod session_desktop;
#[macro_use]
mod shared_run;
mod stub;
#[cfg(target_os = "windows")]
mod win;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod window_match;

mod ports_bridge;

pub use automation_error::{AutomationError, WindowFocuser};
pub use error::{CaptureError, NotReady};
pub use ports::{OsCapture, OsWindows};
pub use rgb::{clamp_search_rect, unique_frame_token, RgbCapture};
pub use session_desktop::{cosmic_desktop_session, LinuxSessionKind, APP_ID, APP_NAME};
pub use sqyre_ports::{DesktopRect, ProcessIcon, WindowInfo};

/// A window with no icon, for tests.
#[cfg(test)]
pub(crate) fn window(
    title: impl Into<String>,
    process_name: impl Into<String>,
    process_path: impl Into<String>,
) -> WindowInfo {
    WindowInfo {
        title: title.into(),
        process_name: process_name.into(),
        process_path: process_path.into(),
        icon: None,
    }
}
#[cfg(target_os = "linux")]
pub use linux::{
    reset_shared_capturer, shared_capturer, shared_capturer_if_ready, shared_capturer_is_opening,
    shared_capturer_open_superseded, LinuxCaptureBackend, LinuxSessionInfo, OsCapturer,
};
pub use pixel_convert::{
    crop_packed_rgba, crop_packed_rgba_to_rgb, strip_rgba_row_to_rgb, swizzle_row_to_rgba,
    zpixmap_to_rgb, zpixmap_to_rgba, PixelConvertError, RgbaSrcFormat, PARALLEL_ROW_GATE,
};
pub use ports_bridge::portal_stream_frames;
pub use selection_grab::GrabPoll;
pub use stub::NullCapturer;

#[cfg(target_os = "windows")]
pub use win::capture::{
    reset_shared_capturer, shared_capturer, shared_capturer_if_ready, shared_capturer_is_opening,
    shared_capturer_open_superseded, OsCapturer,
};

#[cfg(target_os = "android")]
pub use android::{
    reset_shared_capturer, shared_capturer, shared_capturer_if_ready, shared_capturer_is_opening,
    shared_capturer_open_superseded, OsCapturer, OsWindowFocuser,
};

#[cfg(target_os = "linux")]
pub use linux::wayland::layer_surface::{
    attach_argb_pixels, layer_shell_logical, layer_shell_surface_works, output_desktop_rect,
    AttachedShm, GrabAccum, LayerShellConn, OutputGeom,
};
#[cfg(target_os = "linux")]
pub use linux::wayland::{layer_overlay_available, OsWindowFocuser};

#[cfg(target_os = "windows")]
pub use win::focus::OsWindowFocuser;

#[cfg(target_os = "linux")]
pub use linux::{linux_input, LinuxInput, PortalRemoteInput, X11Input};
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use marks::OsMarkSurface;

#[cfg(target_os = "linux")]
pub use linux::grab::SelectionGrab;

#[cfg(target_os = "linux")]
pub use linux::x11::selection_cover::SelectionCover;

#[cfg(target_os = "windows")]
pub use win::grab::SelectionGrab;
#[cfg(target_os = "windows")]
pub use win::top_down_bgra;

/// Claim the desktop app id for this process before any portal call: move into
/// an `app-<id>-<pid>.scope` unit so xdg-desktop-portal can derive the id, and
/// (with `portal-capture`) register it before GlobalShortcuts caches an empty
/// one. No-op off Linux.
pub fn claim_app_id(app_id: &str) {
    #[cfg(target_os = "linux")]
    linux::app_scope::enter_app_scope(app_id);
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    linux::wayland::register_portal_app_now();
    #[cfg(not(target_os = "linux"))]
    let _ = app_id;
}

/// Keep the Wayland portal's restore token in `file`. Called before the first
/// capture; without it the desktop asks what to share every time. No-op where
/// there is no portal.
pub fn set_portal_token_file(file: std::path::PathBuf) {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    linux::wayland::set_portal_token_file(file);
    #[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
    let _ = file;
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub use marks_stub::OsMarkSurface;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub use grab_stub::SelectionGrab;

/// Other platforms: capture is not implemented.
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub type OsCapturer = NullCapturer;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn shared_capturer() -> Result<std::sync::Arc<OsCapturer>, CaptureError> {
    Err(CaptureError::UnsupportedPlatform)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn shared_capturer_if_ready() -> Option<Result<std::sync::Arc<OsCapturer>, CaptureError>> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn shared_capturer_is_opening() -> bool {
    false
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn reset_shared_capturer() {}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn shared_capturer_open_superseded() -> bool {
    false
}

/// Preferred pixel size when picking among multi-resolution OS icons.
pub const PROCESS_ICON_TARGET_PX: u32 = 48;

/// Best-effort icon for a bound process (`process_path` + optional `window_title`).
///
/// Linux: `_NET_WM_ICON` from a matching open window, then freedesktop theme icons.
/// Windows: icon resource from the executable (works even when the app is not running).
/// Android: launcher icon of the app package.
/// Other platforms: always `None`.
#[cfg(target_os = "linux")]
pub fn process_icon(process_path: &str, window_title: &str) -> Option<ProcessIcon> {
    if let Some(icon) = linux::x11::focus::process_icon(process_path, window_title) {
        return Some(icon);
    }
    let path = process_path.trim();
    if path.is_empty() {
        return None;
    }
    linux::wayland::desktop_icon_for_app_id(path)
        .or_else(|| linux::wayland::desktop_icon_for_pid(0, path))
}

#[cfg(target_os = "windows")]
pub fn process_icon(process_path: &str, window_title: &str) -> Option<ProcessIcon> {
    win::focus::process_icon(process_path, window_title)
}

#[cfg(target_os = "android")]
pub fn process_icon(process_path: &str, _window_title: &str) -> Option<ProcessIcon> {
    android::process_icon(process_path)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn process_icon(_process_path: &str, _window_title: &str) -> Option<ProcessIcon> {
    None
}

/// Xinerama / RandR output rects (physical layout). Independent of how many
/// ScreenCast streams the portal currently has open.
#[cfg(target_os = "linux")]
fn physical_monitor_rects() -> Vec<sqyre_ports::DesktopRect> {
    use sqyre_ports::DesktopRect;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static CACHE: Mutex<Option<(Instant, Vec<DesktopRect>)>> = Mutex::new(None);
    {
        let g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, rects)) = g.as_ref() {
            if at.elapsed() < Duration::from_millis(500) {
                return rects.clone();
            }
        }
    }
    let rects = crate::linux::x11::capture::query_x11_monitor_rects();
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), rects.clone()));
    rects
}

fn usable_desktop_rects(
    rects: impl IntoIterator<Item = sqyre_ports::DesktopRect>,
) -> Vec<sqyre_ports::DesktopRect> {
    let mut usable: Vec<sqyre_ports::DesktopRect> =
        rects.into_iter().filter(|r| r.w > 1 && r.h > 1).collect();
    usable.sort_by_key(|r| (r.x, r.y, r.w, r.h));
    usable.dedup();
    // OS primary display becomes Monitor 1 (GNOME / Windows Settings numbering).
    with_primary_monitor_first(usable, query_os_primary_rect())
}

/// Move `primary` to index 0; remaining monitors keep their relative order.
/// Used so Sqyre slot 1 matches the OS "primary" / Monitor 1 display.
pub(crate) fn with_primary_monitor_first(
    mut rects: Vec<sqyre_ports::DesktopRect>,
    primary: Option<sqyre_ports::DesktopRect>,
) -> Vec<sqyre_ports::DesktopRect> {
    if rects.len() < 2 {
        return rects;
    }
    let Some(primary) = primary else {
        return rects;
    };
    let idx = rects.iter().position(|r| *r == primary).or_else(|| {
        rects
            .iter()
            .enumerate()
            .filter(|(_, r)| r.w == primary.w && r.h == primary.h)
            .min_by_key(|(_, r)| r.x.abs_diff(primary.x) as u64 + r.y.abs_diff(primary.y) as u64)
            .map(|(i, _)| i)
    });
    if let Some(i) = idx {
        if i != 0 {
            let p = rects.remove(i);
            rects.insert(0, p);
        }
    }
    rects
}

fn query_os_primary_rect() -> Option<sqyre_ports::DesktopRect> {
    #[cfg(target_os = "linux")]
    {
        crate::linux::x11::capture::query_x11_primary_rect()
    }
    #[cfg(target_os = "windows")]
    {
        crate::win::capture::query_windows_primary_rect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

/// Live ScreenCast/X11 capturer rects. On Linux, prefer Xinerama/RandR when it
/// reports **more** outputs than the portal (partial ScreenCast streams must not
/// shrink the logical slot map and reseed General).
pub fn preferred_monitor_rects() -> Vec<sqyre_ports::DesktopRect> {
    let capture = shared_capturer_nonblocking()
        .ok()
        .and_then(|c| c.monitor_rects_ref().ok())
        .map(usable_desktop_rects)
        .unwrap_or_default();
    #[cfg(target_os = "linux")]
    let x11 = usable_desktop_rects(physical_monitor_rects());
    #[cfg(not(target_os = "linux"))]
    let x11: Vec<sqyre_ports::DesktopRect> = Vec::new();
    // Prefer the richer layout. Incomplete portal (1 of N streams) must not win.
    let use_x11 = x11.len() > capture.len();
    if use_x11 {
        x11
    } else if !capture.is_empty() {
        capture
    } else {
        x11
    }
}

/// Sorted 1-based monitors from [`preferred_monitor_rects`].
pub fn monitor_slots() -> Vec<sqyre_ports::Monitor> {
    crate::ports::monitors_from_rects(preferred_monitor_rects())
}

/// True when opening [`shared_capturer`] may block on a portal ScreenCast permission dialog.
#[cfg(target_os = "linux")]
pub fn shared_capturer_open_may_block() -> bool {
    linux::LinuxSessionInfo::detect().shared_capturer_open_may_block()
}

#[cfg(not(target_os = "linux"))]
pub fn shared_capturer_open_may_block() -> bool {
    false
}

/// ScreenCast Start succeeded, a restore token is stored, or the live capturer is open.
pub fn portal_screencast_granted() -> bool {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        if linux::wayland::portal_screencast_granted() {
            return true;
        }
    }
    matches!(shared_capturer_if_ready(), Some(Ok(_)))
}

/// Remote Desktop pointer/keyboard granted on the live combined portal session.
pub fn portal_remote_desktop_granted() -> bool {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        linux::wayland::portal_remote_desktop_granted()
    }
    #[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
    {
        false
    }
}

/// Keep the screen coming between captures (`true`), or let capture rest until
/// something asks for a frame again (`false`).
///
/// Only a Wayland portal session records between captures at all; on Android
/// the end of a hold lets go of the last frame.
#[cfg_attr(
    not(any(
        all(target_os = "linux", feature = "portal-capture"),
        target_os = "android"
    )),
    expect(unused_variables, reason = "these captures record nothing in between")
)]
pub fn set_capture_held(held: bool) {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    linux::wayland::set_capture_held(held);
    #[cfg(target_os = "android")]
    if let (false, Some(Ok(cap))) = (held, shared_capturer_if_ready()) {
        cap.release_cpu_frame_cache();
    }
}

/// EIS input backend is connected (Wayland combined portal session).
pub fn portal_input_ready() -> bool {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        linux::wayland::portal_input_ready()
    }
    #[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
    {
        false
    }
}

/// Block until Wayland EIS is ready, the handshake fails, or the wait budget is spent.
#[cfg(all(target_os = "linux", feature = "portal-capture"))]
pub fn portal_input_wait() -> Result<(), crate::AutomationError> {
    linux::wayland::portal_input_wait()
}

#[cfg(all(target_os = "linux", feature = "portal-capture"))]
pub use linux::wayland::{
    portal_cursor_position, portal_input_click, portal_input_key, portal_input_last_pos,
    portal_input_move, portal_input_scroll,
};

/// Compositor pointer from ScreenCast cursor metadata (Wayland). `None` on other
/// targets, without portal-capture, or before the first metadata sample.
#[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
pub fn portal_cursor_position() -> Option<(i32, i32)> {
    None
}

/// Absolute desktop cursor in physical pixels (portal → X11 capturer → Win32).
pub fn desktop_cursor_position() -> Option<(i32, i32)> {
    if let Some(pos) = portal_cursor_position() {
        return Some(pos);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(Ok(cap)) = shared_capturer_if_ready() {
            if let Ok(pos) = cap.pointer_position() {
                return Some(pos);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid out-param for GetCursorPos.
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            return Some((pt.x, pt.y));
        }
    }
    None
}

/// Show the portal ScreenCast picker again (Wayland). No-op on other targets.
pub fn request_portal_screencast_picker() {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        linux::wayland::request_portal_screencast_picker();
    }
}

/// Drop the live portal session and forget persisted ScreenCast / Remote Desktop grants.
///
/// No-op on targets without portal capture. Does not reopen the picker.
pub fn revoke_portal_grants() {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        linux::wayland::revoke_portal_grants();
    }
}

/// After unmapping Sqyre's main window, wait for a fresh portal frame so captures
/// exclude the hidden surface (GPU Screen Recorder destroys its overlay before portal capture).
#[cfg(all(target_os = "linux", feature = "portal-capture"))]
pub fn nudge_portal_capture_after_ui_hide() {
    let Some(cap) = shared_capturer_if_ready() else {
        return;
    };
    if let Ok(cap) = cap {
        if let Ok(bounds) = cap.virtual_bounds_ref() {
            let _ = cap.capture_rect_fresh_ref(bounds);
        }
    }
}

#[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
pub fn nudge_portal_capture_after_ui_hide() {}

/// [`shared_capturer`] unless that would wait on a portal picker from this thread.
///
/// Use from the UI thread. The deferred Linux probe (or a worker) should call
/// [`shared_capturer`] to start the open. When the live capturer's PipeWire
/// stream has ended, a background reopen is queued once and callers see
/// [`NotReady::AwaitingFirstFrame`] until it lands.
pub fn shared_capturer_nonblocking() -> Result<std::sync::Arc<OsCapturer>, CaptureError> {
    if shared_capturer_open_may_block() {
        match shared_capturer_if_ready() {
            Some(Ok(c)) if c.is_dead() => {
                kick_portal_reopen();
                Err(NotReady::AwaitingFirstFrame.into())
            }
            Some(r) => r,
            None if shared_capturer_is_opening() || portal_screencast_granted() => {
                Err(NotReady::AwaitingFirstFrame.into())
            }
            None => Err(NotReady::AwaitingPortalPermission.into()),
        }
    } else {
        shared_capturer()
    }
}

#[cfg(target_os = "linux")]
static PORTAL_REOPEN_QUEUED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// One background `shared_capturer()` call to reopen a dead portal session
/// (queued from nonblocking UI paths; `shared_capturer` itself drops the dead
/// cached capturer before opening). After a failed reopen the slot holds the
/// open error instead, so this cannot requeue forever.
#[cfg(target_os = "linux")]
fn kick_portal_reopen() {
    use std::sync::atomic::Ordering;
    if PORTAL_REOPEN_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("sqyre-portal-reopen".into())
        .spawn(|| {
            let _ = shared_capturer();
            PORTAL_REOPEN_QUEUED.store(false, Ordering::SeqCst);
        });
}

#[cfg(not(target_os = "linux"))]
fn kick_portal_reopen() {}

/// Primary monitor DPI scale factor (`dpi / 96`).
/// Returns `None` when no display is available (headless / CI).
pub fn main_monitor_scale() -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        linux::x11::capture::primary_monitor_scale()
    }
    #[cfg(target_os = "windows")]
    {
        win::capture::primary_monitor_scale()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Some(1.0)
    }
}

/// Make the process Per-Monitor DPI aware V2 (Windows). No-op elsewhere.
/// Call before creating windows / capture so GDI, metrics, and input agree on physical pixels.
pub fn enable_per_monitor_dpi_v2() {
    #[cfg(target_os = "windows")]
    {
        win::capture::enable_per_monitor_dpi_v2();
    }
}

/// Let a windowed (no console) Windows build print to the terminal it was
/// started from. No-op elsewhere, and when there is no such terminal.
///
/// Only for a process about to print and exit: closing a terminal ends
/// every process attached to it.
pub fn attach_parent_console() {
    #[cfg(target_os = "windows")]
    {
        win::console::attach_parent_console();
    }
}

/// Open top-level windows with stable executable path and title.
#[cfg(target_os = "linux")]
pub fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    linux::wayland::list_open_windows()
}

#[cfg(target_os = "windows")]
pub fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    win::focus::list_open_windows()
}

#[cfg(target_os = "android")]
pub fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    android::list_open_windows()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    Err(CaptureError::UnsupportedPlatform)
}

/// Currently focused top-level window, if any.
#[cfg(target_os = "linux")]
pub fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    linux::wayland::get_active_window()
}

#[cfg(target_os = "windows")]
pub fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    win::focus::get_active_window()
}

#[cfg(target_os = "android")]
pub fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    android::get_active_window()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
pub fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    Err(CaptureError::UnsupportedPlatform)
}

/// Stable WM title used by floating macro-overlay viewports.
#[cfg(target_os = "linux")]
pub use linux::x11::focus::{set_wm_class, OVERLAY_TIP_WM_TITLE, OVERLAY_WM_TITLE};

#[cfg(not(target_os = "linux"))]
pub const OVERLAY_WM_TITLE: &str = "sqyre-overlay";

#[cfg(not(target_os = "linux"))]
pub const OVERLAY_TIP_WM_TITLE: &str = "sqyre-overlay-tip";

/// Match by full executable path, or by basename when either side is a bare name.
pub fn window_matches_process(win: &WindowInfo, process_path: &str) -> bool {
    let want = process_path.trim();
    if want.is_empty() {
        return true;
    }
    let want_base = std::path::Path::new(want)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| want.to_lowercase());
    let got = win.process_path.trim();
    if got.is_empty() {
        let name = win.process_name.trim();
        if !name.is_empty()
            && (name.eq_ignore_ascii_case(want)
                || name.eq_ignore_ascii_case(&want_base)
                || wine_preloader_names_equivalent(name, &want_base))
        {
            return true;
        }
        // Flatpak often cannot resolve `/proc` for other sandboxes; the picker may
        // have stored the window title or WM_CLASS as the process key.
        return win.title.trim().eq_ignore_ascii_case(want);
    }
    if got.eq_ignore_ascii_case(want) {
        return true;
    }
    let got_base = std::path::Path::new(got)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| got.to_lowercase());
    if !want_base.is_empty() && want_base == got_base {
        return true;
    }
    // Proton/Wine: active window may report `wine-preloader` while the catalog was
    // bound against `wine64-preloader` (or the reverse) under the same tree.
    if wine_preloader_names_equivalent(&want_base, &got_base) {
        return true;
    }
    // Binding may be a window title used when OS path was unavailable.
    win.title.trim().eq_ignore_ascii_case(want)
}

/// `wine-preloader` and `wine64-preloader` are interchangeable for focus matching.
fn wine_preloader_names_equivalent(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> Option<&'static str> {
        match s.trim().to_lowercase().as_str() {
            "wine-preloader" | "wine64-preloader" => Some("wine-preloader"),
            _ => None,
        }
    }
    match (norm(a), norm(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// Stub focuser when OS window activation is not implemented.
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
#[derive(Debug, Default, Clone, Copy)]
pub struct OsWindowFocuser;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
impl crate::WindowFocuser for OsWindowFocuser {
    fn focus(
        &self,
        _process_path: &str,
        _window_title: &str,
    ) -> Result<(), crate::AutomationError> {
        Err(crate::AutomationError::Unsupported("focus window"))
    }
}

#[cfg(test)]
mod tests {
    use crate::window;
    use sqyre_ports::DesktopRect;

    #[test]
    fn holding_capture_without_a_session_does_nothing() {
        // No portal session in unit tests: a run must not open one by holding.
        crate::set_capture_held(true);
        crate::set_capture_held(false);
        assert!(crate::shared_capturer_if_ready().is_none());
    }

    #[test]
    fn with_primary_monitor_first_moves_primary_to_slot_one() {
        let left = DesktopRect {
            x: 0,
            y: 128,
            w: 1920,
            h: 1080,
        };
        let primary = DesktopRect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        };
        // L→R sorted input (left first), primary is the right display.
        let ordered = super::with_primary_monitor_first(vec![left, primary], Some(primary));
        assert_eq!(ordered, vec![primary, left]);
    }

    #[test]
    fn with_primary_monitor_first_noop_without_primary() {
        let a = DesktopRect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        let b = DesktopRect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        };
        let ordered = super::with_primary_monitor_first(vec![a, b], None);
        assert_eq!(ordered, vec![a, b]);
    }

    #[test]
    fn with_primary_monitor_first_matches_by_size_near_origin() {
        let left = DesktopRect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        let right = DesktopRect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        };
        // Primary rect slightly off (timing/hotplug) but same size as right.
        let primary_approx = DesktopRect {
            x: 1921,
            y: 1,
            w: 2560,
            h: 1440,
        };
        let ordered = super::with_primary_monitor_first(vec![left, right], Some(primary_approx));
        assert_eq!(ordered[0], right);
        assert_eq!(ordered[1], left);
    }

    #[test]
    fn window_info_label() {
        let w = window("Notes", "gedit", "/usr/bin/gedit");
        assert_eq!(w.label(), "Notes  (gedit — /usr/bin/gedit)");
        assert_eq!(window("  ", "x", "").label(), "(untitled)  (x)");
    }

    #[test]
    fn window_matches_process_path() {
        let w = window(
            "Demo Game — Lobby",
            "demo-game",
            "/opt/demo-game/bin/DemoGame",
        );
        assert!(super::window_matches_process(
            &w,
            "/opt/demo-game/bin/DemoGame"
        ));
        assert!(super::window_matches_process(&w, "DemoGame"));
        assert!(super::window_matches_process(&w, "/elsewhere/DemoGame"));
        assert!(!super::window_matches_process(&w, "/opt/other/OtherApp"));
        assert!(super::window_matches_process(&w, ""));
        let unnamed = window("Firefox", "firefox", "");
        assert!(super::window_matches_process(&unnamed, "/usr/bin/firefox"));
        assert!(super::window_matches_process(&unnamed, "firefox"));
        assert!(!super::window_matches_process(&unnamed, "chrome"));
        // Title used as Flatpak fallback key when /proc identity is unavailable.
        assert!(super::window_matches_process(&unnamed, "Firefox"));
        let title_key = window("Mistfall Hunter", "mistfall", "Mistfall Hunter");
        assert!(super::window_matches_process(&title_key, "Mistfall Hunter"));
    }

    #[test]
    fn window_matches_proton_wine_preloader_aliases() {
        let w = window("Mistfall Hunter", "GameThread", "/var/home/chris/.local/share/Steam/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-unix/wine-preloader");
        let catalog = "/var/home/chris/.local/share/Steam/steamapps/common/Proton - Experimental/files/lib/wine/x86_64-unix/wine64-preloader";
        assert!(super::window_matches_process(&w, catalog));
    }
}
