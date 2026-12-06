use eframe::egui;
use sqyre_domain::{KnownVariableNames, ScalarValue};
use sqyre_persist::ProgramSearchArea;
use sqyre_ui::icon_cache::IconCache;
use sqyre_ui::text::elide::single_line_galley;
use sqyre_ui::theme;
use sqyre_ui::widgets::image_view::{self, ImageViewTransform};
use sqyre_validate::EntryValidation;

/// Screen-record arm drawn in the preview floater row. `enabled=false` while a
/// recording is armed — the app is not the click target then; Esc cancels (see
/// `ScreenClickBridge::status_label`).
#[derive(Clone, Copy)]
pub(crate) struct RecordFloater<'a> {
    pub tip: &'a str,
    pub enabled: bool,
}

/// Which floater buttons fired this frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct FloaterClicks {
    /// Refresh — reload the texture / re-capture.
    pub refresh: bool,
    /// Record — arm a screen-click recording.
    pub record: bool,
}

/// Refresh / fit-view / zoom / record floats on one scrim chip at the image's
/// top-left corner. `refresh` hides the button for previews with nothing to
/// reload (atlas); `fit_tip` names the surface ("Fit image in viewport" /
/// "Fit plane in viewport"); `record` appends the screen-record arm.
pub(crate) fn paint_preview_floaters(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    refresh: bool,
    view: Option<&mut ImageViewTransform>,
    fit_tip: &str,
    record: Option<RecordFloater>,
) -> FloaterClicks {
    let side = sqyre_ui::widgets::icon_btn_side(ui);
    let gap = ui.spacing().item_spacing.x;
    let pad = 4.0;
    let zoom_label = view
        .as_deref()
        .filter(|v| v.shows_zoom_label())
        .map(|v| format!("{:.0}%", v.zoom * 100.0));
    let mut row_w = 0.0;
    let mut items: u32 = 0;
    if refresh {
        row_w += side;
        items += 1;
    }
    if view.is_some() {
        row_w += side;
        items += 1;
    }
    if let Some(text) = &zoom_label {
        row_w += ui.fonts_mut(|f| {
            f.layout_no_wrap(
                text.clone(),
                egui::TextStyle::Small.resolve(ui.style()),
                egui::Color32::WHITE,
            )
            .size()
            .x
        });
        items += 1;
    }
    if record.is_some() {
        row_w += side;
        items += 1;
    }
    row_w += gap * items.saturating_sub(1) as f32;
    // Scrim chip keeps the row readable over arbitrary imagery.
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            rect.min + egui::vec2(pad * 0.5, pad * 0.5),
            egui::vec2(row_w + pad, side + pad),
        ),
        egui::CornerRadius::same(sqyre_ui::theme::RADIUS_SM),
        theme::tokens().scrim,
    );
    let mut floats = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(
                rect.min + egui::vec2(pad, pad),
                egui::vec2((rect.width() - pad * 2.0).max(side), side),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let mut clicks = FloaterClicks::default();
    let _gap_y = floats.spacing().item_spacing.y;
    {
        floats.horizontal(|ui| {
            if refresh
                && sqyre_ui::widgets::icon_button(
                    ui,
                    egui_phosphor::regular::ARROW_CLOCKWISE,
                    "Refresh",
                )
                .clicked()
            {
                clicks.refresh = true;
            }
            if let Some(view) = view {
                let enabled = view.needs_reset_button();
                let resp = ui.add_enabled(
                    enabled,
                    sqyre_ui::widgets::IconButton::new(
                        egui_phosphor::regular::CORNERS_IN,
                        fit_tip,
                        None,
                    ),
                );
                if resp.clicked() {
                    view.reset();
                }
                if let Some(text) = &zoom_label {
                    ui.weak(text);
                }
            }
            if let Some(record) = record {
                if sqyre_ui::widgets::record_icon_button(ui, record.tip, record.enabled).clicked() {
                    clicks.record = true;
                }
            }
        });
    };
    clicks
}

