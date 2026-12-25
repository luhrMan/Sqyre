//! Marks where no platform backend draws them.

use crate::CaptureError;

pub struct OsMarkSurface;

impl OsMarkSurface {
    pub fn open(_count: usize) -> Result<Self, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }
}
