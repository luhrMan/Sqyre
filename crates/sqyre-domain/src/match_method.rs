//! Normalized template-match methods shared by the wire format and the matcher.

use serde::{Deserialize, Serialize};

/// Normalized OpenCV `cv::TemplateMatchModes` (0–1 scores).
///
/// Raw (unnormalized) `SQDIFF` / `CCORR` / `CCOEFF` are not part of the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMethod {
    SqdiffNormed,
    CcorrNormed,
    #[default]
    CcoeffNormed,
}

impl MatchMethod {
    pub const ALL: [Self; 3] = [Self::SqdiffNormed, Self::CcorrNormed, Self::CcoeffNormed];

    /// Beginner-friendly combo order (recommended first). Wire/`ALL` stay OpenCV order.
    pub const UI_ORDER: [Self; 3] = [Self::CcoeffNormed, Self::CcorrNormed, Self::SqdiffNormed];

    /// OpenCV-style name for wire/debug/engine surfaces.
    pub fn label(self) -> &'static str {
        match self {
            Self::SqdiffNormed => "SQDIFF_NORMED",
            Self::CcorrNormed => "CCORR_NORMED",
            Self::CcoeffNormed => "CCOEFF_NORMED",
        }
    }

    /// Everyday name for UI combo boxes and beginner-facing labels.
    pub fn ui_label(self) -> &'static str {
        match self {
            Self::CcoeffNormed => "Default (recommended)",
            Self::CcorrNormed => "Correlation",
            Self::SqdiffNormed => "Difference (lower is better)",
        }
    }

    /// Short hover hint for the method combo (optional per-option detail).
    pub fn ui_hint(self) -> &'static str {
        match self {
            Self::CcoeffNormed => {
                "Best starting point. Scores stay near 0–1; higher means a closer match."
            }
            Self::CcorrNormed => "How well the image lines up with the template (0–1 scale).",
            Self::SqdiffNormed => {
                "How different the pixels are (0–1). Lower scores are better; 0 is a perfect match."
            }
        }
    }

    /// `false` for `SQDIFF_NORMED` (lower score is better).
    #[inline]
    pub fn higher_is_better(self) -> bool {
        !matches!(self, Self::SqdiffNormed)
    }

    /// `CCOEFF_NORMED` — the mean-subtracting family.
    #[inline]
    pub fn is_ccoeff_family(self) -> bool {
        matches!(self, Self::CcoeffNormed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqdiff_normed_prefers_lower_scores() {
        assert!(!MatchMethod::SqdiffNormed.higher_is_better());
        assert!(MatchMethod::CcorrNormed.higher_is_better());
        assert!(MatchMethod::CcoeffNormed.higher_is_better());
    }

    #[test]
    fn serde_uses_snake_case_wire_names() {
        let yaml = serde_yaml::to_string(&MatchMethod::CcoeffNormed).unwrap();
        assert_eq!(yaml.trim(), "ccoeff_normed");
        let back: MatchMethod = serde_yaml::from_str("sqdiff_normed").unwrap();
        assert_eq!(back, MatchMethod::SqdiffNormed);
    }

    #[test]
    fn raw_method_wire_names_are_rejected() {
        for name in ["sqdiff", "ccorr", "ccoeff"] {
            assert!(serde_yaml::from_str::<MatchMethod>(name).is_err(), "{name}");
        }
    }

    #[test]
    fn label_keeps_opencv_names() {
        assert_eq!(MatchMethod::CcoeffNormed.label(), "CCOEFF_NORMED");
        assert_eq!(MatchMethod::SqdiffNormed.label(), "SQDIFF_NORMED");
        assert_eq!(MatchMethod::CcorrNormed.label(), "CCORR_NORMED");
    }

    #[test]
    fn ui_label_uses_everyday_names() {
        assert_eq!(
            MatchMethod::CcoeffNormed.ui_label(),
            "Default (recommended)"
        );
        assert_eq!(MatchMethod::CcorrNormed.ui_label(), "Correlation");
        assert_eq!(
            MatchMethod::SqdiffNormed.ui_label(),
            "Difference (lower is better)"
        );
        for m in MatchMethod::ALL {
            assert!(!m.ui_hint().is_empty());
        }
    }
}
