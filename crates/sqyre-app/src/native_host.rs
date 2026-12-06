//! The native [`Host`]: capture-backed window directory, preview frames, and
//! monitor layout for `sqyre-ui`, installed once at startup.

use std::sync::Arc;

use image::RgbaImage;
use sqyre_capture::{OsCapturer, OsMonitorLayout, OsWindowDirectory};
use sqyre_ports::{
    CaptureError, DesktopRect, MonitorLayout, PreviewCapturer, ScreenCapturer, WindowDirectory,
};
use sqyre_ui::host::Host;

/// Install [`NativeHost`] into `sqyre_ui::host`.
pub fn install() {
    sqyre_ui::host::install(Arc::new(NativeHost::default()));
}

#[derive(Default)]
struct NativeHost {
    windows: OsWindowDirectory,
    monitors: OsMonitorLayout,
    #[cfg(target_os = "android")]
    app_shot: crate::preview_app_shot::PreviewAppShot,
}

impl Host for NativeHost {
    fn windows(&self) -> &dyn WindowDirectory {
        &self.windows
    }

    fn open_previews(&self) -> Result<Arc<dyn PreviewCapturer>, CaptureError> {
        let capturer = sqyre_capture::shared_capturer_nonblocking()?;
        Ok(Arc::new(OsPreviews(capturer)))
    }

    fn monitors(&self) -> &dyn MonitorLayout {
        &self.monitors
    }

    fn monitor_rects(&self) -> Vec<DesktopRect> {
        let preferred = self.monitors.preferred_rects();
        if !preferred.is_empty() {
            return preferred;
        }
        let Ok(Some(mut capturer)) = crate::native_capture::try_open_shared_run() else {
            return Vec::new();
        };
        // Sizes only: place the primary at the virtual origin, others to the right.
        let origin = capturer.virtual_bounds().ok();
        if let Ok(sizes) = capturer.monitor_sizes() {
            let (ox, oy) = origin.map(|vb| (vb.x, vb.y)).unwrap_or((0, 0));
            let laid = layout_monitors_ltr(ox, oy, &sizes);
            if !laid.is_empty() {
                return laid;
            }
        }
        origin
            .filter(|vb| vb.w > 0 && vb.h > 0)
            .into_iter()
            .collect()
    }

    #[cfg(target_os = "android")]
    fn desktop_outlines(&self) -> bool {
        false
    }

    #[cfg(target_os = "android")]
    fn no_saved_screen_ui(&self) -> Option<&dyn sqyre_ui::host::NoSavedScreenUi> {
        Some(&self.app_shot)
    }
}

/// The shared run capturer as a preview frame source.
struct OsPreviews(Arc<OsCapturer>);

impl PreviewCapturer for OsPreviews {
    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        self.0.virtual_bounds_ref()
    }

    /// A live Android frame shows Sqyre itself, so previews crop the saved backdrop.
    #[cfg(target_os = "android")]
    fn capture_rect(&self, rect: DesktopRect, _fresh: bool) -> Result<RgbaImage, CaptureError> {
        self.0.capture_backdrop_rect_ref(rect)
    }

    #[cfg(not(target_os = "android"))]
    fn capture_rect(&self, rect: DesktopRect, fresh: bool) -> Result<RgbaImage, CaptureError> {
        if fresh {
            self.0.capture_rect_fresh_ref(rect)
        } else {
            self.0.capture_rect_ref(rect)
        }
    }

    fn is_dead(&self) -> bool {
        self.0.is_dead()
    }

    #[cfg(target_os = "android")]
    fn frame_generation(&self) -> u64 {
        sqyre_android::frames().backdrop_generation()
    }
}

/// Lay monitors of `sizes` left to right starting at `(ox, oy)`.
fn layout_monitors_ltr(ox: i32, oy: i32, sizes: &[(i32, i32)]) -> Vec<DesktopRect> {
    let mut x = ox;
    let mut out = Vec::new();
    for &(w, h) in sizes {
        if w <= 0 || h <= 0 {
            continue;
        }
        out.push(DesktopRect { x, y: oy, w, h });
        x = x.saturating_add(w);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitors_lay_out_left_to_right_skipping_empty() {
        let laid = layout_monitors_ltr(10, 5, &[(100, 50), (0, 20), (30, 40)]);
        assert_eq!(
            laid,
            vec![
                DesktopRect {
                    x: 10,
                    y: 5,
                    w: 100,
                    h: 50
                },
                DesktopRect {
                    x: 110,
                    y: 5,
                    w: 30,
                    h: 40
                },
            ]
        );
    }
}
