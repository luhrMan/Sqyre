//! ocrs-backed OCR engine.
//!
//! The detection + recognition models are embedded into the binary at compile
//! time (`include_bytes!` from `assets/ocr-models/` — fetch with
//! `make ocr-models`). `SQYRE_OCR_MODELS=<dir>` overrides with a directory of
//! model files, for testing different weights without a rebuild.

use crate::ocr_boxes::{text_from_ocr_boxes, OcrRecognition, OcrWordBox};
use crate::VisionError;
use ocrs::{ImageSource, OcrEngineParams, TextItem};
use rten::Model;
use sqyre_match::ImageBuf;
use std::path::Path;
use std::sync::{Arc, OnceLock};

const DETECTION_FILE: &str = "text-detection.onnx";
const RECOGNITION_FILE: &str = "text-recognition.onnx";

static DETECTION_MODEL: &[u8] = include_bytes!(concat!(
    env!("SQYRE_WORKSPACE_ROOT"),
    "/assets/ocr-models/text-detection.onnx"
));
static RECOGNITION_MODEL: &[u8] = include_bytes!(concat!(
    env!("SQYRE_WORKSPACE_ROOT"),
    "/assets/ocr-models/text-recognition.onnx"
));

fn recognize_with(engine: &ocrs::OcrEngine, img: &ImageBuf) -> Result<OcrRecognition, VisionError> {
    let src = ImageSource::from_bytes(&img.data, (img.width as u32, img.height as u32))
        .map_err(|source| VisionError::OcrInput { source })?;
    let input = engine
        .prepare_input(src)
        .map_err(|source| VisionError::OcrEngine {
            op: "prepare",
            source,
        })?;
    let word_rects = engine
        .detect_words(&input)
        .map_err(|source| VisionError::OcrEngine {
            op: "detect",
            source,
        })?;
    let line_rects = engine.find_text_lines(&input, &word_rects);
    let lines = engine
        .recognize_text(&input, &line_rects)
        .map_err(|source| VisionError::OcrEngine {
            op: "recognize",
            source,
        })?;

    let mut words = Vec::new();
    let mut line_texts = Vec::new();
    for line in lines.iter().flatten() {
        line_texts.push(line.to_string());
        for word in line.words() {
            let rect = word.bounding_rect();
            words.push(OcrWordBox {
                word: word.to_string(),
                left: rect.left(),
                top: rect.top(),
                right: rect.right(),
                bottom: rect.bottom(),
            });
        }
    }
    let mut text = text_from_ocr_boxes(&words);
    if text.is_empty() {
        text = line_texts.join("\n");
    }
    Ok(OcrRecognition { text, words })
}

/// Run ocrs on a preprocessed `ImageBuf` (1, 3 or 4 channel).
///
/// Prefer [`OcrsEngine::recognize`] — this constructs a fresh engine each call.
#[cfg(test)]
fn recognize_embedded(img: &ImageBuf) -> Result<OcrRecognition, VisionError> {
    let engine = OcrsEngine::new()?;
    recognize_with(&engine.engine, img)
}

/// OCR engine that reuses loaded ocrs models across calls.
///
/// `ocrs::OcrEngine` is `Send + Sync` and parallelizes internally (rayon), so
/// no outer lock is needed.
pub struct OcrsEngine {
    engine: ocrs::OcrEngine,
}

impl std::fmt::Debug for OcrsEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OcrsEngine").finish_non_exhaustive()
    }
}

impl OcrsEngine {
    /// Load the embedded detection + recognition models.
    pub fn new() -> Result<Self, VisionError> {
        let loaded = (|| {
            Ok((
                Model::load_static_slice(DETECTION_MODEL)?,
                Model::load_static_slice(RECOGNITION_MODEL)?,
            ))
        })()
        .map_err(|source| VisionError::OcrLoad { source })?;
        Self::from_models(loaded)
    }

