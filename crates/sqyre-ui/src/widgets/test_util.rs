//! egui / egui_kittest helpers for tests, here and in other crates (through
//! the `test-support` feature, enabled from `[dev-dependencies]` only).

use egui;

/// `w`×`h` screen rect at the origin.
pub fn screen(w: f32, h: f32) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))
}

/// One frame's input over `screen`; add `events` / `time` with struct update
/// (`RawInput { events, ..input(screen) }`).
pub fn input(screen: egui::Rect) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    }
}

/// Run one frame and return what it painted; texture deltas are dropped.
pub fn paint(
    ctx: &egui::Context,
    input: egui::RawInput,
    add: impl FnMut(&mut egui::Ui),
) -> Vec<egui::epaint::ClippedShape> {
    let mut out = ctx.run_ui(input, add);
    out.textures_delta.clear();
    out.shapes
}

/// Stroked lines, rects and circles drawn in `color`, counting into nested
/// `Shape::Vec`s.
pub fn strokes(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> usize {
    fn walk(shape: &egui::Shape, color: egui::Color32) -> usize {
        let stroked = |s: &egui::Stroke| s.color == color && s.width > 0.0;
        match shape {
            egui::Shape::Vec(v) => v.iter().map(|s| walk(s, color)).sum(),
            egui::Shape::LineSegment { stroke, .. } => usize::from(stroked(stroke)),
            egui::Shape::Rect(r) => usize::from(stroked(&r.stroke)),
            egui::Shape::Circle(c) => usize::from(stroked(&c.stroke)),
            _ => 0,
        }
    }
    shapes.iter().map(|c| walk(&c.shape, color)).sum()
}

/// Kittest harness of `size` painting `app` over `state`.
pub fn harness_ui<'a, S>(
    size: impl Into<egui::Vec2>,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'a,
    state: S,
) -> egui_kittest::Harness<'a, S> {
    egui_kittest::Harness::builder()
        .with_size(size)
        .build_ui_state(app, state)
}

/// Unmodified press + release of `key`.
pub fn press_key<T: 'static>(harness: &mut egui_kittest::Harness<'_, T>, key: egui::Key) {
    for pressed in [true, false] {
        harness.event(egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
}

/// Primary/secondary click at `at` with a short settle so AccessKit nodes update.
pub fn pointer_click<T: 'static>(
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

/// Open the row menu of the row labelled `label` with a secondary press
/// and release on it.
pub fn open_row_menu<T: 'static>(harness: &mut egui_kittest::Harness<'_, T>, label: &str) {
    use egui_kittest::kittest::Queryable;
    harness.run_steps(2);
    let pos = harness.get_by_label(label).rect().center();
    for pressed in [true, false] {
        let input = harness.input_mut();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
    }
}

/// Painted text shapes whose text contains `needle`, each with its clip rect;
/// nested `Shape::Vec` lists are searched too.
pub fn texts_containing<'a>(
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
pub fn has_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> bool {
    !texts_containing(shapes, needle).is_empty()
}

/// Painted text rect clipped to its clip rect.
pub fn visible_text_rect(text: &egui::epaint::TextShape, clip: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(text.pos, text.galley.size()).intersect(clip)
}

/// Text containing `needle` shows at least 8×8 px of itself inside `screen`.
pub fn text_on_screen(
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
pub fn primary_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Unmodified key-down for `key`.
pub fn key_down(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}