#[derive(Clone, Copy)]
pub(crate) enum CardinalEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Coord chip overlaid on a preview edge: sizes to text, Sqyre yellow border,
/// and in number mode a pure integer drags and steps like [`sqyre_ui::widgets::num_entry`].
/// Right-click switches to the variable text entry and stays there.
#[expect(
    clippy::too_many_arguments,
    reason = "chip overlays one preview edge with edit + validation"
)]
pub(crate) fn paint_preview_coord_chip(
    ui: &mut egui::Ui,
    preview: egui::Rect,
    edge: CardinalEdge,
    placeholder: &str,
    value: &mut String,
    known: &KnownVariableNames,
    is_dark: bool,
    validation: &EntryValidation,
    help: &str,
) {
    const PAD_X: f32 = 8.0;
    const MIN_EDIT_W: f32 = 28.0;
    const CHIP_H: f32 = 22.0;
    const STEP_W: f32 = 18.0;
    const GAP: f32 = 2.0;
    const EDGE_PAD: f32 = 6.0;

    let id = ui.id().with(("preview_coord", placeholder));
    let mode_id = id.with("num_or_var_mode");
    let use_var = sqyre_ui::vars::num_or_var::variable_entry(ui, mode_id, value);
    let focused = ui.memory(|m| m.has_focus(id));
    let pure = sqyre_ui::widgets::num_entry::pure_i32(value).filter(|_| !use_var);
    let has_steppers = pure.is_some();

    let font = egui::TextStyle::Body.resolve(ui.style());
    let measure = if value.is_empty() {
        placeholder
    } else {
        value.as_str()
    };
    let galley =
        ui.painter()
            .layout_no_wrap(measure.to_owned(), font.clone(), egui::Color32::WHITE);
    let edit_w = (galley.size().x + PAD_X * 2.0 + if focused { 8.0 } else { 0.0 }).max(MIN_EDIT_W);
    let total_w = if has_steppers {
        edit_w + GAP + STEP_W
    } else {
        edit_w
    };
    let size = egui::vec2(total_w, CHIP_H);
    let center = match edge {
        CardinalEdge::Top => {
            egui::pos2(preview.center().x, preview.top() + EDGE_PAD + CHIP_H * 0.5)
        }
        CardinalEdge::Bottom => egui::pos2(
            preview.center().x,
            preview.bottom() - EDGE_PAD - CHIP_H * 0.5,
        ),
        CardinalEdge::Left => egui::pos2(
            preview.left() + EDGE_PAD + total_w * 0.5,
            preview.center().y,
        ),
        CardinalEdge::Right => egui::pos2(
            preview.right() - EDGE_PAD - total_w * 0.5,
            preview.center().y,
        ),
    };
    let group = egui::Rect::from_center_size(center, size);

    let (edit_rect, step_rect) = if has_steppers {
        let edit = egui::Rect::from_min_size(group.min, egui::vec2(edit_w, CHIP_H));
        let step =
            egui::Rect::from_min_max(egui::pos2(group.right() - STEP_W, group.top()), group.max);
        (edit, Some(step))
    } else {
        (group, None)
    };

    let fill = theme::tokens().scrim;
    let radius = 4.0;
    ui.painter().rect_filled(edit_rect, radius, fill);
    let border = sqyre_ui::vars::pills::entry_validation_stroke(validation)
        .unwrap_or_else(|| egui::Stroke::new(sqyre_ui::theme::STROKE_MARK, theme::tokens().accent));
    ui.painter()
        .rect_stroke(edit_rect, radius, border, egui::StrokeKind::Outside);

    // Use `interact` (not `place`) so overlay chips do not advance the form
    // cursor into the preview — widgets after the panel must stay below it.
    if let (Some(step), Some(n)) = (step_rect, pure) {
        ui.painter().rect_filled(step, radius, fill);
        let mid = step.center().y;
        let up_rect = egui::Rect::from_min_max(step.min, egui::pos2(step.right(), mid));
        let down_rect = egui::Rect::from_min_max(egui::pos2(step.left(), mid), step.max);
        use sqyre_ui::widgets::num_entry::{arrow_step, scroll_steps, step_fires};
        let up = ui
            .interact(up_rect, id.with("increment"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let down = ui
            .interact(down_rect, id.with("decrement"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let m = step_fires(ui, &up) + f64::from(arrow_step(ui, &up, true));
        if m > 0.0 {
            *value = n.saturating_add(m as i32).to_string();
        }
        let m = step_fires(ui, &down) + f64::from(arrow_step(ui, &down, false));
        if m > 0.0 {
            *value = n.saturating_sub(m as i32).to_string();
        }
        let wheel = scroll_steps(ui, id, step);
        if wheel != 0.0 {
            if let Some(cur) = sqyre_ui::widgets::num_entry::pure_i32(value) {
                *value = cur.saturating_add(wheel as i32).to_string();
            }
        }
        sqyre_ui::widgets::num_entry::paint_steppers(ui, step, up_rect, down_rect, &up, &down);
        ui.painter().rect_stroke(
            step,
            radius,
            egui::Stroke::new(sqyre_ui::theme::STROKE_HAIRLINE, theme::tokens().accent),
            egui::StrokeKind::Inside,
        );
    }

    let show_overlay = !focused && !value.is_empty() && sqyre_varref::contains(value.as_str());
    let inner = edit_rect.shrink(3.0);
    let focus_editor = sqyre_ui::vars::num_or_var::take_var_focus(ui, mode_id);

    let resp = if show_overlay {
        let plain_fg = theme::tokens().text_strong;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
        ));
        child.set_min_size(inner.size());
        sqyre_ui::vars::pills::paint_var_ref_content(&mut child, value, known, is_dark, plain_fg);
        let resp = ui.interact(edit_rect, id.with("overlay"), egui::Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::TextEdit,
                true,
                format!("{placeholder} — click to edit"),
            )
        });
        if focus_editor {
            ui.memory_mut(|m| m.request_focus(id));
        }
        resp
    } else if let Some(n) = pure.filter(|_| !focused) {
        // Unfocused pure number: drag to adjust, click to edit.
        let resp = ui.interact(edit_rect, id.with("drag"), egui::Sense::click_and_drag());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::DragValue,
                true,
                format!("{placeholder} — drag to adjust, click to edit"),
            )
        });
        ui.painter().text(
            edit_rect.center(),
            egui::Align2::CENTER_CENTER,
            n.to_string(),
            font,
            theme::tokens().text_strong,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.clicked() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if resp.dragged() {
            let delta = resp.drag_delta().x - resp.drag_delta().y;
            let drag_id = id.with("drag_accum");
            let precise = ui.data_mut(|d| {
                let p = d.get_temp::<f64>(drag_id).unwrap_or(n as f64) + delta as f64;
                d.insert_temp(drag_id, p);
                p
            });
            let next = precise.round() as i32;
            if next != n {
                *value = next.to_string();
            }
        }
        if resp.drag_stopped() {
            ui.data_mut(|d| d.remove_temp::<f64>(id.with("drag_accum")));
        }
        resp
    } else {
        // Manual child layout (same as `ui.place`) so `TextEditOutput` — and
        // therefore `${` / `{` autocomplete — stays reachable.
        let keys = sqyre_ui::vars::pills::var_ref_autocomplete_keys(ui, id);
        let mut edit = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
        ));
        let output = egui::TextEdit::singleline(value)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(placeholder)
            .desired_width(inner.width())
            .show(&mut edit);
        let cursor_char = output.cursor_range.map(|r| r.primary.index.0);
        sqyre_ui::vars::pills::show_var_ref_autocomplete(
            ui,
            id,
            &output.response,
            value,
            cursor_char,
            known,
            keys,
        );
        if focus_editor {
            output.response.request_focus();
        }
        output.response.response
    };

    if show_overlay && resp.clicked() {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let base = sqyre_ui::vars::pills::entry_validation_tip(validation).unwrap_or(help);
    let resp = resp.on_hover_text(sqyre_ui::vars::num_or_var::num_or_var_hover(base));
    if let Some(choice) =
        sqyre_ui::widgets::rect_context_menu(ui, mode_id.with("menu"), group, Some(&resp), |ui| {
            sqyre_ui::vars::num_or_var::num_or_var_menu(
                ui,
                use_var,
                sqyre_ui::vars::num_or_var::non_literal(value),
            )
        })
        .flatten()
    {
        sqyre_ui::vars::num_or_var::apply_num_or_var_choice(ui, mode_id, value, None, choice);
    }
}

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

