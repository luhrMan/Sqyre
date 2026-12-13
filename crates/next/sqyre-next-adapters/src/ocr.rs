//! Text recognition and where a target lies in it, over `sqyre_vision`.

use crate::map;
use parking_lot::Mutex;
use sqyre_next_ports::{
    DesktopRect, ImageBuf, Ocr, OcrError, OcrFinds, OcrInput, OcrOutput, OcrPrepare, OcrStep,
    OcrTarget, OcrWord,
};
use sqyre_vision::{OcrPreprocessOptions, OcrPreprocessStage, OcrWordBox, OcrsEngine};
use std::sync::Arc;

/// OCR over the kept crate's shared engine, opened on first read.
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
        let e = sqyre_vision::shared_ocrs().map_err(|e| OcrError::Backend {
            op: "load the text models",
            source: map::cause(e),
        })?;
        *held = Some(Arc::clone(&e));
        Ok(e)
    }
}

impl Ocr for VisionOcr {
    fn recognize(&self, input: &OcrInput<'_>, keep_steps: bool) -> Result<OcrOutput, OcrError> {
        let size = |n: u32| usize::try_from(n).unwrap_or(0);
        let region = sqyre_vision::ImageBuf::from_raw(
            size(input.region.width()),
            size(input.region.height()),
            3,
            input.region.rgb().to_vec(),
        );
        let (prepared, scale, steps) = sqyre_vision::preprocess_for_ocr_with_steps(
            &region,
            options(input.prepare),
            keep_steps,
        )
        .map_err(|e| OcrError::Backend {
            op: "prepare the image",
            source: map::cause(e),
        })?;
        let read = self
            .engine()?
            .recognize(&prepared)
            .map_err(|e| OcrError::Backend {
                op: "read the text",
                source: map::cause(e),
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
        let m = sqyre_vision::OcrMatch {
            target: target.text,
            mode: map::ocr_mode::to_old(target.mode),
            case_sensitive: target.case_sensitive,
        };
        let found = sqyre_vision::find_target_occurrences(&boxes, &m)
            .map_err(|e| OcrError::Pattern(map::cause(e)))?;
        Ok(OcrFinds {
            rects: found
                .iter()
                .map(|o| DesktopRect::from_corners(o.rect.0, o.rect.1, o.rect.2, o.rect.3))
                .collect(),
            in_text: sqyre_vision::ocr_text_matches(&sqyre_vision::text_from_ocr_boxes(&boxes), &m),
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

/// The words with text, in the region's pixels: the boxes the reader gave
/// in the resized image, scaled back by `scale`.
fn words(boxes: &[OcrWordBox], scale: f64) -> Vec<OcrWord> {
    let back = |v: i32| {
        if scale > 0.0 {
            // A box edge in a region's pixels fits i32 after scaling back.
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

/// A step's image as RGB; a gray step's one channel goes to all three.
fn rgb(image: &sqyre_vision::ImageBuf) -> Option<ImageBuf> {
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
mod tests;
