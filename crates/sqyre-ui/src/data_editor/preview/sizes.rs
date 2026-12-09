//! Variant names and pixel-size readouts for previews and search areas.

use super::*;

pub(crate) fn variant_name_from_path(path: &std::path::Path, item: &str) -> String {
    sqyre_domain::variant_name_from_path(path, item)
}

pub(crate) fn variant_display_label(name: &str) -> &str {
    if name.is_empty() {
        "(default)"
    } else {
        name
    }
}

pub(crate) fn fit_thumbnail(w: f32, h: f32) -> egui::Vec2 {
    const MAX: f32 = 96.0;
    image_view::fit_in_box_no_upscale(w, h, MAX, MAX)
}

/// Exclusive `[lx, rx) × [ty, by)` size in pixels.
pub(crate) fn exclusive_pixel_size(lx: i32, ty: i32, rx: i32, by: i32) -> Option<(i32, i32)> {
    let (lx, rx) = if lx <= rx { (lx, rx) } else { (rx, lx) };
    let (ty, by) = if ty <= by { (ty, by) } else { (by, ty) };
    let w = rx - lx;
    let h = by - ty;
    (w > 0 && h > 0).then_some((w, h))
}

pub(crate) fn pixel_size_text(w: i32, h: i32) -> String {
    format!("{w}×{h} px")
}

pub(super) fn literal_i32(v: &ScalarValue) -> Option<i32> {
    let s = v.as_display();
    let t = s.trim();
    if t.is_empty() || sqyre_domain::varref::contains(t) {
        return None;
    }
    t.parse()
        .ok()
        .or_else(|| t.parse::<f64>().ok().map(|f| f as i32))
}

pub(crate) fn search_area_pixel_size(sa: &ProgramSearchArea) -> Option<(i32, i32)> {
    exclusive_pixel_size(
        literal_i32(&sa.left_x)?,
        literal_i32(&sa.top_y)?,
        literal_i32(&sa.right_x)?,
        literal_i32(&sa.bottom_y)?,
    )
}

/// First-cell exclusive size for a `rows`×`cols` split of `area_w`×`area_h`.
pub(crate) fn collection_cell_pixel_size(
    area_w: i32,
    area_h: i32,
    rows: i32,
    cols: i32,
) -> Option<(i32, i32)> {
    let (lx, ty, rx, by) =
        sqyre_domain::grid_cell_rect((0, 0, area_w, area_h), rows.max(1), cols.max(1), 1, 1, 1, 1)?;
    exclusive_pixel_size(lx, ty, rx, by)
}

pub(crate) fn area_size_from_opts(
    left: Option<i32>,
    top: Option<i32>,
    right: Option<i32>,
    bottom: Option<i32>,
) -> Option<(i32, i32)> {
    exclusive_pixel_size(left?, top?, right?, bottom?)
}

pub(crate) fn paint_search_area_preview_sizes(
    ui: &egui::Ui,
    viewport: egui::Rect,
    left: Option<i32>,
    top: Option<i32>,
    right: Option<i32>,
    bottom: Option<i32>,
    image_size: egui::Vec2,
) {
    let mut lines = Vec::new();
    if let Some((w, h)) = area_size_from_opts(left, top, right, bottom) {
        lines.push(format!("Area {}", pixel_size_text(w, h)));
    }
    if image_size.x > 0.0 && image_size.y > 0.0 {
        lines.push(format!(
            "Image {}",
            pixel_size_text(image_size.x as i32, image_size.y as i32)
        ));
    }
    paint_preview_size_badge(ui, viewport, &lines);
}

/// Top-right size labels on a framed preview (top-left holds the floating
/// refresh/fit buttons; edge centers hold the coord chips).
pub(super) fn paint_preview_size_badge(ui: &egui::Ui, viewport: egui::Rect, lines: &[String]) {
    if lines.is_empty() || viewport.width() <= 0.0 || viewport.height() <= 0.0 {
        return;
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let painter = ui.painter();
    let mut y = viewport.top() + 6.0;
    let fill = theme::tokens().scrim;
    for line in lines {
        let galley = painter.layout_no_wrap(line.clone(), font.clone(), egui::Color32::WHITE);
        let pad = egui::vec2(4.0, 2.0);
        let size = galley.size() + pad * 2.0;
        let rect = egui::Rect::from_min_size(egui::pos2(viewport.right() - 6.0 - size.x, y), size);
        if !viewport.intersects(rect) {
            continue;
        }
        painter.rect_filled(rect, crate::theme::RADIUS_SM, fill);
        painter.galley(rect.min + pad, galley, egui::Color32::WHITE);
        y += rect.height() + 2.0;
    }
}
