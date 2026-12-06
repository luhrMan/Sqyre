use image::RgbaImage;
use sqyre_ports::{CaptureError, DesktopRect, RgbCapture, ScreenCapturer};

/// Capturer that always fails — for headless CI / tests without display.
#[derive(Debug, Default)]
pub struct NullCapturer;

impl NullCapturer {
    pub fn open() -> Result<Self, CaptureError> {
        Err(CaptureError::Message("NullCapturer: no display".into()))
    }

    pub fn capture_rect_ref(&self, _rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::Message("NullCapturer: no display".into()))
    }

    /// Overlay visibility polls use this on every `OsCapturer`; stubs never capture.
    pub fn capture_rect_rgb_quiet_ref(
        &self,
        _rect: DesktopRect,
    ) -> Result<(RgbCapture, bool), CaptureError> {
        Err(CaptureError::Message("NullCapturer: no display".into()))
    }

    /// `open` always fails, so a dead-state reopen could never help — always false.
    pub fn is_dead(&self) -> bool {
        false
    }

    pub fn virtual_bounds_ref(&self) -> Result<DesktopRect, CaptureError> {
        Ok(DesktopRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        })
    }

    pub fn monitor_rects_ref(&self) -> Result<Vec<DesktopRect>, CaptureError> {
        Ok(vec![DesktopRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        }])
    }

    pub fn monitor_sizes_ref(&self) -> Result<Vec<(i32, i32)>, CaptureError> {
        Ok(self
            .monitor_rects_ref()?
            .into_iter()
            .map(|r| (r.w, r.h))
            .collect())
    }
}

impl ScreenCapturer for NullCapturer {
    fn capture_monitor(&mut self, _display_index: i32) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::Message("NullCapturer: no display".into()))
    }
    fn capture_rect(&mut self, _rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::Message("NullCapturer: no display".into()))
    }
    fn virtual_bounds(&mut self) -> Result<DesktopRect, CaptureError> {
        Ok(DesktopRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        })
    }
}
