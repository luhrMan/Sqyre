//! Shared egui_kittest helpers for widget unit tests.

use egui;

/// Primary/secondary click at `at` with a short settle so AccessKit nodes update.
pub(crate) fn pointer_click<T: 'static>(
    harness: &mut egui_kittest::Harness<'_, T>,
    at: egui::Pos2,
    button: egui::PointerButton,
) {
    harness.hover_at(at);
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    harness.run_steps(2);
}

/// Painted text shapes whose text contains `needle`, each with its clip rect;
/// nested `Shape::Vec` lists are searched too.
pub(crate) fn texts_containing<'a>(
    shapes: &'a [egui::epaint::ClippedShape],
    needle: &str,
) -> Vec<(&'a egui::epaint::TextShape, egui::Rect)> {
    fn walk<'a>(
        shape: &'a egui::Shape,
        clip: egui::Rect,
        needle: &str,
        out: &mut Vec<(&'a egui::epaint::TextShape, egui::Rect)>,
    ) {
        match shape {
            egui::Shape::Text(text) if text.galley.text().contains(needle) => {
                out.push((text, clip))
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, needle, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, clipped.clip_rect, needle, &mut out);
    }
    out
}

/// Some painted text contains `needle`.
pub(crate) fn has_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> bool {
    !texts_containing(shapes, needle).is_empty()
}

/// Painted text rect clipped to its clip rect.
pub(crate) fn visible_text_rect(text: &egui::epaint::TextShape, clip: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(text.pos, text.galley.size()).intersect(clip)
}

/// Text containing `needle` shows at least 8×8 px of itself inside `screen`.
pub(crate) fn text_on_screen(
    shapes: &[egui::epaint::ClippedShape],
    screen: egui::Rect,
    needle: &str,
) -> bool {
    texts_containing(shapes, needle)
        .into_iter()
        .any(|(text, clip)| {
            let visible = visible_text_rect(text, clip).intersect(screen);
            visible.width() > 8.0 && visible.height() > 8.0
        })
}

/// Primary-button press (`pressed`) or release at `pos`, no modifiers.
pub(crate) fn primary_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Unmodified key-down for `key`.
pub(crate) fn key_down(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}
