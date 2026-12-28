//! Marks where no platform backend draws them.

use crate::CaptureError;
use sqyre_ports::outline_geometry::MarkFill;

pub struct OsMarkSurface;

impl OsMarkSurface {
    pub fn open(_count: usize, _fill: MarkFill) -> Result<Self, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }
}
