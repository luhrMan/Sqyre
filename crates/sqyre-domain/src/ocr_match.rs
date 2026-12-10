//! OCR target-match mode enum shared by the wire format and the matcher.

crate::string_enum! {
    /// How the OCR action decides whether recognized text satisfies its Text target.
    #[derive(Default, Hash)]
    pub enum OcrMatchMode {
        /// Recognized words must equal the target exactly.
        Exact = "exact" => "Exact",
        /// A recognized word may contain the target as a substring
        /// ("networks" hits "network"), but never the reverse.
        #[default]
        Contains = "contains" => "Contains",
        /// Either side may be a substantial fragment of the other —
        /// tolerates clipped reads like "networ" for "network".
        Fragment = "fragment" => "Loose fragment",
        /// Target is a regular expression matched against the recognized text.
        Regex = "regex" => "Regex",
    }
}

impl OcrMatchMode {
    /// Short hover hint for the combo option.
    pub fn ui_hint(self) -> &'static str {
        match self {
            Self::Exact => "Recognized words must equal the target exactly — no partial words.",
            Self::Contains => {
                "A recognized word may contain the target (\"networks\" hits \"network\")."
            }
            Self::Fragment => {
                "Tolerates clipped reads (\"networ\" hits \"network\"). Most forgiving."
            }
            Self::Regex => "Target is a regular expression matched against the recognized text.",
        }
    }
}