fn literal_i32(v: &ScalarValue) -> Option<i32> {
    let s = v.as_display();
    let t = s.trim();
    if t.is_empty() || sqyre_varref::contains(t) {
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
fn paint_preview_size_badge(ui: &egui::Ui, viewport: egui::Rect, lines: &[String]) {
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
        painter.rect_filled(rect, sqyre_ui::theme::RADIUS_SM, fill);
        painter.galley(rect.min + pad, galley, egui::Color32::WHITE);
        y += rect.height() + 2.0;
    }
}

/// 1px dim gold border around a Data Editor image preview.
pub(crate) fn paint_preview_frame(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_stroke(
        rect,
        0.0,
        theme::tokens().frame_stroke(),
        egui::StrokeKind::Inside,
    );
}

/// Centered `⊗` for a failed preview, with `err` on hover, press, or tap.
///
/// The tip is anchored to the icon, not the whole preview. A tooltip hung off
/// the panel is placed under it, which is off the bottom of a phone. The icon
/// senses clicks so a finger press counts — a hover-only widget is not hovered
/// while the finger is down, and the tip closes again on release.
pub(crate) fn attach_preview_error_icon(ui: &mut egui::Ui, rect: egui::Rect, err: &str) {
    sqyre_ui::theme::paint_text_centered(
        ui,
        rect,
        egui_phosphor::regular::X_CIRCLE,
        egui::FontId::proportional(ui.text_style_height(&egui::TextStyle::Heading)),
        sqyre_ui::theme::tokens().danger,
    );
    // Row height (`interact_size.y`) is shorter than a finger. The icon sits in
    // empty preview space, so the hit uses the wider interact axis.
    let hit = ui
        .style()
        .spacing
        .interact_size
        .max_elem()
        .min(rect.width())
        .min(rect.height())
        .max(1.0);
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(hit));
    let resp = ui.interact(
        icon_rect,
        ui.id().with(("preview_error_icon", err)),
        egui::Sense::CLICK,
    );
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, enabled, err));
    sqyre_ui::widgets::controls::reveal_status_tip(ui, &resp, err);
}

pub(crate) fn show_file_hover(
    ui: &mut egui::Ui,
    response: &egui::Response,
    icons: &mut IconCache,
    path: &std::path::Path,
    label: &str,
) {
    if !response.hovered() {
        return;
    }
    match icons.for_path(ui.ctx(), path) {
        Some(tex) => {
            response.clone().on_hover_ui(|ui| {
                let [tw, th] = tex.size();
                // Cap at the visible bound so the image never paints past the
                // tooltip edge on narrow hosts (tooltips do not clip children).
                let size = image_view::fit_in_box_no_upscale(
                    tw as f32,
                    th as f32,
                    FIT_PANEL_MAX_W.min(sqyre_ui::layout::visible_content_width(ui)),
                    FIT_PANEL_MAX_H,
                );
                image_view::add_checkered_image(
                    ui,
                    &tex,
                    size,
                    egui::Sense::hover(),
                    0.0,
                    image_view::CheckerboardEdge::Outset,
                );
                ui.label(label);
            });
        }
        None => {
            response.clone().on_hover_text(label);
        }
    }
}

const FIT_PANEL_MAX_W: f32 = 340.0;
const FIT_PANEL_MAX_H: f32 = 240.0;

pub(crate) fn fit_panel(w: f32, h: f32) -> egui::Vec2 {
    image_view::fit_in_box_no_upscale(w, h, FIT_PANEL_MAX_W, FIT_PANEL_MAX_H)
}

pub(crate) fn paint_grid_overlay_painter(
    painter: &egui::Painter,
    rect: egui::Rect,
    rows: i32,
    cols: i32,
) {
    if !rect.is_positive() {
        return;
    }
    // Cell lines are the marker on a collection / disk preview. Blink them
    // like a caret so the grid reads against a busy image.
    if !image_view::preview_marker_blink_on(painter.ctx()) {
        return;
    }
    let rows = rows.max(1) as f32;
    let cols = cols.max(1) as f32;
    let stroke = egui::Stroke::new(sqyre_ui::theme::STROKE_HAIRLINE, theme::tokens().danger);
    for i in 1..rows as i32 {
        let y = rect.top() + rect.height() * (i as f32) / rows;
        painter.hline(rect.x_range(), y, stroke);
    }
    for i in 1..cols as i32 {
        let x = rect.left() + rect.width() * (i as f32) / cols;
        painter.vline(x, rect.y_range(), stroke);
    }
    painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Outside);
}

