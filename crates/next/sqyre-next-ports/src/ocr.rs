//! Text recognition over captured pixels.

use crate::{BackendCause, DesktopRect, ImageBuf};
use thiserror::Error;

/// How a region is prepared before recognition: the OCR action's own
/// choices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OcrPrepare {
    pub grayscale: bool,
    /// Blur radius; 0 for none.
    pub blur: u32,
    /// Threshold below which a pixel turns black; 0 for none.
    pub min_threshold: u8,
    /// Pick the threshold from the image (Otsu) instead.
    pub threshold_otsu: bool,
    pub threshold_invert: bool,
    /// Scale applied before recognition; 1 for none.
    pub resize: f64,
}

/// One region to read.
#[derive(Debug, Clone, Copy)]
pub struct OcrInput<'a> {
    pub region: &'a ImageBuf,
    pub prepare: OcrPrepare,
}

/// One recognized word and where it lies, in the region's pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrWord {
    pub text: String,
    pub rect: DesktopRect,
}

/// One preparation step's image, kept for the run log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrStep {
    /// What the step did ("grayscale", "blur", ...).
    pub label: &'static str,
    pub image: ImageBuf,
}

/// What recognition read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrOutput {
    /// The words in reading order.
    pub words: Vec<OcrWord>,
    /// The images each preparation step made, when asked for.
    pub steps: Vec<OcrStep>,
}

impl OcrOutput {
    /// The page's text: its words, space-separated.
    pub fn text(&self) -> String {
        self.words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Why recognition could not run. Reading no text is not an error.
#[derive(Debug, Clone, Error)]
pub enum OcrError {
    /// The OCR models are not in this build.
    #[error("text recognition is not available: its models are missing")]
    ModelsMissing,
    /// The engine failed; `op` names the step.
    #[error("text recognition failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Reads text from captured regions.
pub trait Ocr: Send + Sync {
    /// `keep_steps` keeps each preparation step's image for the run log.
    fn recognize(&self, input: &OcrInput<'_>, keep_steps: bool) -> Result<OcrOutput, OcrError>;
}

#[cfg(test)]
mod tests;
