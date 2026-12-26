//! Template plane-flip enum for Image Search / Match Check.

crate::string_enum! {
    /// Mirror the template across one or both axes before matching.
    #[derive(Default, Hash)]
    pub enum PlaneFlip {
        #[default]
        None = "none" => "None",
        Horizontal = "horizontal" => "Horizontal",
        Vertical = "vertical" => "Vertical",
        Both = "both" => "Both",
    }
}

impl PlaneFlip {
    /// Short hover hint for the combo option.
    pub fn ui_hint(self) -> &'static str {
        match self {
            Self::None => "Search with the template as stored (no mirror).",
            Self::Horizontal => "Mirror the template left↔right before searching.",
            Self::Vertical => "Mirror the template top↔bottom before searching.",
            Self::Both => "Mirror the template on both axes before searching.",
        }
    }

    #[inline]
    pub fn is_none(self) -> bool {
        matches!(self, Self::None)
    }

    #[inline]
    pub fn flip_horizontal(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    #[inline]
    pub fn flip_vertical(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_flips_both_axes() {
        assert!(PlaneFlip::Both.flip_horizontal());
        assert!(PlaneFlip::Both.flip_vertical());
        assert!(!PlaneFlip::None.flip_horizontal());
        assert!(!PlaneFlip::None.flip_vertical());
    }
}
