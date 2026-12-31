//! Environment reads for this crate: the one place that reads the
//! environment (the clippy ban sends every other site here).

/// The directory to read the OCR models from (`SQYRE_OCR_MODELS`), when set.
#[expect(
    clippy::disallowed_methods,
    reason = "the crate env module is the one place that reads the environment"
)]
pub(crate) fn ocr_models_dir() -> Option<String> {
    std::env::var("SQYRE_OCR_MODELS")
        .ok()
        .filter(|dir| !dir.trim().is_empty())
}