/// Per-monitor `(x, y, w, h)` in virtual-desktop coordinates for the atlas plane.
/// Catalog layout first so monitor boxes match [`sqyre_persist::ProgramCatalog::resolve_search_area`].
fn atlas_monitor_rects(catalog: sqyre_persist::CatalogView<'_>) -> Vec<(i32, i32, i32, i32)> {
    let cached = catalog.monitor_rects();
    if !cached.is_empty() {
        return cached.to_vec();
    }
    #[cfg(feature = "native-runtime")]
    {
        let preferred: Vec<_> = crate::native_capture::preferred_rects()
            .into_iter()
            .map(|r| (r.x, r.y, r.w, r.h))
            .collect();
        if !preferred.is_empty() {
            return preferred;
        }
        if let Ok(Some(mut capturer)) = crate::native_capture::try_open_shared_run() {
            use sqyre_ports::ScreenCapturer;
            // Sizes only: place primary at virtual origin, others to the right.
            if let Ok(sizes) = capturer.monitor_sizes() {
                let (ox, oy) = capturer
                    .virtual_bounds()
                    .map(|vb| (vb.x, vb.y))
                    .unwrap_or((0, 0));
                let laid = layout_monitors_ltr(ox, oy, &sizes);
                if !laid.is_empty() {
                    return laid;
                }
            }
            if let Ok(vb) = capturer.virtual_bounds() {
                if vb.w > 0 && vb.h > 0 {
                    return vec![(vb.x, vb.y, vb.w, vb.h)];
                }
            }
        }
    }
    // Catalog resolution key (`"{w}x{h}"`) as a single primary monitor at origin.
    let key = catalog.resolution_key();
    if let Some((w, h)) = key.split_once('x') {
        if let (Ok(w), Ok(h)) = (w.parse::<i32>(), h.parse::<i32>()) {
            if w > 0 && h > 0 {
                return vec![(0, 0, w, h)];
            }
        }
    }
    vec![(0, 0, 1920, 1080)]
}

#[cfg(feature = "native-runtime")]
fn layout_monitors_ltr(ox: i32, oy: i32, sizes: &[(i32, i32)]) -> Vec<(i32, i32, i32, i32)> {
    let mut x = ox;
    let mut out = Vec::new();
    for &(w, h) in sizes {
        if w > 0 && h > 0 {
            out.push((x, oy, w, h));
            x = x.saturating_add(w);
        }
    }
    out
}

/// Desktop extent: union of monitors and collection member bounds.
fn atlas_plane_desktop_bounds(
    monitors: &[(i32, i32, i32, i32)],
    member_bounds: &[(i32, i32, i32, i32)],
) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for &(x, y, w, h) in monitors {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x.saturating_add(w));
        max_y = max_y.max(y.saturating_add(h));
    }
    for &(lx, ty, rx, by) in member_bounds {
        min_x = min_x.min(lx);
        min_y = min_y.min(ty);
        max_x = max_x.max(rx);
        max_y = max_y.max(by);
    }
    if min_x >= max_x || min_y >= max_y {
        (0, 0, 1920, 1080)
    } else {
        (min_x, min_y, max_x, max_y)
    }
}

/// Right-click action on one atlas collection, in the member list or on the plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtlasMemberMenuAction {
    Edit,
    ToggleEnabled,
    Delete,
}

/// Menu shared by an atlas member row and a collection rectangle on the plane.
pub(crate) fn atlas_member_menu(ui: &mut egui::Ui, enabled: bool) -> Option<AtlasMemberMenuAction> {
    if ui.add_enabled(true, egui::Button::new("Edit")).clicked() {
        return Some(AtlasMemberMenuAction::Edit);
    }
    let toggle = if enabled {
        crate::tree_chrome::MENU_DISABLE
    } else {
        crate::tree_chrome::MENU_ENABLE
    };
    if ui.add_enabled(true, egui::Button::new(toggle)).clicked() {
        return Some(AtlasMemberMenuAction::ToggleEnabled);
    }
    if sqyre_ui::widgets::menu_item_danger(ui, "Delete", true) {
        return Some(AtlasMemberMenuAction::Delete);
    }
    None
}

/// One draft member passed into the atlas plane.
pub(crate) struct AtlasPreviewMember<'a> {
    pub name: &'a str,
    pub kind: sqyre_domain::AtlasMemberKind,
    pub enabled: bool,
}

fn member_ref(program: &str, name: &str) -> sqyre_domain::CoordinateRef {
    if program.is_empty() {
        sqyre_domain::CoordinateRef(name.to_string())
    } else {
        sqyre_domain::CoordinateRef(format!(
            "{program}{}{name}",
            sqyre_domain::PROGRAM_DELIMITER
        ))
    }
}

fn enabled_layout_nodes(
    nodes: &[sqyre_domain::AtlasNode],
    disabled: &[sqyre_domain::AtlasMemberId],
) -> Vec<sqyre_domain::AtlasNode> {
    nodes
        .iter()
        .filter(|node| !disabled.iter().any(|id| id == &node.member))
        .cloned()
        .collect()
}

