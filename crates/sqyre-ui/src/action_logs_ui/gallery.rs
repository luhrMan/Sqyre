//! Item gallery cards, item detail pipelines, and labeled log images.

use super::*;

pub(super) const CARD_MIN: f32 = 112.0;
pub(super) const CARD_MAX: f32 = 180.0;
pub(super) const CARD_GAP: f32 = 8.0;
/// Frame padding so the thumb stays inside the card width.
pub(super) const CARD_THUMB_INSET: f32 = 18.0 + 8.0 + 2.0;

/// Even-row gallery: more columns as the window widens; cards stretch between
/// [`CARD_MIN`] and [`CARD_MAX`]. Uses [`crate::layout::visible_width`] so the
/// row count cannot ratchet the Logs window toward `max_size`.
pub(super) fn item_gallery_metrics(count: usize, avail_w: f32) -> (f32, usize) {
    if count == 0 {
        return (CARD_MAX, 1);
    }
    let avail = avail_w.max(CARD_MIN);
    let fit = |cell: f32| {
        crate::pickers::grid_column_count_for_width(avail, cell, CARD_GAP)
            .min(count)
            .max(1)
    };
    let cols = fit(CARD_MIN);
    let stretched = (avail - CARD_GAP * (cols as f32 - 1.0)) / cols as f32;
    if stretched > CARD_MAX {
        (CARD_MAX, fit(CARD_MAX))
    } else {
        (stretched.max(CARD_MIN), cols)
    }
}

pub(super) fn flush_item_gallery(
    ui: &mut egui::Ui,
    action_id: ActionId,
    state: &mut LogsWindowState,
    pending: &mut Vec<(usize, &ActionLogEntry)>,
) {
    if pending.is_empty() {
        return;
    }
    crate::layout::title_with_count(
        ui,
        egui::RichText::new("Items — click an image to inspect processing & finds")
            .strong()
            .small(),
        pending.len(),
    );

    let avail = crate::layout::visible_content_width(ui);
    let (card_w, cols) = item_gallery_metrics(pending.len(), avail);
    ui.scope(|ui| {
        ui.set_max_width(avail);
        {
            let mut i = 0;
            while i < pending.len() {
                ui.horizontal(|ui| {
                    ui.set_max_width(avail);
                    {
                        let end = (i + cols).min(pending.len());
                        for &(idx, entry) in &pending[i..end] {
                            let ActionLogEntry::ItemPipeline {
                                title,
                                summary,
                                thumbnail,
                                ..
                            } = entry
                            else {
                                continue;
                            };
                            let card = ItemCard {
                                entry_index: idx,
                                title,
                                summary,
                                thumbnail,
                            };
                            let rect = show_item_card(ui, action_id, state, card, card_w);
                            if state.scroll_to_focused && state.focused_item == Some(idx) {
                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                state.scroll_to_focused = false;
                            }
                        }
                    };
                });
                i += cols;
            }
        };
    });
    pending.clear();
}

/// One [`ActionLogEntry::ItemPipeline`] as a gallery card.
pub(super) struct ItemCard<'a> {
    entry_index: usize,
    title: &'a str,
    summary: &'a str,
    thumbnail: &'a LogImage,
}

pub(super) fn show_item_card(
    ui: &mut egui::Ui,
    action_id: ActionId,
    state: &mut LogsWindowState,
    card: ItemCard<'_>,
    card_w: f32,
) -> egui::Rect {
    let ItemCard {
        entry_index,
        title,
        summary,
        thumbnail,
    } = card;
    let selected = state.selected_item == Some(entry_index);
    let focused = state.focused_item == Some(entry_index);
    let frame = egui::Frame::group(ui.style()).stroke(if selected || focused {
        tokens().focus_stroke()
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    });
    let thumb_edge = (card_w - CARD_THUMB_INSET).max(64.0);
    ui.vertical(|ui| {
        ui.set_width(card_w);
        frame
            .show(ui, |ui| {
                ui.set_max_width(card_w);
                ui.add(egui::Label::new(crate::text::caption_heading(title)).truncate())
                    .on_hover_text(title);
                ui.add(egui::Label::new(crate::text::caption(summary)).truncate())
                    .on_hover_text(summary);
                if let Some(tex) =
                    state.texture(ui.ctx(), action_id, TexKey::Thumb(entry_index), thumbnail)
                {
                    let [tw, th] = tex.size();
                    let size = fit_thumb(tw as f32, th as f32, thumb_edge);
                    let resp = image_view::add_checkered_image(
                        ui,
                        &tex,
                        size,
                        egui::Sense::click(),
                        4.0,
                        image_view::CheckerboardEdge::Flush,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        state.selected_item = Some(entry_index);
                    }
                    resp.on_hover_text(ht::LOGS_ITEM_STEPS);
                }
                if ui
                    .add(crate::widgets::Button::text(if selected {
                        "Open ▸"
                    } else {
                        "Inspect ▸"
                    }))
                    .clicked()
                {
                    state.selected_item = Some(entry_index);
                }
            })
            .response
    })
    .response
    .rect
}

