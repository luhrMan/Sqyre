//! Text measurement, elision, and fuzzy matching for labels and pickers.

pub(crate) mod elide;
mod fuzzy;
mod measure;
mod query;

pub(crate) use measure::text_width;
pub(crate) use query::Query;

/// Small, weak supporting text: blurbs, counts, empty markers, statuses.
pub(crate) fn caption(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).small().weak()
}

/// Small bold label: group titles (via `layout::Section::sub`), pill and card labels.
pub(crate) fn caption_heading(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).small().strong()
}

/// Weak body-size prose that wraps to the pane: a prompt's explanation,
/// an empty state's body, a hover's help line. Never clips at the right edge,
/// even inside a host whose labels default to `Extend`.
pub(crate) fn blurb(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap())
}

/// Strong heading-size title: what a prompt asks. Sections use `layout::Section`.
pub(crate) fn title(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).heading().strong()
}