/// Atlas-tab plane preview: monitor rectangles, collection capture images,
/// grids, and derived neighbor arrows.
///
/// Disabled members stay on the plane but are left out of [`AtlasLayout`], so
/// neighbor arrows connect around them. Returns a right-click menu pick.
pub(crate) fn paint_zoomable_atlas_preview(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    catalog: sqyre_persist::CatalogView<'_>,
    program: &str,
    members: &[AtlasPreviewMember<'_>],
    view: &mut ImageViewTransform,
) -> Option<(String, sqyre_domain::AtlasMemberKind, AtlasMemberMenuAction)> {
    use sqyre_domain::{
        assemble_atlas_nodes, AtlasLayout, AtlasMemberId, AtlasMemberKind, AtlasMemberResolveError,
        Macro, NavDir,
    };

    sqyre_ui::layout::section_separator(ui);
    sqyre_ui::help::tip(
        ui.label(egui::RichText::new("Atlas plane").strong()),
        sqyre_ui::help::DE_ATLAS_PLANE,
    );

    let empty_macro = Macro::new("", 0, vec![]);
    let ids: Vec<AtlasMemberId> = members
        .iter()
        .map(|member| AtlasMemberId {
            name: member.name.to_string(),
            kind: member.kind,
        })
        .collect();
    let disabled: Vec<AtlasMemberId> = members
        .iter()
        .filter(|member| !member.enabled)
        .map(|member| AtlasMemberId {
            name: member.name.to_string(),
            kind: member.kind,
        })
        .collect();
    let (nodes, faults) = assemble_atlas_nodes(
        &ids,
        |member| match member.kind {
            AtlasMemberKind::Point => Ok((1, 1)),
            AtlasMemberKind::SearchArea => {
                let r = member_ref(program, &member.name);
                let sa = catalog
                    .lookup_search_area(&r, catalog.resolution_key())
                    .map_err(|e| AtlasMemberResolveError::new(e.to_string()))?;
                Ok((sa.rows.max(1), sa.cols.max(1)))
            }
        },
        |member| {
            let r = member_ref(program, &member.name);
            match member.kind {
                AtlasMemberKind::SearchArea => catalog
                    .resolve_search_area(&r, &empty_macro)
                    .map_err(|e| AtlasMemberResolveError::new(e.to_string())),
                AtlasMemberKind::Point => {
                    let (x, y) = catalog
                        .resolve_point(&r, &empty_macro)
                        .map_err(|e| AtlasMemberResolveError::new(e.to_string()))?;
                    Ok((x, y, x.saturating_add(1), y.saturating_add(1)))
                }
            }
        },
    );
    let unresolved: Vec<String> = faults
        .iter()
        .map(|fault| format!("{} {}", fault.member().kind.label(), fault.name()))
        .collect();

    if !unresolved.is_empty() {
        sqyre_ui::widgets::warn_icon(ui, &format!("Unresolved: {}", unresolved.join(", ")));
    }
    if nodes.is_empty() {
        sqyre_ui::widgets::empty_state(
            ui,
            "No resolvable search areas or points to preview",
            None,
            None,
            None,
        );
        return None;
    }

    let monitors = atlas_monitor_rects(catalog);
    let member_bounds: Vec<_> = nodes.iter().map(|n| n.bounds).collect();
    let (min_x, min_y, max_x, max_y) = atlas_plane_desktop_bounds(&monitors, &member_bounds);
    // Arrows use enabled collections only. Disabled rectangles are still painted below.
    let layout = AtlasLayout::new(enabled_layout_nodes(&nodes, &disabled));
    let plane_w = (max_x - min_x).max(1) as f32;
    let plane_h = (max_y - min_y).max(1) as f32;
    let image_size = egui::vec2(plane_w, plane_h);

    // Prefetch collection capture textures so handles stay alive for painting.
    let textures: Vec<Option<egui::TextureHandle>> = nodes
        .iter()
        .map(|n| {
            if n.member.kind != sqyre_domain::AtlasMemberKind::SearchArea {
                return None;
            }
            let path = catalog.search_area_image_path(program, &n.member.name);
            icons.for_path(ui.ctx(), path.as_path())
        })
        .collect();

    // Match `panel_viewport_size`: slack both axes so a fill-width plane inside
    // show_dialog_scroll_mod does not trip a purposeless H-bar (egui ceil compare).
    const MIN_W: f32 = 160.0;
    const MIN_H: f32 = 160.0;
    const FILL_SLACK: f32 = 1.0;
    let avail_w = ui.available_width();
    let desired_w = if avail_w < MIN_W {
        MIN_W
    } else {
        (avail_w - FILL_SLACK).max(MIN_W)
    };
    let avail_h = ui.available_height();
    let desired_h = if avail_h < MIN_H {
        MIN_H
    } else {
        (avail_h - FILL_SLACK).max(MIN_H)
    };
    let desired = egui::vec2(desired_w, desired_h);
    let (viewport, resp) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());
    image_view::handle_scroll_zoom(ui, viewport, image_size, view, resp.hovered());
    let content = image_view::image_content_rect(viewport, image_size, view.zoom, view.pan);

    let to_screen = |x: i32, y: i32| -> egui::Pos2 {
        let nx = (x - min_x) as f32 / plane_w;
        let ny = (y - min_y) as f32 / plane_h;
        egui::pos2(
            content.left() + nx * content.width(),
            content.top() + ny * content.height(),
        )
    };

    let small = egui::TextStyle::Small.resolve(ui.style());
    {
        let painter = ui.painter_at(viewport);
        painter.rect_filled(viewport, 0.0, theme::tokens().canvas);

        // One rectangle per monitor with identity + size label.
        let mon_fill = theme::tokens().canvas_raised;
        let mon_stroke = theme::tokens().monitor_stroke();
        let label_color = theme::tokens().canvas_label;
        for (i, &(mx, my, mw, mh)) in monitors.iter().enumerate() {
            let rect = egui::Rect::from_min_max(
                to_screen(mx, my),
                to_screen(mx.saturating_add(mw), my.saturating_add(mh)),
            );
            painter.rect_filled(rect, 0.0, mon_fill);
            painter.rect_stroke(rect, 0.0, mon_stroke, egui::StrokeKind::Outside);
            let label = format!("Monitor {} — {mw}×{mh}", i + 1);
            let galley = single_line_galley(
                ui,
                &label,
                small.clone(),
                label_color,
                (rect.width() - 10.0).max(0.0),
            );
            let chip =
                egui::Rect::from_center_size(rect.center(), galley.size() + egui::vec2(10.0, 4.0));
            painter.rect_filled(
                chip,
                sqyre_ui::theme::RADIUS_SM,
                theme::tokens().scrim_label,
            );
            painter.galley(chip.min + egui::vec2(5.0, 2.0), galley.clone(), label_color);
            if galley.elided {
                ui.interact(
                    chip,
                    resp.id.with(("monitor_label", i)),
                    egui::Sense::hover(),
                )
                .on_hover_text(label);
            }
        }

        let fill = theme::tokens().info_tint;
        let enabled_stroke =
            egui::Stroke::new(sqyre_ui::theme::STROKE_MARK, theme::tokens().info_line);
        let disabled_stroke = egui::Stroke::new(
            sqyre_ui::theme::STROKE_MARK,
            theme::tokens()
                .info_line
                .gamma_multiply(crate::tree_chrome::DISABLED_ROW_OPACITY),
        );
        let arrow = egui::Stroke::new(sqyre_ui::theme::STROKE_FOCUS, theme::tokens().accent);
        let mut picked = None;

        for (i, node) in nodes.iter().enumerate() {
            let enabled = !disabled.iter().any(|id| id == &node.member);
            let (lx, ty, rx, by) = node.bounds;
            let is_point = node.member.kind == sqyre_domain::AtlasMemberKind::Point;
            let rect = if is_point {
                let center = to_screen((lx + rx) / 2, (ty + by) / 2);
                egui::Rect::from_center_size(center, egui::vec2(14.0, 14.0))
            } else {
                egui::Rect::from_min_max(to_screen(lx, ty), to_screen(rx, by))
            };
            let tint = if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_white_alpha(
                    (crate::tree_chrome::DISABLED_ROW_OPACITY * 255.0) as u8,
                )
            };
            if is_point {
                painter.circle_filled(
                    rect.center(),
                    5.0,
                    if enabled {
                        theme::tokens().accent
                    } else {
                        theme::tokens()
                            .accent
                            .gamma_multiply(crate::tree_chrome::DISABLED_ROW_OPACITY)
                    },
                );
            } else if let Some(Some(tex)) = textures.get(i) {
                image_view::paint_checkerboard(
                    &painter,
                    rect,
                    0.0,
                    image_view::CheckerboardEdge::Outset,
                );
                painter.image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            } else {
                painter.rect_filled(
                    rect,
                    sqyre_ui::theme::RADIUS_XS,
                    fill.gamma_multiply(if enabled {
                        1.0
                    } else {
                        crate::tree_chrome::DISABLED_ROW_OPACITY
                    }),
                );
            }
            painter.rect_stroke(
                rect,
                sqyre_ui::theme::RADIUS_XS,
                if enabled {
                    enabled_stroke
                } else {
                    disabled_stroke
                },
                egui::StrokeKind::Outside,
            );
            if enabled && !is_point {
                paint_grid_overlay_painter(&painter, rect, node.rows, node.cols);
            }
            // Label with a small dark chip so it stays readable over capture images.
            let label_pos = egui::pos2(rect.left() + 4.0, rect.top() + 4.0);
            let label = node.member.name.clone();
            let label_color = theme::tokens().text_strong.gamma_multiply(if enabled {
                1.0
            } else {
                crate::tree_chrome::DISABLED_ROW_OPACITY
            });
            let galley = single_line_galley(
                ui,
                &label,
                small.clone(),
                label_color,
                (rect.width() - 6.0).max(0.0),
            );
            let chip = egui::Rect::from_min_size(label_pos, galley.size() + egui::vec2(6.0, 2.0));
            painter.rect_filled(
                chip,
                sqyre_ui::theme::RADIUS_XS,
                theme::tokens().scrim_label,
            );
            painter.galley(
                label_pos + egui::vec2(3.0, 1.0),
                galley.clone(),
                label_color,
            );
            if galley.elided {
                ui.interact(
                    chip,
                    resp.id.with((
                        "member_label",
                        node.member.kind.as_str(),
                        node.member.name.as_str(),
                    )),
                    egui::Sense::hover(),
                )
                .on_hover_text(label);
            }
            let hit = rect.intersect(viewport);
            if hit.is_positive() {
                let anchor = ui.interact(
                    hit,
                    resp.id.with((
                        "atlas_plane_member",
                        node.member.kind.as_str(),
                        node.member.name.as_str(),
                    )),
                    egui::Sense::hover(),
                );
                let a11y = if enabled {
                    node.member.name.clone()
                } else {
                    format!("{} (disabled)", node.member.name)
                };
                anchor.clone().widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Label, true, a11y.clone())
                });
                let menu_id = resp.id.with((
                    "atlas_plane_menu",
                    node.member.kind.as_str(),
                    node.member.name.as_str(),
                ));
                if let Some(action) =
                    sqyre_ui::widgets::rect_context_menu(ui, menu_id, hit, Some(&anchor), |ui| {
                        atlas_member_menu(ui, enabled)
                    })
                    .flatten()
                {
                    picked = Some((node.member.name.clone(), node.member.kind, action));
                }
            }
        }

        for (i, node) in layout.nodes().iter().enumerate() {
            for (dir, dest) in layout.neighbor_links(i) {
                let Some(dest_node) = layout.nodes().get(dest) else {
                    continue;
                };
                let (al, at, ar, ab) = node.bounds;
                let (bl, bt, br, bb) = dest_node.bounds;
                let (from, to) = match dir {
                    NavDir::Right => (to_screen(ar, (at + ab) / 2), to_screen(bl, (bt + bb) / 2)),
                    NavDir::Left => (to_screen(al, (at + ab) / 2), to_screen(br, (bt + bb) / 2)),
                    NavDir::Down => (to_screen((al + ar) / 2, ab), to_screen((bl + br) / 2, bt)),
                    NavDir::Up => (to_screen((al + ar) / 2, at), to_screen((bl + br) / 2, bb)),
                };
                painter.line_segment([from, to], arrow);
                let v = to - from;
                let len = v.length().max(1.0);
                let dir_v = v / len;
                let perp = egui::vec2(-dir_v.y, dir_v.x);
                let tip = to;
                let base = to - dir_v * 8.0;
                painter.line_segment([tip, base + perp * 4.0], arrow);
                painter.line_segment([tip, base - perp * 4.0], arrow);
            }
        }

        paint_preview_frame(&painter, viewport);
        let _ = image_view::handle_pan_drag(&resp, viewport, image_size, view);
        paint_preview_floaters(
            ui,
            viewport,
            false,
            Some(view),
            "Fit plane in viewport",
            None,
        );
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::ScalarValue;

    #[test]
    fn enabled_layout_omits_disabled_members() {
        use sqyre_domain::{AtlasMemberId, AtlasNode};

        let nodes = vec![
            AtlasNode {
                member: AtlasMemberId::search_area("Bag"),
                bounds: (0, 0, 10, 10),
                rows: 1,
                cols: 1,
            },
            AtlasNode {
                member: AtlasMemberId::point("Gear"),
                bounds: (20, 0, 21, 10),
                rows: 1,
                cols: 1,
            },
        ];
        let disabled = vec![AtlasMemberId::point("Gear")];
        let enabled = enabled_layout_nodes(&nodes, &disabled);
        assert_eq!(
            enabled
                .iter()
                .map(|node| node.member.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Bag"]
        );
    }

    #[test]
    fn exclusive_pixel_size_normalizes_corners() {
        assert_eq!(exclusive_pixel_size(10, 20, 110, 80), Some((100, 60)));
        assert_eq!(exclusive_pixel_size(110, 80, 10, 20), Some((100, 60)));
        assert_eq!(exclusive_pixel_size(10, 20, 10, 80), None);
        assert_eq!(exclusive_pixel_size(10, 20, 110, 20), None);
    }

    #[test]
    fn search_area_pixel_size_skips_variables() {
        let mut sa = ProgramSearchArea {
            name: "Box".into(),
            monitor: 1,
            left_x: ScalarValue::Int(10),
            top_y: ScalarValue::Int(20),
            right_x: ScalarValue::Int(110),
            bottom_y: ScalarValue::Int(80),
            rows: 1,
            cols: 1,
        };
        assert_eq!(search_area_pixel_size(&sa), Some((100, 60)));
        sa.right_x = ScalarValue::String("{w}".into());
        assert_eq!(search_area_pixel_size(&sa), None);
    }

    #[test]
    fn pixel_size_text_format() {
        assert_eq!(pixel_size_text(96, 32), "96×32 px");
    }

    #[test]
    fn collection_cell_splits_area() {
        assert_eq!(collection_cell_pixel_size(100, 60, 2, 2), Some((50, 30)));
        assert_eq!(collection_cell_pixel_size(100, 60, 3, 2), Some((50, 20)));
    }

    /// Chip −/+ live in one column at the chip's right edge — increment over
    /// decrement — matching the `num_entry` steppers elsewhere in the app.
    #[test]
    fn chip_steppers_stack_at_the_right_edge() {
        use egui_kittest::kittest::Queryable;

        let preview = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(160.0, 60.0));
        let mut h = egui_kittest::Harness::builder()
            .with_size([240.0, 120.0])
            .build_ui_state(
                move |ui, v: &mut String| {
                    paint_preview_coord_chip(
                        ui,
                        preview,
                        CardinalEdge::Top,
                        "left",
                        v,
                        &KnownVariableNames::default(),
                        true,
                        &EntryValidation::default(),
                        "",
                    );
                },
                "960".to_owned(),
            );
        h.run_steps(2);
        let inc = h.get_by_label("Increment").rect();
        let dec = h.get_by_label("Decrement").rect();
        // Stacked in a shared column on the right half of the chip.
        assert!((inc.left() - dec.left()).abs() < 0.5, "{inc:?} vs {dec:?}");
        assert!(
            (inc.right() - dec.right()).abs() < 0.5,
            "{inc:?} vs {dec:?}"
        );
        assert!((inc.bottom() - dec.top()).abs() < 0.5, "{inc:?} vs {dec:?}");
        assert!(inc.left() > preview.center().x, "{inc:?} not on the right");
        // Top half increments, bottom half decrements.
        h.get_by_label("Increment").click();
        h.run_steps(2);
        assert_eq!(h.state().as_str(), "961");
        h.get_by_label("Decrement").click();
        h.get_by_label("Decrement").click();
        h.run_steps(2);
        assert_eq!(h.state().as_str(), "959");
    }

    #[test]
    fn chip_wheel_over_the_stepper_changes_the_number() {
        use egui_kittest::kittest::Queryable;

        let preview = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(160.0, 60.0));
        let mut h = egui_kittest::Harness::builder()
            .with_size([240.0, 120.0])
            .build_ui_state(
                move |ui, v: &mut String| {
                    paint_preview_coord_chip(
                        ui,
                        preview,
                        CardinalEdge::Top,
                        "left",
                        v,
                        &KnownVariableNames::default(),
                        true,
                        &EntryValidation::default(),
                        "",
                    );
                },
                "960".to_owned(),
            );
        h.run_steps(2);
        let inc = h.get_by_label("Increment").rect().center();
        h.hover_at(inc);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
        assert_eq!(h.state().as_str(), "961");
        let number = h
            .get_by_label("left — drag to adjust, click to edit")
            .rect()
            .center();
        h.hover_at(number);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
        assert_eq!(
            h.state().as_str(),
            "961",
            "the number text is not the incrementer"
        );
    }

    /// Right-click Variable keeps the text entry after the chip loses focus,
    /// instead of falling back to the integer drag.
    #[test]
    fn chip_right_click_sticks_on_variable_text() {
        use egui_kittest::kittest::Queryable;

        let preview = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(160.0, 60.0));
        let mut h = egui_kittest::Harness::builder()
            .with_size([240.0, 160.0])
            .build_ui_state(
                move |ui, v: &mut String| {
                    paint_preview_coord_chip(
                        ui,
                        preview,
                        CardinalEdge::Top,
                        "left",
                        v,
                        &KnownVariableNames::default(),
                        true,
                        &EntryValidation::default(),
                        "",
                    );
                },
                "960".to_owned(),
            );
        h.run_steps(2);
        let at = h
            .get_by_label("left — drag to adjust, click to edit")
            .rect()
            .center();
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        h.get_by_label("Variable").click();
        h.run_steps(2);
        assert_eq!(h.state().as_str(), "960");
        assert!(h.query_all_by_label("Increment").next().is_none());
        h.hover_at(egui::pos2(200.0, 140.0));
        h.run_steps(1);
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: egui::pos2(200.0, 140.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        assert_eq!(h.state().as_str(), "960");
        assert!(
            h.query_all_by_label("Increment").next().is_none(),
            "variable mode sticks after the chip loses focus"
        );
        assert!(h
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .is_some());
    }

    #[test]
    fn collection_grid_blinks_off_like_a_cursor() {
        let color = theme::tokens().danger;
        let count_at = |time: f64| {
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 160.0));
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 80.0));
                    paint_grid_overlay_painter(ui.painter(), rect, 2, 2);
                },
            );
            let n = marker_shapes(&out.shapes, color);
            out.drop_without_applying_deltas();
            n
        };
        // Border plus one row line and one column line.
        assert_eq!(count_at(0.0), 3);
        assert_eq!(count_at(0.6), 0);
        assert_eq!(count_at(1.1), 3);
    }

    fn marker_shapes(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> usize {
        fn walk(shape: &egui::Shape, color: egui::Color32) -> usize {
            match shape {
                egui::Shape::Vec(v) => v.iter().map(|s| walk(s, color)).sum(),
                egui::Shape::LineSegment { stroke, .. } if stroke.color == color => 1,
                egui::Shape::Rect(r) if r.stroke.color == color && r.stroke.width > 0.0 => 1,
                _ => 0,
            }
        }
        shapes.iter().map(|c| walk(&c.shape, color)).sum()
    }

    /// Collections form: saved capture is an image-icon hover tip (not a panel).
    #[test]
    fn collection_image_file_hover_tip_does_not_ratchet() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bag.png");
        {
            let img = image::RgbaImage::from_pixel(32, 24, image::Rgba([10, 20, 30, 255]));
            img.save(&path).expect("write png");
        }
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| {
            style.interaction.tooltip_delay = 0.0;
            style.interaction.tooltip_grace_time = 0.0;
        });
        let mut icons = IconCache::new();
        let cell = egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(24.0, 24.0));
        let needle = "Game~Bag";
        let mut widths = Vec::new();
        for frame in 0..10 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(1024.0, 768.0),
                )),
                time: Some(frame as f64 * 0.25),
                predicted_dt: 0.25,
                events: if frame == 0 {
                    vec![egui::Event::PointerMoved(cell.center())]
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let resp = ui.put(cell, egui::Button::new(egui_phosphor::regular::IMAGE));
                show_file_hover(ui, &resp, &mut icons, &path, needle);
            });
            let tip_w = out.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text().contains("Game") => Some(t.galley.size().x),
                _ => None,
            });
            if let Some(w) = tip_w {
                widths.push(w);
            }
            out.drop_without_applying_deltas();
        }
        assert!(
            widths.len() >= 2,
            "collection image tip never opened ({})",
            widths.len()
        );
        let (first, last) = (widths[0], *widths.last().unwrap());
        assert!(
            (last - first).abs() <= 1.0,
            "collection image tip width ratcheted: {first:.1} -> {last:.1} ({widths:?})"
        );
    }
}
