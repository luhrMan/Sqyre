//! Text recognition over this crate.

use super::{cause, match_image};
use crate::ocr_boxes::{
    find_target_occurrences, ocr_text_matches, text_from_ocr_boxes, OcrMatch, OcrWordBox,
};
use crate::ocr_engine::OcrsEngine;
use crate::ocr_preprocess::{preprocess_for_ocr, OcrPreprocessOptions, OcrPreprocessStage};
use parking_lot::Mutex;
use sqyre_match::ImageBuf as MatchImage;
use sqyre_ports::{
    DesktopRect, ImageBuf, Ocr, OcrError, OcrFinds, OcrInput, OcrOutput, OcrPrepare, OcrStep,
    OcrTarget, OcrWord,
};
use std::path::PathBuf;
use std::sync::Arc;

/// OCR over one engine, opened on first read and kept while its models are
/// installed.
pub struct VisionOcr {
    models: PathBuf,
    engine: Mutex<Option<Arc<OcrsEngine>>>,
}

impl VisionOcr {
    /// OCR with the models in the folder `models`, once they are there, or
    /// in the one `SQYRE_OCR_MODELS` names.
    pub fn new(models: PathBuf) -> Self {
        Self {
            models: crate::env::ocr_models_dir().map_or(models, PathBuf::from),
            engine: Mutex::new(None),
        }
    }

    fn engine(&self) -> Result<Arc<OcrsEngine>, OcrError> {
        let mut held = self.engine.lock();
        if !self.installed() {
            *held = None;
            return Err(OcrError::NotInstalled);
        }
        if let Some(e) = held.as_ref() {
            return Ok(Arc::clone(e));
        }
        let e = OcrsEngine::from_dir(&self.models).map_err(|e| OcrError::Backend {
            op: "load the text models",
            source: cause(e),
        })?;
        let e = Arc::new(e);
        *held = Some(Arc::clone(&e));
        Ok(e)
    }
}

impl Ocr for VisionOcr {
    fn installed(&self) -> bool {
        OcrsEngine::is_in(&self.models)
    }

    fn recognize(&self, input: &OcrInput<'_>) -> Result<OcrOutput, OcrError> {
        let region = match_image(input.region);
        let (prepared, scale, steps) = preprocess_for_ocr(&region, options(input.prepare), true)
            .map_err(|e| OcrError::Backend {
                op: "prepare the image",
                source: cause(e),
            })?;
        let read = self
            .engine()?
            .recognize(&prepared)
            .map_err(|e| OcrError::Backend {
                op: "read the text",
                source: cause(e),
            })?;
        Ok(OcrOutput {
            words: words(&read.words, scale),
            steps: steps
                .into_iter()
                .filter_map(|s| {
                    Some(OcrStep {
                        label: stage_label(s.stage),
                        image: rgb(&s.image)?,
                    })
                })
                .collect(),
        })
    }

    fn find(&self, words: &[OcrWord], target: &OcrTarget<'_>) -> Result<OcrFinds, OcrError> {
        let boxes: Vec<OcrWordBox> = words
            .iter()
            .map(|w| OcrWordBox {
                word: w.text.clone(),
                left: w.rect.x,
                top: w.rect.y,
                right: w.rect.right(),
                bottom: w.rect.bottom(),
            })
            .collect();
        let m = OcrMatch {
            target: target.text,
            mode: target.mode,
            case_sensitive: target.case_sensitive,
        };
        let found = find_target_occurrences(&boxes, &m).map_err(|e| OcrError::Pattern(cause(e)))?;
        Ok(OcrFinds {
            rects: found
                .iter()
                .map(|o| DesktopRect::from_corners(o.rect.0, o.rect.1, o.rect.2, o.rect.3))
                .collect(),
            in_text: ocr_text_matches(&text_from_ocr_boxes(&boxes), &m),
        })
    }
}

fn options(p: OcrPrepare) -> OcrPreprocessOptions {
    OcrPreprocessOptions::from_action_fields(
        p.grayscale,
        i32::try_from(p.blur).unwrap_or(i32::MAX),
        i32::from(p.min_threshold),
        p.resize,
        p.threshold_otsu,
        p.threshold_invert,
    )
}

fn words(boxes: &[OcrWordBox], scale: f64) -> Vec<OcrWord> {
    let back = |v: i32| {
        if scale > 0.0 {
            (f64::from(v) / scale).round() as i32
        } else {
            v
        }
    };
    boxes
        .iter()
        .filter(|b| !b.word.trim().is_empty())
        .map(|b| OcrWord {
            text: b.word.trim().to_string(),
            rect: DesktopRect::from_corners(
                back(b.left),
                back(b.top),
                back(b.right),
                back(b.bottom),
            ),
        })
        .collect()
}

fn stage_label(stage: OcrPreprocessStage) -> &'static str {
    match stage {
        OcrPreprocessStage::Grayscale => "Grayscale",
        OcrPreprocessStage::Blur => "Blur",
        OcrPreprocessStage::Threshold => "Threshold",
        OcrPreprocessStage::Resize => "Resize",
        OcrPreprocessStage::Ready => "Ready for OCR",
    }
}

fn rgb(image: &MatchImage) -> Option<ImageBuf> {
    let data = if image.channels() == 1 {
        image.data().iter().flat_map(|&v| [v, v, v]).collect()
    } else {
        image.data().to_vec()
    };
    ImageBuf::new(
        u32::try_from(image.width()).ok()?,
        u32::try_from(image.height()).ok()?,
        data,
    )
    .ok()
}

#[cfg(test)]
#[path = "ocr_tests.rs"]
mod ocr_tests;
