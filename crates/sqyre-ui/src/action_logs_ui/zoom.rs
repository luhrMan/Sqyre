//! Zoomable image viewer with find-marker overlays.

use super::*;

pub(super) fn show_zoom_view(
    ui: &mut egui::Ui,
    action_id: ActionId,
    state: &mut LogsWindowState,
    entries: &[ActionLogEntry],
    body_h: f32,
    top: bool,
) {
    let start_y = ui.cursor().min.y;
    ui.horizontal(|ui| {
        if ui.add(crate::widgets::Button::text("◂ Back")).clicked() {
            state.zoom = None;
            state.inspect = None;
            return;
        }
        if let Some(z) = &state.zoom {
            ui.label(egui::RichText::new(&z.image.label).strong());
            ui.weak(format!("{}×{}", z.image.width, z.image.height));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    state.zoom_view.needs_reset_button(),
                    crate::widgets::Button::icon(
                        egui_phosphor::regular::CORNERS_IN,
                        ht::LOGS_FIT_VIEW,
                    ),
                )
                .clicked()
            {
                state.zoom_view.reset();
            }
            if state.zoom_view.shows_zoom_label() {
                ui.weak(format!("{:.0}%", state.zoom_view.zoom * 100.0));
            }
        });
    });
    // Copy key + image up front so `state` stays mutable-borrowable below.
    let (key, image) = match &state.zoom {
        Some(z) => (z.key, z.image.clone()),
        None => return,
    };
    let image_size = egui::vec2(image.width as f32, image.height as f32);
    let mut marks = finds_for_image(entries, &image);
    marks.extend(image.annotations.iter().map(|a| ImageMark {
        target: Inspect::Annotation(a.clone()),
        rect: a.rect,
    }));

    let consumed = ui.cursor().min.y - start_y;
    let desired = egui::vec2(
        ui.available_width().max(160.0),
        (body_h - consumed).max(160.0),
    );
    let (viewport, resp) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());

    image_view::handle_scroll_zoom(
        ui,
        viewport,
        image_size,
        &mut state.zoom_view,
        resp.hovered(),
    );
    if top {
        let plus = ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Plus) || i.consume_key(Modifiers::NONE, Key::Equals)
        });
        let minus = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Minus));
        if plus || minus {
            let f = if plus { 1.15 } else { 1.0 / 1.15 };
            let (z2, p) = image_view::zoom_image_at_cursor(
                viewport,
                image_size,
                state.zoom_view.zoom,
                state.zoom_view.pan,
                viewport.center(),
                f,
            );
            state.zoom_view.zoom = z2;
            state.zoom_view.pan = p;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Num0)) {
            state.zoom_view.reset();
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            state.zoom = None;
            state.inspect = None;
            return;
        }
    }

    let content = image_view::image_content_rect(
        viewport,
        image_size,
        state.zoom_view.zoom,
        state.zoom_view.pan,
    );
    // Click a detected object inside the image to inspect what was found;
    // clicking empty image space clears the inspect tooltip.
    if resp.clicked() {
        state.inspect = resp
            .interact_pointer_pos()
            .and_then(|pos| mark_at(&marks, content, image_size, pos));
    }
    if let Some(pos) = resp.hover_pos() {
        if mark_at(&marks, content, image_size, pos).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    let painter = ui.painter_at(viewport);
    if let Some(tex) = state.texture(ui.ctx(), action_id, key, &image) {
        image_view::paint_checkerboard(
            &painter,
            content,
            0.0,
            image_view::CheckerboardEdge::Outset,
        );
        painter.image(
            tex.id(),
            content,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        for m in &marks {
            let stroke = match m.target {
                Inspect::Find(..) => tokens().focus_stroke(),
                Inspect::Annotation(_) => crate::theme::tokens().image_mark_stroke(),
            };
            stroke_find_rect(&painter, content, image.width, image.height, m.rect, stroke);
        }
    } else {
        painter.rect_filled(viewport, 0.0, crate::theme::tokens().canvas_raised);
        painter.text(
            viewport.center(),
            egui::Align2::CENTER_CENTER,
            "(image unavailable)",
            egui::TextStyle::Body.resolve(ui.style()),
            crate::theme::tokens().canvas_label,
        );
    }
    let _ = image_view::handle_pan_drag(&resp, viewport, image_size, &mut state.zoom_view);

    // Inspect tooltip pinned above the clicked mark — recomputed each frame so
    // it tracks pan/zoom.
    if state.inspect.is_some() {
        let tip = match &state.inspect {
            Some(Inspect::Find(ei, fi)) => find_at(entries, (*ei, *fi)).and_then(|f| {
                find_context_image(entries, *ei, f)
                    .filter(|(ci, _)| Arc::ptr_eq(&ci.pixels, &image.pixels))
                    .map(|(_, r)| {
                        (
                            f.label.clone(),
                            f.detail.clone(),
                            f.screen,
                            find_rect_on_display(content, image.width, image.height, r),
                        )
                    })
            }),
            Some(Inspect::Annotation(a)) => Some((
                format!("{:?}", a.label),
                None,
                a.screen,
                find_rect_on_display(content, image.width, image.height, a.rect),
            )),
            None => None,
        };
        match tip {
            Some((label, detail, screen, mark)) if mark.is_positive() => {
                egui::Area::new(egui::Id::new(("logs_find_tip", action_id.as_str())))
                    .order(egui::Order::Foreground)
                    .pivot(egui::Align2::CENTER_BOTTOM)
                    .fixed_pos(mark.center_top() + egui::vec2(0.0, -6.0))
                    .show(ui.ctx(), |ui| {
                        crate::theme::popup_frame(ui).show(ui, |ui| {
                            ui.label(egui::RichText::new(label).strong());
                            if let Some(d) = &detail {
                                ui.label(d);
                            }
                            let (l, t, r, b) = screen;
                            ui.weak(format!(
                                "screen ({l},{t})–({r},{b})\n· {}×{}",
                                (r - l).max(0),
                                (b - t).max(0)
                            ));
                        });
                    });
            }
            // Mark rotated out or belongs to another image — drop the tip.
            _ => state.inspect = None,
        }
    }
}

pub(super) fn fit_width(w: f32, h: f32, max_w: f32) -> egui::Vec2 {
    if w <= 0.0 || h <= 0.0 {
        return egui::vec2(64.0, 64.0);
    }
    let scale = (max_w / w).clamp(0.05, 1.0);
    let scale = if w < 96.0 { (96.0 / w).min(4.0) } else { scale };
    egui::vec2(w * scale, h * scale)
}

pub(super) fn fit_thumb(w: f32, h: f32, max_edge: f32) -> egui::Vec2 {
    if w <= 0.0 || h <= 0.0 {
        return egui::vec2(64.0, 64.0);
    }
    let scale = image_view::fit_scale(w, h, max_edge, max_edge).clamp(0.05, 4.0);
    egui::vec2(w * scale, h * scale)
}
