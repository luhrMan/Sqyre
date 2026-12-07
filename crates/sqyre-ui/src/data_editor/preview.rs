use crate::icons::cache::IconCache;
use crate::paint_ctx::VarScope;
use crate::text::elide::single_line_galley;
use crate::theme;
use crate::vars::VarTheme;
use crate::widgets::image_view::{self, ImageViewTransform};
use crate::widgets::pill::{paint_pill_galley, pill_size, PILL_PAD};
use sqyre_domain::ScalarValue;
use sqyre_persist::ProgramSearchArea;
use sqyre_validate::validate_numeric_expression;

mod sizes;
pub(crate) use sizes::*;
mod atlas;
pub(crate) use atlas::*;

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
    let side = crate::widgets::icon_btn_side(ui);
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
        egui::CornerRadius::same(crate::theme::RADIUS_SM),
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
                && ui
                    .add(crate::widgets::Button::icon(
                        egui_phosphor::regular::ARROW_CLOCKWISE,
                        "Refresh",
                    ))
                    .clicked()
            {
                clicks.refresh = true;
            }
            if let Some(view) = view {
                let enabled = view.needs_reset_button();
                let resp = ui.add_enabled(
                    enabled,
                    crate::widgets::Button::icon(egui_phosphor::regular::CORNERS_IN, fit_tip),
                );
                if resp.clicked() {
                    view.reset();
                }
                if let Some(text) = &zoom_label {
                    ui.weak(text);
                }
            }
            if let Some(record) = record {
                if ui
                    .add_enabled(record.enabled, crate::widgets::Button::record(record.tip))
                    .clicked()
                {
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
/// and in number mode a pure integer drags and steps like [`crate::widgets::num_entry`].
/// Right-click switches to the variable text entry and stays there. The border
/// shows `value` validated as a numeric expression in `vars.active_macro`.
pub(crate) fn paint_preview_coord_chip(
    ui: &mut egui::Ui,
    preview: egui::Rect,
    edge: CardinalEdge,
    placeholder: &str,
    value: &mut String,
    vars: VarScope<'_>,
    help: &str,
) {
    let VarTheme {
        known_vars: known,
        is_dark,
    } = vars.theme;
    let validation = &validate_numeric_expression(value, vars.active_macro);
    const PAD_X: f32 = 8.0;
    const MIN_EDIT_W: f32 = 28.0;
    const CHIP_H: f32 = 22.0;
    const STEP_W: f32 = 18.0;
    const GAP: f32 = 2.0;
    const EDGE_PAD: f32 = 6.0;

    let id = ui.id().with(("preview_coord", placeholder));
    let mode_id = id.with("num_or_var_mode");
    let use_var = crate::vars::num_or_var::variable_entry(ui, mode_id, value);
    let focused = ui.memory(|m| m.has_focus(id));
    let pure = crate::widgets::num_entry::pure_i32(value).filter(|_| !use_var);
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
    let border = crate::vars::pills::entry_validation_stroke(validation)
        .unwrap_or_else(|| egui::Stroke::new(crate::theme::STROKE_MARK, theme::tokens().accent));
    ui.painter()
        .rect_stroke(edit_rect, radius, border, egui::StrokeKind::Outside);

    // Use `interact` (not `place`) so overlay chips do not advance the form
    // cursor into the preview — widgets after the panel must stay below it.
    if let (Some(step), Some(n)) = (step_rect, pure) {
        ui.painter().rect_filled(step, radius, fill);
        let mid = step.center().y;
        let up_rect = egui::Rect::from_min_max(step.min, egui::pos2(step.right(), mid));
        let down_rect = egui::Rect::from_min_max(egui::pos2(step.left(), mid), step.max);
        use crate::widgets::num_entry::{arrow_step, scroll_steps, step_fires};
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
            if let Some(cur) = crate::widgets::num_entry::pure_i32(value) {
                *value = cur.saturating_add(wheel as i32).to_string();
            }
        }
        crate::widgets::num_entry::paint_steppers(ui, step, up_rect, down_rect, &up, &down);
        ui.painter().rect_stroke(
            step,
            radius,
            egui::Stroke::new(crate::theme::STROKE_HAIRLINE, theme::tokens().accent),
            egui::StrokeKind::Inside,
        );
    }

    let show_overlay = !focused && !value.is_empty() && sqyre_varref::contains(value.as_str());
    let inner = edit_rect.shrink(3.0);
    let focus_editor = crate::vars::num_or_var::take_var_focus(ui, mode_id);

    let resp = if show_overlay {
        let plain_fg = theme::tokens().text_strong;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
        ));
        child.set_min_size(inner.size());
        crate::vars::pills::paint_var_ref_content(&mut child, value, known, is_dark, plain_fg);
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
        let keys = crate::vars::pills::var_ref_autocomplete_keys(ui, id);
        let mut edit = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
        ));
        let output = crate::widgets::TextEdit::singleline(value)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint(placeholder)
            .width(crate::widgets::TextWidth::Fixed(inner.width()))
            .show(&mut edit);
        let cursor_char = output.cursor_range.map(|r| r.primary.index.0);
        crate::vars::pills::show_var_ref_autocomplete(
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
    let base = crate::vars::pills::entry_validation_tip(validation).unwrap_or(help);
    let resp = resp.on_hover_text(crate::vars::num_or_var::num_or_var_hover(base));
    if let Some(choice) =
        crate::widgets::rect_context_menu(ui, mode_id.with("menu"), group, Some(&resp), |ui| {
            crate::vars::num_or_var::num_or_var_menu(
                ui,
                use_var,
                crate::vars::num_or_var::non_literal(value),
            )
        })
        .flatten()
    {
        crate::vars::num_or_var::apply_num_or_var_choice(ui, mode_id, value, None, choice);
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
    crate::theme::paint_text_centered(
        ui,
        rect,
        egui_phosphor::regular::X_CIRCLE,
        egui::FontId::proportional(ui.text_style_height(&egui::TextStyle::Heading)),
        crate::theme::tokens().danger,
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
    crate::widgets::controls::reveal_status_tip(ui, &resp, err);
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
                    FIT_PANEL_MAX_W.min(crate::layout::visible_content_width(ui)),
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
    let stroke = egui::Stroke::new(crate::theme::STROKE_HAIRLINE, theme::tokens().danger);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{KnownVariableNames, ScalarValue};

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
                        VarScope {
                            theme: VarTheme {
                                known_vars: &KnownVariableNames::default(),
                                is_dark: true,
                            },
                            active_macro: None,
                        },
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
                        VarScope {
                            theme: VarTheme {
                                known_vars: &KnownVariableNames::default(),
                                is_dark: true,
                            },
                            active_macro: None,
                        },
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
                        VarScope {
                            theme: VarTheme {
                                known_vars: &KnownVariableNames::default(),
                                is_dark: true,
                            },
                            active_macro: None,
                        },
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
                let resp = ui.put(
                    cell,
                    crate::widgets::Button::text(egui_phosphor::regular::IMAGE),
                );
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
