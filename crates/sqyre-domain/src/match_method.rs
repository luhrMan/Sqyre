//! Normalized template-match methods shared by the wire format and the matcher.

crate::string_enum! {
    /// Normalized OpenCV `cv::TemplateMatchModes` (0–1 scores).
    ///
    /// Raw (unnormalized) `SQDIFF` / `CCORR` / `CCOEFF` are not part of the model.
    #[derive(Default, Hash)]
    pub enum MatchMethod {
        SqdiffNormed = "sqdiff_normed" => "Difference (lower is better)",
        CcorrNormed = "ccorr_normed" => "Correlation",
        #[default]
        CcoeffNormed = "ccoeff_normed" => "Default (recommended)",
    }
}

impl MatchMethod {
    /// Beginner-friendly combo order (recommended first). Wire/`ALL` stay OpenCV order.
    pub const UI_ORDER: [Self; 3] = [Self::CcoeffNormed, Self::CcorrNormed, Self::SqdiffNormed];

    /// OpenCV-style name for debug and engine surfaces.
    pub fn opencv_name(self) -> &'static str {
        match self {
            Self::SqdiffNormed => "SQDIFF_NORMED",
            Self::CcorrNormed => "CCORR_NORMED",
            Self::CcoeffNormed => "CCOEFF_NORMED",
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
        assert_eq!(MatchMethod::CcoeffNormed.opencv_name(), "CCOEFF_NORMED");
        assert_eq!(MatchMethod::SqdiffNormed.opencv_name(), "SQDIFF_NORMED");
        assert_eq!(MatchMethod::CcorrNormed.opencv_name(), "CCORR_NORMED");
    }

    #[test]
    fn label_uses_everyday_names() {
        assert_eq!(MatchMethod::CcoeffNormed.label(), "Default (recommended)");
        assert_eq!(MatchMethod::CcorrNormed.label(), "Correlation");
        assert_eq!(
            MatchMethod::SqdiffNormed.label(),
            "Difference (lower is better)"
        );
        for &m in MatchMethod::ALL {
            assert!(!m.ui_hint().is_empty());
        }
    }
}
