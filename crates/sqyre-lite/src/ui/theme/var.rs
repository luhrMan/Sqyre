//! Shared numeric variables for theme `mod` + `brand` (no magic numbers).
//!
//! Color-channel indices + counts + opacity bytes used by both color-token
//! math (`mod`) and SVG rasterization/unpremultiply (`brand`).

/// Number of RGB channels.
pub(crate) const RGB_CHANNELS: usize = 3;
/// Number of RGBA channels (bytes per pixel).
pub(crate) const RGBA_CHANNELS: usize = 4;

/// Index of the red channel.
pub(crate) const RGBA_R: usize = 0;
/// Index of the green channel.
pub(crate) const RGBA_G: usize = 1;
/// Index of the blue channel.
pub(crate) const RGBA_B: usize = 2;
/// Index of the alpha channel.
pub(crate) const RGBA_A: usize = 3;

/// Opaque alpha byte (`u8` max; also `0xff` packed RGBA alpha).
pub(crate) const ALPHA_OPAQUE: u8 = u8::MAX;
