//! Elided text (`surfaces.md`): a name or label that does not fit
//! is cut short with an ellipsis, never widening its popup, list
//! or panel; hovering it shows the whole text in a tooltip. The
//! accessible name stays the whole text either way.

use super::drawn::Measured;

/// `text` as it should display within `max_width` in `font`:
/// itself when it fits, otherwise its longest fitting prefix
/// plus an ellipsis.
pub(crate) fn elided_shown(
    ui: &egui::Ui,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> String {
    let width = |shown: &str| {
        Measured::text(ui, shown, font.clone(), egui::Color32::WHITE)
            .width()
            .get()
    };
    if width(text) <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    // `chars[..lo]` plus the ellipsis fits; `chars[..hi]` does not
    // (`hi` starts at the whole text, which did not fit either).
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&candidate) <= max_width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut shown: String = chars[..lo].iter().collect();
    shown.push('…');
    shown
}

/// `text` as a label in `style`, made by `look`, cut short to fit `room`.
/// Its accessible name stays the whole text. With it, whether it was cut.
pub(crate) fn elided_label(
    ui: &mut egui::Ui,
    text: &str,
    style: egui::TextStyle,
    room: f32,
    look: impl FnOnce(egui::RichText) -> egui::Label,
) -> (egui::Response, bool) {
    let font = style.resolve(ui.style());
    let shown = elided_shown(ui, text, &font, room.max(0.0));
    let cut = shown != text;
    let response = ui.add(look(egui::RichText::new(shown).text_style(style)));
    super::labeled(&response, egui::Role::Label, true, text);
    (response, cut)
}

/// How much of a row `buttons` icon buttons after a text leave it.
pub(crate) fn room_before(ui: &egui::Ui, buttons: usize) -> f32 {
    ui.available_width() - super::bare_icon_width(ui) * buttons as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_in(window: f32, text: &str) -> String {
        let ctx = egui::Context::default();
        let mut shown = String::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            shown = elided_shown(ui, text, &font, window);
        })
        .drop_without_applying_deltas();
        shown
    }

    #[test]
    fn short_text_shows_itself() {
        assert_eq!(shown_in(200.0, "Farm"), "Farm");
    }

    #[test]
    fn long_text_is_cut_to_a_fitting_prefix_with_an_ellipsis() {
        let text = "A very long macro name that does not fit";
        let shown = shown_in(80.0, text);
        assert!(shown.ends_with('…'), "{shown:?}");
        assert!(
            text.starts_with(shown.trim_end_matches('…')),
            "{shown:?} is a prefix of the whole text"
        );
        // The elided form fits the width it was cut for.
        let ctx = egui::Context::default();
        let mut fits = false;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let width = Measured::text(ui, &shown, font, egui::Color32::WHITE)
                .width()
                .get();
            fits = width <= 80.0;
        })
        .drop_without_applying_deltas();
        assert!(fits, "{shown:?} measures within 80pt");
    }
}
