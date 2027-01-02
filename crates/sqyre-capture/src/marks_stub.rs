//! Marks where no platform backend draws them.

use crate::CaptureError;
use sqyre_domain::Rgb;
use sqyre_ports::outline_geometry::MarkFill;

pub struct OsMarkSurface;

impl OsMarkSurface {
    pub fn open(_count: usize, _fill: MarkFill, _color: Rgb) -> Result<Self, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }
}
