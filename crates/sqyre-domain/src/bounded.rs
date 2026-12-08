//! Number fields with a fixed allowed range.

/// A number field whose allowed range is fixed by the `MIN_*` / `MAX_*`
/// constants — the range the editor clamps to, the YAML schema advertises,
/// and `sqyre-validate` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bounded {
    Blur,
    MatchScalePercent,
    MatchTolerance,
    ColorTolerance,
    OcrThreshold,
    OcrResize,
    TypeDelay,
    SmoothDelay,
    WaitInterval,
}

impl Bounded {
    pub const ALL: &'static [Self] = &[
        Self::Blur,
        Self::MatchScalePercent,
        Self::MatchTolerance,
        Self::ColorTolerance,
        Self::OcrThreshold,
        Self::OcrResize,
        Self::TypeDelay,
        Self::SmoothDelay,
        Self::WaitInterval,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Blur => "blur",
            Self::MatchScalePercent => "match scale percent",
            Self::MatchTolerance => "tolerance",
            Self::ColorTolerance => "color tolerance",
            Self::OcrThreshold => "min threshold",
            Self::OcrResize => "resize",
            Self::TypeDelay => "delay (ms)",
            Self::SmoothDelay => "smooth delay (ms)",
            Self::WaitInterval => "wait interval (ms)",
        }
    }

    pub fn min(self) -> f64 {
        self.range().0
    }

    pub fn max(self) -> f64 {
        self.range().1
    }

    /// Whether `v` lies in the range (NaN does not).
    pub fn contains(self, v: f64) -> bool {
        (self.min()..=self.max()).contains(&v)
    }

    fn range(self) -> (f64, f64) {
        use crate as d;
        match self {
            Self::Blur => (d::MIN_MATCH_BLUR.into(), d::MAX_MATCH_BLUR.into()),
            Self::MatchScalePercent => (
                d::MIN_MATCH_SCALE_PERCENT.into(),
                d::MAX_MATCH_SCALE_PERCENT.into(),
            ),
            Self::MatchTolerance => (d::MIN_MATCH_TOLERANCE, d::MAX_NORMED_MATCH_TOLERANCE),
            Self::ColorTolerance => (d::MIN_COLOR_TOLERANCE.into(), d::MAX_COLOR_TOLERANCE.into()),
            Self::OcrThreshold => (d::MIN_OCR_THRESHOLD.into(), d::MAX_OCR_THRESHOLD.into()),
            Self::OcrResize => (d::MIN_OCR_RESIZE, d::MAX_OCR_RESIZE),
            Self::TypeDelay => (d::MIN_TYPE_DELAY_MS.into(), d::MAX_TYPE_DELAY_MS.into()),
            Self::SmoothDelay => (d::MIN_SMOOTH_DELAY_MS.into(), d::MAX_SMOOTH_DELAY_MS.into()),
            Self::WaitInterval => (
                d::MIN_DETECTION_INTERVAL_MS.into(),
                d::MAX_DETECTION_INTERVAL_MS.into(),
            ),
        }
    }
}
