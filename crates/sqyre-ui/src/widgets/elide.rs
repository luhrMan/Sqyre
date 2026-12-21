//! Elided text (`surfaces.md`): a name or label that does not fit
//! is cut short with an ellipsis, never widening its popup, list
//! or panel; hovering it shows the whole text in a tooltip. The
//! accessible name stays the whole text either way.

use super::drawn::Measured;

/// `text` as it should display within `max_width` at body size:
/// itself when it fits, otherwise its longest fitting prefix
/// plus an ellipsis.
pub(crate) fn elided_shown(ui: &egui::Ui, text: &str, max_width: f32) -> String {
    let font = egui::TextStyle::Body.resolve(ui.style());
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

/// Hovering an elided label shows its whole text in a tooltip.
pub(crate) fn hover_shows_full(ui: &mut egui::Ui, anchor: &egui::Response, text: &str) {
    crate::surface::Surface::tooltip(anchor).show(ui, |ui| {
        ui.label(text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_in(window: f32, text: &str) -> String {
        let ctx = egui::Context::default();
        let mut shown = String::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            shown = elided_shown(ui, text, window);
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
