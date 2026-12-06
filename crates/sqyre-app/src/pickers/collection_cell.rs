use super::types::{CellDrag, CollectionCellPick};
use eframe::egui::{self, Color32, Pos2, Sense, Vec2};
use sqyre_persist::CatalogView;
use sqyre_ui::data_editor_preview::paint_grid_overlay_painter;
use sqyre_ui::help_text as ht;
use sqyre_ui::icon_cache::IconCache;
use sqyre_ui::theme::tokens;
use sqyre_ui::widgets::image_view::{self};

fn fit_panel(w: f32, h: f32) -> Vec2 {
    sqyre_ui::data_editor_preview::fit_panel(w, h)
}

/// Interactive collection image + rows×cols overlay.
///
/// Left click adds a cell. Left drag unions a rectangle onto the cells already
/// selected. Right click removes a cell. Right drag subtracts a rectangle.
/// Wheel zooms. Middle-drag pans when zoomed. `back` is set by ◂ Back.
pub fn paint_collection_cell_picker(
    ui: &mut egui::Ui,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    pick: &mut CollectionCellPick,
    back: &mut bool,
) {
    ui.horizontal(|ui| {
        if ui.small_button("◂ Back").clicked() {
            *back = true;
        }
        sqyre_ui::icon_cache::paint_program_icon(ui, catalog, icons, &pick.program);
        sqyre_ui::help::tip(
            ui.label(
                egui::RichText::new(format!(
                    "Select cells — {}~{}",
                    pick.program, pick.collection
                ))
                .strong(),
            ),
            sqyre_ui::help::DE_COLLECTION_CELL_ZOOM,
        );
        sqyre_ui::widgets::right_button_row(ui, |ui| {
            if ui
                .add_enabled(
                    pick.view.needs_reset_button(),
                    sqyre_ui::widgets::IconButton::new(
                        egui_phosphor::regular::CORNERS_IN,
                        ht::PICK_FIT_VIEW,
                        None,
                    ),
                )
                .clicked()
            {
                pick.reset_view();
            }
            if pick.view.shows_zoom_label() {
                ui.weak(format!("{:.0}%", pick.view.zoom * 100.0));
            }
        });
    });

    let path = catalog.search_area_image_path(&pick.program, &pick.collection);
    let tex = icons.for_path(ui.ctx(), &path);
    let avail = ui.available_width().min(520.0);
    let image_size = match &tex {
        Some(t) => {
            let [tw, th] = t.size();
            Vec2::new(tw as f32, th as f32)
        }
        None => Vec2::new(avail, avail * 0.75),
    };
    let fit = fit_panel(image_size.x, image_size.y);
    let scale = (avail / fit.x).min(1.0);
    let desired = Vec2::new((fit.x * scale).max(160.0), (fit.y * scale).max(120.0));
    let (viewport, resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());

    image_view::handle_scroll_zoom(ui, viewport, image_size, &mut pick.view, resp.hovered());

    let content =
        image_view::image_content_rect(viewport, image_size, pick.view.zoom, pick.view.pan);
    if image_view::handle_middle_pan(ui, &resp, viewport, image_size, &mut pick.view) {
        pick.drag = None;
    } else {
        update_cell_drag(ui, &resp, content, pick);
    }
    let body_font = egui::TextStyle::Body.resolve(ui.style());

    {
        let painter = ui.painter_at(viewport);
        if let Some(tex) = &tex {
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
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(viewport, 0.0, sqyre_ui::theme::tokens().canvas_raised);
            painter.text(
                viewport.center(),
                egui::Align2::CENTER_CENTER,
                "No collection image",
                body_font,
                sqyre_ui::theme::tokens().canvas_label,
            );
        }
        paint_grid_overlay_painter(&painter, content, pick.rows, pick.cols);
        paint_cell_selection_painter(&painter, content, pick.rows, pick.cols, &pick.sel);
    }

    ui.weak(selection_status(&pick.sel));
}

/// Apply a drag rectangle to the snapshot taken when the drag started.
///
/// Recomputed from that snapshot each move, so a drag that grows and then
/// shrinks does not keep cells from the larger preview.
fn preview_selection(drag: &CellDrag, current: (i32, i32)) -> sqyre_domain::CellSelection {
    let mut sel = drag.base.clone();
    let (row, col) = current;
    if drag.add {
        sel.union_rect(drag.anchor.0, drag.anchor.1, row, col);
    } else {
        sel.subtract_rect(drag.anchor.0, drag.anchor.1, row, col);
    }
    sel
}

fn update_cell_drag(
    ui: &egui::Ui,
    resp: &egui::Response,
    content: egui::Rect,
    pick: &mut CollectionCellPick,
) {
    let cell = resp
        .interact_pointer_pos()
        .and_then(|pos| cell_at(content, pick.rows, pick.cols, pos));
    if resp.drag_started() {
        if let Some(cell) = cell {
            let remove = ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
            pick.drag = Some(CellDrag {
                anchor: cell,
                base: pick.sel.clone(),
                add: !remove,
            });
        }
    }
    if resp.drag_started() || resp.dragged() {
        if let (Some(cell), Some(drag)) = (cell, pick.drag.clone()) {
            pick.sel = preview_selection(&drag, cell);
        }
    }
    if resp.drag_stopped() {
        pick.drag = None;
    }
    if resp.clicked() && !resp.dragged() {
        if let Some((row, col)) = cell {
            pick.sel.insert(row, col);
        }
    }
    if resp.secondary_clicked() && !resp.dragged() {
        if let Some((row, col)) = cell {
            pick.sel.remove(row, col);
        }
    }
}

