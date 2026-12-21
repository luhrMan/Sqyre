//! Text recognition over this crate.

use super::{cause, match_image};
use crate::{
    find_target_occurrences, ocr_text_matches, preprocess_for_ocr_with_steps, shared_ocrs,
    text_from_ocr_boxes, ImageBuf as MatchImage, OcrMatch, OcrPreprocessOptions,
    OcrPreprocessStage, OcrWordBox, OcrsEngine,
};
use parking_lot::Mutex;
use sqyre_next_ports::{
    DesktopRect, ImageBuf, Ocr, OcrError, OcrFinds, OcrInput, OcrOutput, OcrPrepare, OcrStep,
    OcrTarget, OcrWord,
};
use std::sync::Arc;

/// OCR over the shared engine, opened on first read.
#[derive(Default)]
pub struct VisionOcr {
    engine: Mutex<Option<Arc<OcrsEngine>>>,
}

impl VisionOcr {
    pub fn new() -> Self {
        Self::default()
    }

    fn engine(&self) -> Result<Arc<OcrsEngine>, OcrError> {
        let mut held = self.engine.lock();
        if let Some(e) = held.as_ref() {
            return Ok(Arc::clone(e));
        }
        let e = shared_ocrs().map_err(|e| OcrError::Backend {
            op: "load the text models",
            source: cause(e),
        })?;
        *held = Some(Arc::clone(&e));
        Ok(e)
    }
}

impl Ocr for VisionOcr {
    fn recognize(&self, input: &OcrInput<'_>, keep_steps: bool) -> Result<OcrOutput, OcrError> {
        let region = match_image(input.region);
        let (prepared, scale, steps) =
            preprocess_for_ocr_with_steps(&region, options(input.prepare), keep_steps).map_err(
                |e| OcrError::Backend {
                    op: "prepare the image",
                    source: cause(e),
                },
            )?;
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
    let data = match image.channels {
        3 => image.data.clone(),
        1 => image.data.iter().flat_map(|&v| [v, v, v]).collect(),
        _ => return None,
    };
    ImageBuf::new(
        u32::try_from(image.width).ok()?,
        u32::try_from(image.height).ok()?,
        data,
    )
    .ok()
}

#[cfg(test)]
#[path = "ocr_tests.rs"]
mod ocr_tests;