    /// Load models from a directory containing `text-detection.onnx` and
    /// `text-recognition.onnx` (`SQYRE_OCR_MODELS` override).
    fn from_dir(dir: impl AsRef<Path>) -> Result<Self, VisionError> {
        let dir = dir.as_ref().to_path_buf();
        let loaded = (|| {
            Ok((
                Model::load_file(dir.join(DETECTION_FILE))?,
                Model::load_file(dir.join(RECOGNITION_FILE))?,
            ))
        })()
        .map_err(|source| VisionError::OcrLoadDir {
            path: dir.clone(),
            source,
        })?;
        Self::from_models(loaded)
    }

    fn from_models(models: (Model, Model)) -> Result<Self, VisionError> {
        let (detection, recognition) = models;
        let engine = ocrs::OcrEngine::new(OcrEngineParams {
            detection_model: Some(detection),
            recognition_model: Some(recognition),
            ..Default::default()
        })
        .map_err(|source| VisionError::OcrInit { source })?;
        Ok(Self { engine })
    }

    /// Embedded models, or the `SQYRE_OCR_MODELS` directory when set. The
    /// override is authoritative — a missing or incomplete dir is an error,
    /// not a silent fallback to the embedded pair.
    pub fn from_env_or_system() -> Result<Self, VisionError> {
        Self::from_override_dir(
            std::env::var("SQYRE_OCR_MODELS")
                .ok()
                .filter(|d| !d.trim().is_empty())
                .as_deref()
                .map(Path::new),
        )
    }

    /// `Some(dir)` loads from `dir` (errors are authoritative); `None` uses
    /// the embedded models.
    fn from_override_dir(dir: Option<&Path>) -> Result<Self, VisionError> {
        match dir {
            Some(dir) => Self::from_dir(dir),
            None => Self::new(),
        }
    }

    pub fn recognize(&self, img: &ImageBuf) -> Result<OcrRecognition, VisionError> {
        recognize_with(&self.engine, img)
    }
}

/// Process-wide OCR engine (cloned via [`Arc`]).
static SHARED_OCR: OnceLock<Result<Arc<OcrsEngine>, std::sync::Arc<VisionError>>> = OnceLock::new();

/// Shared [`OcrsEngine`], initialized once and reused by the startup probe and macro
/// runs so models aren't reloaded on every run.
pub fn shared_ocrs() -> Result<Arc<OcrsEngine>, std::sync::Arc<VisionError>> {
    match SHARED_OCR.get_or_init(|| {
        OcrsEngine::from_env_or_system()
            .map(Arc::new)
            .map_err(std::sync::Arc::new)
    }) {
        Ok(engine) => Ok(Arc::clone(engine)),
        Err(e) => Err(std::sync::Arc::clone(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognize_rejects_bad_input() {
        let bad = ImageBuf {
            width: 0,
            height: 2,
            channels: 1,
            data: Vec::new(),
        };
        let engine = OcrsEngine::new().expect("engine");
        let err = engine.recognize(&bad).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("OCR input"), "{msg}");
    }

    #[test]
    fn recognize_blank_image() {
        let img = ImageBuf::new(16, 16, 3, 255);
        assert!(recognize_embedded(&img).is_ok());
    }

    #[test]
    fn from_dir_missing_models_errors() {
        let err = OcrsEngine::from_dir("/tmp/sqyre-missing-ocr-models-xyz").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("OCR load"), "{msg}");
    }

    #[test]
    fn override_dir_is_attempted_and_errors() {
        // A set SQYRE_OCR_MODELS is authoritative: an empty dir must be
        // attempted (and fail) rather than silently using the embedded pair.
        let dir = tempfile::tempdir().unwrap();
        let err = OcrsEngine::from_override_dir(Some(dir.path())).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("OCR load"), "{msg}");
        assert!(msg.contains(&dir.path().display().to_string()), "{msg}");
    }

    #[test]
    fn no_override_uses_embedded() {
        assert!(OcrsEngine::from_override_dir(None).is_ok());
    }
}
