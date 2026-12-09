//! Native-runtime services backed by OS capture and vision: the shared run
//! capturer, the capture half of the `sqyre-ui` host, template/OCR matching,
//! and the Find Pixel sampler.

pub(crate) mod capture;
pub(crate) mod host;
pub(crate) mod match_engine;
pub(crate) mod pixel_color;
