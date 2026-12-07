//! Text measurement, elision, and fuzzy matching for labels and pickers.

pub(crate) mod elide;
mod fuzzy;
mod measure;

pub(crate) use fuzzy::fuzzy_match_fold;
pub(crate) use measure::text_width;

/// Small, weak supporting text: blurbs, counts, empty markers, statuses.
pub(crate) fn caption(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).small().weak()
}

/// Small, strong label heading a compact group (tag lists, detail blocks).
pub(crate) fn caption_heading(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).small().strong()
}
