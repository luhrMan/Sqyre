//! ocrs-backed OCR engine.
//!
//! Its detection and recognition models are not part of Sqyre: they are
//! files the user installs (`settings-preferences.md`, Optional downloads).

use crate::ocr_boxes::{text_from_ocr_boxes, OcrRecognition, OcrWordBox};
use crate::VisionError;
use ocrs::{ImageSource, OcrEngineParams, TextItem};
use rten::Model;
use sqyre_match::ImageBuf;
use std::path::Path;

const DETECTION_FILE: &str = "text-detection.onnx";
const RECOGNITION_FILE: &str = "text-recognition.onnx";
/// The files the models are read from.
pub const MODEL_FILES: [&str; 2] = [DETECTION_FILE, RECOGNITION_FILE];

fn recognize_with(engine: &ocrs::OcrEngine, img: &ImageBuf) -> Result<OcrRecognition, VisionError> {
    let src = ImageSource::from_bytes(img.data(), (img.width() as u32, img.height() as u32))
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
    /// Whether `dir` holds the models.
    pub fn is_in(dir: &Path) -> bool {
        MODEL_FILES.iter().all(|name| dir.join(name).is_file())
    }

    /// Load the models in `dir`.
    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self, VisionError> {
        let dir = dir.as_ref();
        let load = |name| Model::load_file(dir.join(name));
        let loaded = load(DETECTION_FILE).and_then(|d| Ok((d, load(RECOGNITION_FILE)?)));
        Self::from_models(loaded.map_err(|source| VisionError::OcrLoadDir {
            path: dir.to_path_buf(),
            source,
        })?)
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

    pub fn recognize(&self, img: &ImageBuf) -> Result<OcrRecognition, VisionError> {
        recognize_with(&self.engine, img)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The models `make ocr-models` fetched.
    const MODELS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/ocr-models");

    #[test]
    fn recognize_rejects_bad_input() {
        let bad = ImageBuf::from_raw(0, 2, 1, Vec::new());
        let engine = OcrsEngine::from_dir(MODELS).expect("engine");
        let err = engine.recognize(&bad).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("OCR input"), "{msg}");
    }

    #[test]
    fn recognize_blank_image() {
        let img = ImageBuf::new(16, 16, 3, 255);
        let engine = OcrsEngine::from_dir(MODELS).expect("engine");
        assert!(engine.recognize(&img).is_ok());
    }

    #[test]
    fn a_folder_without_the_models_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!OcrsEngine::is_in(dir.path()));
        let err = OcrsEngine::from_dir(dir.path()).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("OCR load"), "{msg}");
        assert!(msg.contains(&dir.path().display().to_string()), "{msg}");
    }
}
