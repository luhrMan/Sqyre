//! Section structure: edge-to-edge separators and tinted groups.

use egui::{self, Rangef, Rect, Sense, UiKind};

/// Load a collapsing section and open it when `force_open` (scroll-to a hidden child).
///
/// Returns the state so the caller can `show_header` / `body` without building both
/// closures in one call — header and body often share a mutable icon cache.
pub(crate) fn collapsing_state(
    ui: &egui::Ui,
    id: egui::Id,
    force_open: bool,
) -> egui::collapsing_header::CollapsingState {
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    if force_open && !state.is_open() {
        state.set_open(true);
        state.store(ui.ctx());
    }
    state
}

/// Soft hairline between top-level rows in sidebar lists (macro list, Data
/// Editor). Accent at [`LIST_SEPARATOR_ALPHA`] opacity; **no** vertical pad of its own — room above
/// and below comes from egui `item_spacing`. See spacing-roles map.
///
/// Prefer this over [`section_separator`] between list entries.
/// Hairline rule stroke width for list separators.
pub(crate) const HAIRLINE_STROKE: f32 = 1.0;
/// Opacity of every separator between list rows ([`list_item_separator`],
/// `ListView` row separators).
pub(crate) const LIST_SEPARATOR_ALPHA: f32 = 0.25;

pub(crate) fn list_item_separator(ui: &mut egui::Ui) -> egui::Response {
    let stroke = egui::Stroke::new(
        HAIRLINE_STROKE,
        crate::theme::tokens()
            .accent
            .gamma_multiply(LIST_SEPARATOR_ALPHA),
    );
    if ui.layout().main_dir().is_horizontal() {
        return ui
            .scope(|ui| {
                ui.visuals_mut().widgets.noninteractive.bg_stroke = stroke;
                stroke_separator(ui)
            })
            .inner;
    }
    // Hairline owns no padding; egui `item_spacing` separates neighbors.
    let (rect, response) = ui.allocate_exact_size(egui::vec2(0.0, 1.0), Sense::hover());
    let span = section_span(ui).unwrap_or_else(|| ui.max_rect().x_range());
    let line = Rect::from_x_y_ranges(span, rect.y_range());
    if ui.is_rect_visible(line) {
        let clip = Rect::from_x_y_ranges(span, ui.clip_rect().y_range());
        egui::Painter::new(ui.ctx().clone(), ui.layer_id(), clip).hline(
            span,
            rect.center().y,
            stroke,
        );
    }
    response
}

/// Horizontal separator that spans its section edge-to-edge: the nearest framed
/// ancestor (panel, window, card, popup) through its inner margin.
///
/// In horizontal layouts this is a compact vertical [`egui::Separator`].
pub(crate) fn section_separator(ui: &mut egui::Ui) -> egui::Response {
    if ui.layout().main_dir().is_horizontal() {
        return stroke_separator(ui);
    }
    let Some(span) = section_span(ui) else {
        return ui.separator();
    };
    // Hairline owns no padding; egui `item_spacing` separates neighbors.
    let (rect, response) = ui.allocate_exact_size(egui::vec2(0.0, 1.0), Sense::hover());
    // Test the full line, not the zero-width slot: a horizontally scrolled
    // viewport clips the slot's x even while most of the line is on screen.
    let line = Rect::from_x_y_ranges(span, rect.y_range());
    if ui.is_rect_visible(line) {
        // Own clip on x so the line reaches through margins / scroll viewports;
        // keep the y clip so scrolled-out separators stay hidden.
        let clip = Rect::from_x_y_ranges(span, ui.clip_rect().y_range());
        egui::Painter::new(ui.ctx().clone(), ui.layer_id(), clip).hline(
            span,
            rect.center().y,
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
    }
    response
}

/// Stroke-only separator for button rows and menus: neighbors already have
/// `item_spacing` (egui's 6px default spacing looked like a hole).
pub(crate) fn stroke_separator(ui: &mut egui::Ui) -> egui::Response {
    ui.add(egui::Separator::default().spacing(0.0))
}

/// Collapsed-by-default disclosure group — the one shared chrome for hiding
/// secondary or expert options so every surface looks and behaves alike.
///
/// For the standard expert bucket use [`advanced_section`]; pass a feature
/// name ("Appearance", …) when a whole optional group is being hidden.
/// `id_salt` keeps open state stable per call site.
pub(crate) fn collapsible_section<R>(
    ui: &mut egui::Ui,
    title: &str,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::CollapsingResponse<R> {
    collapsible_header(title, id_salt).show(ui, add_contents)
}

/// The header [`collapsible_section`] uses, for callers that need
/// `.open(…)` / `.show_unindented(…)` before showing.
pub(crate) fn collapsible_header(
    title: &str,
    id_salt: impl egui::AsIdSalt,
) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(title)
        .default_open(false)
        .id_salt(id_salt)
}

/// Standard "Advanced" disclosure — collapsed by default. Every form/tooltip
/// puts its expert fields behind this instead of ad-hoc collapses.
pub(crate) fn advanced_section<R>(
    ui: &mut egui::Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::CollapsingResponse<R> {
    collapsible_section(ui, "Advanced", id_salt, add_contents)
}

/// Outer x-range of the section containing `ui`.
fn section_span(ui: &egui::Ui) -> Option<Rangef> {
    for node in ui.stack().iter() {
        let frame = node.frame();
        let m = frame.inner_margin;
        let framed = node.kind() == Some(UiKind::Frame)
            && (m.left > 0 || m.right > 0 || !frame.stroke.is_empty());
        if !framed {
            continue;
        }
        // The innermost Ui reflects `set_max_width` narrowing; stack snapshots do not.
        let inner = if node.id == ui.id() {
            ui.max_rect().x_range()
        } else {
            node.max_rect.x_range()
        };
        return Some(Rangef::new(
            inner.min - f32::from(m.left),
            inner.max + f32::from(m.right),
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui;

    #[test]
    fn separators_do_not_mutate_spacing() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut spacing_before = egui::Vec2::ZERO;
        let mut spacing_after = egui::Vec2::ZERO;
        crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            spacing_before = ui.spacing().item_spacing;
            ui.label("a");
            list_item_separator(ui);
            section_separator(ui);
            ui.label("b");
            spacing_after = ui.spacing().item_spacing;
        });
        assert_eq!(spacing_before, spacing_after);
    }

    #[test]
    fn list_item_separator_paints_accent_at_25_percent() {
        let ctx = egui::Context::default();
        ctx.set_visuals(crate::theme::dark_visuals());
        let want = crate::theme::tokens().accent.gamma_multiply(0.25);
        let out = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            ui.label("a");
            list_item_separator(ui);
            ui.label("b");
        });
        let found = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { stroke, .. } => stroke.color == want,
            _ => false,
        });
        assert!(found, "expected 25% accent hairline between list rows");
    }
}