fn selection_status(sel: &sqyre_domain::CellSelection) -> String {
    if sel.is_empty() {
        return "Click or drag to select cells. Right-drag to deselect.".into();
    }
    if sel.len() == 1 {
        let (row, col) = sel.iter().next().unwrap_or((1, 1));
        return format!("Selected cell R{row} C{col}");
    }
    if sel.is_filled_rect() {
        let (r1, c1, r2, c2) = sel.bounding_range().unwrap_or((1, 1, 1, 1));
        return format!("Selected R{r1}–{r2} × C{c1}–{c2}");
    }
    format!("Selected {} cells", sel.len())
}

fn paint_cell_selection_painter(
    painter: &egui::Painter,
    rect: egui::Rect,
    rows: i32,
    cols: i32,
    sel: &sqyre_domain::CellSelection,
) {
    let rows_f = rows.max(1) as f32;
    let cols_f = cols.max(1) as f32;
    let cw = rect.width() / cols_f;
    let ch = rect.height() / rows_f;
    for (row, col) in sel.iter() {
        let sel_rect = egui::Rect::from_min_max(
            egui::pos2(
                rect.left() + (col as f32 - 1.0) * cw,
                rect.top() + (row as f32 - 1.0) * ch,
            ),
            egui::pos2(rect.left() + col as f32 * cw, rect.top() + row as f32 * ch),
        );
        painter.rect_filled(sel_rect, 0.0, tokens().info_tint);
        painter.rect_stroke(
            sel_rect,
            0.0,
            egui::Stroke::new(sqyre_ui::theme::STROKE_FOCUS, tokens().info_line),
            egui::StrokeKind::Inside,
        );
    }
}

fn cell_at(rect: egui::Rect, rows: i32, cols: i32, pos: Pos2) -> Option<(i32, i32)> {
    if !rect.contains(pos) {
        return None;
    }
    let rows = rows.max(1) as f32;
    let cols = cols.max(1) as f32;
    let c = (((pos.x - rect.left()) / rect.width()) * cols).floor() as i32 + 1;
    let r = (((pos.y - rect.top()) / rect.height()) * rows).floor() as i32 + 1;
    Some((r.clamp(1, rows as i32), c.clamp(1, cols as i32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Selection ring must not spill past the cell into the grid gap.
    #[test]
    fn selected_cell_stroke_stays_inside_cell() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 200.0));
            let sel = sqyre_domain::CellSelection::from_range(2, 2, 2, 2);
            paint_cell_selection_painter(ui.painter(), rect, 4, 4, &sel);
        });
        let outside = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke == egui::Stroke::new(sqyre_ui::theme::STROKE_FOCUS, tokens().info_line)
                    && rect.stroke_kind == egui::StrokeKind::Outside
            }
            _ => false,
        });
        assert!(!outside, "collection cell selection stroke painted Outside");
        let inside = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke == egui::Stroke::new(sqyre_ui::theme::STROKE_FOCUS, tokens().info_line)
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        });
        assert!(inside, "expected an Inside selection stroke");
        out.drop_without_applying_deltas();
    }

    #[test]
    fn disjoint_cells_each_stroke_inside() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 200.0));
            let sel = sqyre_domain::CellSelection::parse_suffix("1,1+1,3").unwrap();
            paint_cell_selection_painter(ui.painter(), rect, 4, 4, &sel);
        });
        let inside = out
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => {
                    rect.stroke
                        == egui::Stroke::new(sqyre_ui::theme::STROKE_FOCUS, tokens().info_line)
                        && rect.stroke_kind == egui::StrokeKind::Inside
                }
                _ => false,
            })
            .count();
        assert_eq!(inside, 2, "each selected cell gets its own inside stroke");
        out.drop_without_applying_deltas();
    }

    #[test]
    fn drag_union_keeps_cells_outside_and_shrinks() {
        let mut base = sqyre_domain::CellSelection::default();
        base.insert(1, 1);
        let drag = CellDrag {
            anchor: (2, 2),
            base: base.clone(),
            add: true,
        };
        let wide = preview_selection(&drag, (2, 3));
        assert!(wide.contains(1, 1));
        assert!(wide.contains(2, 2));
        assert!(wide.contains(2, 3));
        let shrunk = preview_selection(&drag, (2, 2));
        assert!(shrunk.contains(1, 1));
        assert!(shrunk.contains(2, 2));
        assert!(!shrunk.contains(2, 3));
    }

    #[test]
    fn right_drag_removes_only_the_rectangle() {
        let base = sqyre_domain::CellSelection::from_range(1, 1, 2, 2);
        let drag = CellDrag {
            anchor: (1, 1),
            base: base.clone(),
            add: false,
        };
        let left = preview_selection(&drag, (2, 1));
        assert!(!left.contains(1, 1));
        assert!(!left.contains(2, 1));
        assert!(left.contains(1, 2));
        assert!(left.contains(2, 2));
    }
}
