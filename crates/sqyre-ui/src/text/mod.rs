//! Text measurement, elision, and fuzzy matching for labels and pickers.

mod centered;
pub(crate) mod elide;
mod fuzzy;
mod measure;
mod query;

pub(crate) use centered::{paint_galley_centered, paint_text_centered};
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

/// Byte index of `char_index` in `s`, or `s.len()` when past the end.
/// Converts egui's char-based cursor positions into string slice offsets.
pub(crate) fn byte_index_from_char_index(s: &str, char_index: usize) -> usize {
    s.char_indices()
        .nth(char_index)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::byte_index_from_char_index;

    #[test]
    fn byte_index_from_char_index_counts_chars_and_clamps() {
        // `a` (1 byte), `é` (2), U+1F642 (4), `b` (1); escaped so the glyph
        // coverage scan does not see a UI literal.
        let s = "a\u{e9}\u{1F642}b";
        assert_eq!(byte_index_from_char_index(s, 0), 0);
        assert_eq!(byte_index_from_char_index(s, 1), 1);
        assert_eq!(byte_index_from_char_index(s, 2), 3);
        assert_eq!(byte_index_from_char_index(s, 3), 7);
        assert_eq!(byte_index_from_char_index(s, 4), 8);
        assert_eq!(byte_index_from_char_index(s, 99), 8);
        assert_eq!(byte_index_from_char_index("", 0), 0);
    }
}