/// Detail page for the [`ActionLogEntry::ItemPipeline`] at `entry_index`;
/// `items` orders Prev/Next.
pub(super) fn show_item_detail(
    ui: &mut egui::Ui,
    view: LogsView<'_>,
    state: &mut LogsWindowState,
    items: &[usize],
    entry_index: usize,
    hovered_now: &mut Option<(usize, usize)>,
) {
    let Some(ActionLogEntry::ItemPipeline {
        title,
        summary,
        steps,
        details,
        finds,
        ..
    }) = view.entries.get(entry_index)
    else {
        return;
    };
    let LogsView {
        action_id, entries, ..
    } = view;
    let pos = items.iter().position(|&i| i == entry_index);
    ui.horizontal(|ui| {
        if ui.add(crate::widgets::Button::text("◂ Back")).clicked() {
            state.selected_item = None;
        }
        if let Some(p) = pos {
            if ui
                .add(crate::widgets::Button::text("◂ Prev").tip(ht::LOGS_PREV_ITEM))
                .clicked()
            {
                state.selected_item = step_item(items, Some(entry_index), -1);
            }
            ui.weak(format!("{}/{}", p + 1, items.len()));
            if ui
                .add(crate::widgets::Button::text("Next ▸").tip(ht::LOGS_NEXT_ITEM))
                .clicked()
            {
                state.selected_item = step_item(items, Some(entry_index), 1);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(summary).weak());
            ui.label(egui::RichText::new(title).strong());
        });
    });
    crate::layout::section_separator(ui);

    if !finds.is_empty() {
        ui.label(
            egui::RichText::new("Found locations — hover to mark, click to pin")
                .strong()
                .small(),
        );
        for (fi, f) in finds.iter().enumerate() {
            ui.horizontal(|ui| {
                // No list entries are painted in detail view — `&[]` so Image
                // contexts (if any ever appear here) fall back to tooltips.
                show_find_chip(ui, view, state, &[], (entry_index, fi), f, hovered_now);
                let (l, t, r, b) = f.screen;
                ui.weak(format!(
                    "({l},{t})–({r},{b}) · {}×{}",
                    (r - l).max(0),
                    (b - t).max(0)
                ));
            });
        }
    }

    if !details.is_empty() {
        ui.label(crate::text::caption_heading("Details"));
        for line in details {
            ui.monospace(line);
        }
    }

    ui.label(
        egui::RichText::new("Processing & find steps (chronological)")
            .strong()
            .small(),
    );
    let avail_w = ui.available_width().max(120.0);
    for (si, step) in steps.iter().enumerate() {
        show_labeled_image(
            ui,
            action_id,
            state,
            entries,
            TexKey::Step {
                entry: entry_index,
                step: si,
            },
            step,
            avail_w,
        );
    }
}

pub(super) fn show_labeled_image(
    ui: &mut egui::Ui,
    action_id: ActionId,
    state: &mut LogsWindowState,
    entries: &[ActionLogEntry],
    key: TexKey,
    image: &LogImage,
    avail_w: f32,
) {
    ui.group(|ui| {
        ui.label(crate::text::caption_heading(&image.label));
        ui.label(
            egui::RichText::new(format!("{}×{}", image.width, image.height))
                .weak()
                .small(),
        );
        if let Some(tex) = state.texture(ui.ctx(), action_id, key, image) {
            let [tw, th] = tex.size();
            let size = fit_width(tw as f32, th as f32, avail_w - 16.0);
            let resp = image_view::add_checkered_image(
                ui,
                &tex,
                size,
                egui::Sense::click(),
                0.0,
                image_view::CheckerboardEdge::Outset,
            );
            for mark in find_marks_for_image(entries, state, image) {
                stroke_find_rect(
                    ui.painter(),
                    resp.rect,
                    image.width,
                    image.height,
                    mark,
                    tokens().focus_stroke(),
                );
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            resp.clone().on_hover_text(ht::LOGS_ZOOM_TIP);
            if resp.clicked() {
                state.zoom = Some(ZoomedImage {
                    key,
                    image: image.clone(),
                });
                state.zoom_view.reset();
                state.inspect = None;
            }
        } else {
            crate::widgets::status_icon(ui, crate::widgets::Severity::Error, "Image unavailable");
        }
    });
}
