//! OCR: the target text read in the search area.
//!
//! An empty target is found once, at the area's centre. A target read in
//! word boxes is found at each; one read only in the page's text (split
//! across boxes) is found once, at the centre. On a find the output
//! variable holds the page's text; on a miss it is deleted.

use super::{Cells, Find, Looked, Miss, Searcher};
use crate::run::{Frame, Runner, Step};
use sqyre_domain::{kind, Action, EntityName, Ocr, ScalarValue, VariableStore};
use sqyre_ports::{Capture, DesktopRect, LogEntry, OcrError, OcrInput, OcrPrepare, OcrTarget};

/// What OCR sees where no cell is selected.
const HOLE: [u8; 3] = [255, 255, 255];

struct Reader {
    target: String,
    action: sqyre_domain::EntityId<kind::Action>,
    ocr: OcrPrepare,
    mode: sqyre_domain::OcrMatchMode,
    case_sensitive: bool,
    output: EntityName<kind::Variable>,
}

fn center_of(rect: DesktopRect) -> DesktopRect {
    DesktopRect::new(rect.x + rect.w / 2, rect.y + rect.h / 2, 1, 1)
}

impl Searcher for Reader {
    fn search(
        &mut self,
        runner: &Runner<'_>,
        capture: &Capture,
        cells: Option<&Cells>,
        _vars: &VariableStore,
    ) -> Result<Looked, Miss> {
        let ocr = &runner.kit.services.ocr;
        let shown = cells.map(|cells| cells.image(capture, HOLE));
        let input = OcrInput {
            region: shown.as_ref().unwrap_or(&capture.image),
            prepare: self.ocr,
        };
        let read = ocr.recognize(&input)?;
        let text = read.text();
        runner.log(self.action, format!("Read {text:?}"));
        for step in &read.steps {
            if let Some(image) = super::log_image(
                step.label.into(),
                &step.image,
                runner.kit.options.log_image_edge.get(),
            ) {
                runner
                    .kit
                    .services
                    .log
                    .log(self.action, LogEntry::Image(image));
            }
        }
        let looked = |finds: Vec<Find>| Looked {
            finds,
            text: Some(text.clone()),
        };
        if self.target.is_empty() {
            return Ok(looked(vec![Find::plain(center_of(capture.rect), "")]));
        }
        let target = OcrTarget {
            text: &self.target,
            mode: self.mode,
            case_sensitive: self.case_sensitive,
        };
        let finds = ocr.find(&read.words, &target)?;
        let at =
            |r: DesktopRect| DesktopRect::new(capture.rect.x + r.x, capture.rect.y + r.y, r.w, r.h);
        if finds.rects.is_empty() {
            return Ok(looked(if finds.in_text {
                vec![Find::plain(center_of(capture.rect), self.target.clone())]
            } else {
                Vec::new()
            }));
        }
        Ok(looked(
            finds
                .rects
                .into_iter()
                .map(|r| Find::plain(at(r), self.target.clone()))
                .collect(),
        ))
    }

    fn outputs(&self, vars: &mut VariableStore, looked: &Looked) {
        if self.output.is_empty() {
            return;
        }
        match (&looked.text, looked.finds.is_empty()) {
            (Some(text), false) => vars.set(self.output.clone(), ScalarValue::String(text.clone())),
            _ => {
                vars.delete(self.output.key());
            }
        }
    }
}

impl Runner<'_> {
    pub(crate) fn ocr(&mut self, action: &Action, o: &Ocr, frame: &mut Frame<'_>) -> Step {
        // Not a miss: every look would miss, and the macro go on as if the
        // text were not there.
        if !self.kit.services.ocr.installed() {
            return Err(OcrError::NotInstalled.into());
        }
        let target = crate::text::expand(&o.target, &frame.vars)?;
        let mut reader = Reader {
            target,
            action: action.id,
            ocr: OcrPrepare {
                grayscale: o.grayscale,
                blur: u32::try_from(o.blur).unwrap_or(0),
                min_threshold: u8::try_from(o.min_threshold.clamp(0, 255)).unwrap_or(0),
                threshold_otsu: o.threshold_otsu,
                threshold_invert: o.threshold_invert,
                resize: o.resize,
            },
            mode: o.match_mode,
            case_sensitive: o.case_sensitive,
            output: o.output_variable.clone(),
        };
        self.detect(action, &o.detection, frame, &mut reader)
    }
}
