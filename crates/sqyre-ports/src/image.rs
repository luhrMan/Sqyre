//! Captured pixels: packed RGB images and the frame they came from.

use crate::DesktopRect;
use std::sync::Arc;
use thiserror::Error;

/// A packed RGB image (three bytes a pixel, rows top to bottom, no alpha).
///
/// The pixels are shared: a clone is cheap, and an image never changes once
/// built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBuf {
    width: u32,
    height: u32,
    rgb: Arc<[u8]>,
}

/// Which pixels an image has: equal for images that share theirs, not for
/// merely equal ones. It holds while one of them is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PixelsId {
    address: usize,
    width: u32,
    height: u32,
}

/// Bytes that are not `width * height` RGB pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{len} bytes are not a {width}x{height} RGB image")]
pub struct ImageSizeError {
    pub width: u32,
    pub height: u32,
    pub len: usize,
}

impl ImageBuf {
    /// `rgb` as a `width` × `height` image.
    pub fn new(width: u32, height: u32, rgb: impl Into<Arc<[u8]>>) -> Result<Self, ImageSizeError> {
        let rgb = rgb.into();
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(3));
        if expected != Some(rgb.len()) {
            return Err(ImageSizeError {
                width,
                height,
                len: rgb.len(),
            });
        }
        Ok(Self { width, height, rgb })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels, three bytes each.
    pub fn rgb(&self) -> &[u8] {
        &self.rgb
    }

    /// Which pixels these are.
    pub fn pixels_id(&self) -> PixelsId {
        PixelsId {
            address: self.rgb.as_ptr().addr(),
            width: self.width,
            height: self.height,
        }
    }

    /// Whether another image has these same pixels, not merely equal ones.
    pub fn is_shared(&self) -> bool {
        Arc::strong_count(&self.rgb) > 1
    }

    /// The pixels inside `rect` (in this image's pixels), clipped to the
    /// image; `None` when nothing of it lies inside.
    pub fn crop(&self, rect: DesktopRect) -> Option<ImageBuf> {
        let clip = |start: i32, len: i32, max: u32| {
            let a = start.max(0) as i64;
            let b = (i64::from(start) + i64::from(len)).min(i64::from(max));
            (b > a).then_some((a as usize, (b - a) as usize))
        };
        let (x, w) = clip(rect.x, rect.w, self.width)?;
        let (y, h) = clip(rect.y, rect.h, self.height)?;
        let stride = self.width as usize * 3;
        let mut rgb = Vec::with_capacity(w * h * 3);
        for row in y..y + h {
            let at = row * stride + x * 3;
            rgb.extend_from_slice(&self.rgb[at..at + w * 3]);
        }
        Some(Self {
            width: w as u32,
            height: h as u32,
            rgb: rgb.into(),
        })
    }

    /// This image with `fill` everywhere but inside `rects` (in its pixels).
    pub fn only(&self, rects: &[DesktopRect], fill: [u8; 3]) -> ImageBuf {
        let mut rgb = fill.repeat(self.width as usize * self.height as usize);
        let edge = |at: i32, max: u32| usize::try_from(at).unwrap_or(0).min(max as usize);
        let stride = self.width as usize * 3;
        for rect in rects {
            let left = edge(rect.x, self.width) * 3;
            let right = edge(rect.x.saturating_add(rect.w), self.width) * 3;
            let bottom = edge(rect.y.saturating_add(rect.h), self.height);
            for row in edge(rect.y, self.height)..bottom {
                let kept = row * stride + left..row * stride + right.max(left);
                rgb[kept.clone()].copy_from_slice(&self.rgb[kept]);
            }
        }
        Self {
            rgb: rgb.into(),
            ..*self
        }
    }

    /// The pixel at `(x, y)`; `None` outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y as usize * self.width as usize + x as usize) * 3;
        let px = self.rgb.get(at..at + 3)?;
        Some([px[0], px[1], px[2]])
    }
}

/// Which frame pixels came from. Two captures of one rectangle with the same
/// token hold the same pixels, so a result found in one holds for the other.
/// A backend that cannot tell gives each capture its own token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameToken(u64);

impl FrameToken {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// How new a capture's frame must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// The latest frame the backend holds, possibly one it already gave out.
    Latest,
    /// A frame newer than the last one given out: input may have changed
    /// the screen, or a wait is looking again.
    Fresh,
}

/// Pixels of one rectangle of the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub image: ImageBuf,
    /// Where the pixels lie, after clamping to the desktop.
    pub rect: DesktopRect,
    pub frame: FrameToken,
}

#[cfg(test)]
mod tests;
