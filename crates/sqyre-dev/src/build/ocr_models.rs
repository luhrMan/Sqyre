//! `make ocr-models`: the ocrs detection and recognition models, which
//! `sqyre-vision` embeds. They are not committed.

use std::path::Path;

use super::fetch::Pinned;
use super::BuildError;

const MODELS: [(&str, Pinned); 2] = [
    (
        "text-detection.onnx",
        Pinned {
            url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
            sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
        },
    ),
    (
        "text-recognition.onnx",
        Pinned {
            url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
            sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
        },
    ),
];

/// Downloads the models that are missing or out of date.
pub(crate) fn ensure(root: &Path) -> Result<(), BuildError> {
    for (name, model) in &MODELS {
        model.ensure(&root.join("assets/ocr-models").join(name))?;
    }
    Ok(())
}
