//! Failures loading icons, preparing OCR, or running the text engine.

use sqyre_match::MatchError;
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;

/// Why a vision step could not run.
#[derive(Debug, Error)]
pub enum VisionError {
    /// The icon or mask file is missing.
    #[error("stat {}: missing", path.display())]
    Missing { path: PathBuf },
    /// The file could not be read.
    #[error("load {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The file is not a readable image.
    #[error("load {}", path.display())]
    Decode {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
    /// Blurring a loaded icon failed.
    #[error("blur {}", path.display())]
    Blur {
        path: PathBuf,
        #[source]
        source: MatchError,
    },
    /// Preparing a template for matching failed.
    #[error("prepare template {}", path.display())]
    Prepare {
        path: PathBuf,
        #[source]
        source: MatchError,
    },
    /// OCR was given an empty image.
    #[error("empty OCR image")]
    EmptyOcr,
    /// OCR was given a channel count it cannot read.
    #[error("unsupported OCR channels {channels}")]
    UnsupportedChannels { channels: usize },
    /// OCR blur failed.
    #[error("OCR blur")]
    OcrBlur {
        #[source]
        source: MatchError,
    },
    /// Preprocessing produced an empty image.
    #[error("preprocessing produced empty image")]
    EmptyPreprocess,
    /// The OCR resize scale is not positive.
    #[error("invalid resize scale")]
    InvalidResizeScale,
    /// The OCR engine rejected the image bytes.
    #[error("OCR input")]
    OcrInput {
        #[source]
        source: ocrs::ImageSourceError,
    },
    /// The OCR engine failed while preparing, detecting, or reading.
    #[error("OCR {op}")]
    OcrEngine {
        op: &'static str,
        #[source]
        source: ocrs::OcrError,
    },
    /// The OCR models could not be loaded from a directory.
    #[error("OCR load {}", path.display())]
    OcrLoadDir {
        path: PathBuf,
        #[source]
        source: rten::LoadError,
    },
    /// The embedded OCR models could not be loaded.
    #[error("OCR load")]
    OcrLoad {
        #[source]
        source: rten::LoadError,
    },
    /// The OCR engine could not start.
    #[error("OCR init")]
    OcrInit {
        #[source]
        source: ocrs::OcrError,
    },
    /// The shared engine failed once and keeps that failure.
    #[error(transparent)]
    Cached(Arc<VisionError>),
}
