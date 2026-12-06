//! Solid-colour [`ScreenCapturer`] test double shared by crates that take an
//! injected capturer.

use image::{Rgba, RgbaImage};

use crate::{CaptureError, DesktopRect, ScreenCapturer};

/// Tiny solid-color capturer for unit tests.
#[derive(Debug)]
pub struct SolidCapturer {
    pub color: Rgba<u8>,
    pub bounds: DesktopRect,
}

impl Default for SolidCapturer {
    fn default() -> Self {
        Self {
            color: Rgba([0, 0, 0, 255]),
            bounds: DesktopRect {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
        }
    }
}

impl ScreenCapturer for SolidCapturer {
    fn capture_monitor(&mut self, _display_index: i32) -> Result<RgbaImage, CaptureError> {
        self.capture_rect(self.bounds)
    }
    fn capture_rect(&mut self, rect: DesktopRect) -> Result<RgbaImage, CaptureError> {
        if rect.is_empty() {
            return Err(CaptureError::EmptyRect);
        }
        Ok(RgbaImage::from_pixel(
            rect.w as u32,
            rect.h as u32,
            self.color,
        ))
    }
    fn virtual_bounds(&mut self) -> Result<DesktopRect, CaptureError> {
        Ok(self.bounds)
    }
}
