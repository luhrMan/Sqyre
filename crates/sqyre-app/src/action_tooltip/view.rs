//! Read-only action view tip (hover / pinned).

use super::geom::{
    tip_max_width, tip_min_w, TIP_FALLBACK_ORIGIN, TIP_ICON_CHROME, TIP_POINTER_ALONG,
    TIP_POINTER_BACK, TIP_WRAP_W,
};
use super::sections;
use crate::paint_ctx::{CatalogPaint, VarTheme};
use crate::tree_chrome;
use crate::var_pills;
use eframe::egui::{self, Order, Vec2};
use sqyre_domain::{
    action_type_description, action_type_label, Action, ActionId, ActionKind, CoordinateRef,
};
use sqyre_persist::CatalogView;
use sqyre_ui_model::{action_pastel_color, split_display_params, ActionDisplay};

pub(super) fn view_tip_area_id(action_id: ActionId) -> egui::Id {
    egui::Id::new(("action_hover_tip", action_id))
}

/// Dismissing press on a pinned view tip, once it has already been on screen:
/// a primary press outside the tip, or a secondary (right-click) press anywhere.
pub(super) fn view_tip_press_dismisses(ctx: &egui::Context, tip_id: egui::Id) -> bool {
    let layer = egui::LayerId::new(Order::Tooltip, tip_id);
    let was_open = ctx.memory(|m| m.areas().visible_last_frame(&layer));
    if !was_open {
        return false;
    }
    let Some((pos, secondary)) = ctx.input(|i| {
        let primary = i.pointer.button_pressed(egui::PointerButton::Primary);
        let secondary = i.pointer.button_pressed(egui::PointerButton::Secondary);
        if primary || secondary {
            i.pointer.interact_pos().map(|p| (p, secondary))
        } else {
            None
        }
    }) else {
        return false;
    };
    if ctx
        .layer_id_at(pos)
        .is_some_and(|hit| hit.order > Order::Tooltip)
    {
        return false;
    }
    let inside = ctx
        .memory(|m| m.area_rect(tip_id))
        .is_some_and(|rect| rect.contains(pos));
    if inside {
        // Left press inside drags; right-click press dismisses.
        return secondary;
    }
    if let Some(hit) = ctx.layer_id_at(pos) {
        if hit == layer || ctx.memory(|m| m.areas().parent_layer(hit) == Some(layer)) {
            return false;
        }
    }
    true
}

/// Width the view-tip body wants: wrap-capable text capped at [`TIP_WRAP_W`],
/// plus intrinsic room for content that cannot wrap (param rows, target grids,
/// previews). Always ≤ `max_w`.
pub(super) fn tip_preferred_width(
    ctx: &egui::Context,
    action: &Action,
    extra: &[&sqyre_ui_model::DisplayParam],
    catalog: CatalogView<'_>,
    max_w: f32,
) -> f32 {
    let type_key = action.type_key();
    let font = egui::TextStyle::Small.resolve(ctx.global_style().as_ref());
    let text_w = |s: String| {
        ctx.fonts_mut(|f| f.layout_no_wrap(s, font.clone(), egui::Color32::WHITE))
            .size()
            .x
    };
    let mut w = text_w(action_type_description(type_key).to_owned())
        .max(
            text_w(action_type_label(type_key).to_owned())
                + TIP_ICON_CHROME
                + crate::theme::SPACE_4,
        )
        .clamp(tip_min_w(), TIP_WRAP_W);
    for p in extra {
        w = w.max(text_w(format!("{}: {}", p.label, p.minimal())) + TIP_ICON_CHROME);
    }
    if crate::preview_tooltip::coordinate_ref_for_preview(action).is_some() {
        w = w.max(crate::preview_tooltip::DISPLAY_MAX_W);
    }
    if let ActionKind::ImageSearch(d) = &action.kind {
        if !d.targets.is_empty() || !d.target_tags.is_empty() {
            let display = tree_chrome::cached_sorted_image_search_targets(
                ctx,
                catalog,
                &d.targets,
                &d.target_tags,
                d.sort_by,
                d.sort_then,
                &d.tag_priority,
            );
            // Widest grid the section paints: tag grids size as `display` when
            // it exists, else as the largest tag group; the items grid uses
            // `display.len()`. Mirror `paint_image_search_tooltip_thumbs_pub`.
            let count = if display.is_empty() {
                tree_chrome::image_search_tip_tag_groups(
                    catalog,
                    &d.target_tags,
                    d.sort_by,
                    d.sort_then,
                    &d.tag_priority,
                )
                .iter()
                .map(|g| g.members.len())
                .max()
                .unwrap_or(0)
            } else {
                display.len()
            };
            if count > 0 {
                let cell = crate::pickers::adaptive_icon_cell(
                    count,
                    max_w,
                    crate::pickers::EDIT_CELL,
                    crate::pickers::EDIT_CELL_MAX,
                    crate::pickers::EDIT_GAP,
                );
                let cols = crate::pickers::grid_column_count_for_width(
                    max_w,
                    cell,
                    crate::pickers::EDIT_GAP,
                )
                .min(count);
                w = w.max(
                    cols as f32 * cell + cols.saturating_sub(1) as f32 * crate::pickers::EDIT_GAP,
                );
            }
        }
    }
    w.clamp(tip_min_w(), max_w)
}
/// Vertical reserve outside the view-tip scroll body (frame margins + stroke).
fn view_tip_chrome_h(ctx: &egui::Context) -> f32 {
    let m = crate::theme::chrome_inner_margin_ctx(ctx);
    f32::from(m.top + m.bottom) + crate::theme::SPACE_12
}

/// Scroll position of the pointer-following view tip, kept across frames.
#[derive(Debug, Clone, Copy)]
struct ViewTipScroll {
    tip_id: egui::Id,
    offset: f32,
    max_offset: f32,
    pass: u64,
}

fn view_tip_scroll_key() -> egui::Id {
    egui::Id::new("action_view_tip_scroll")
}

/// Route the mouse wheel to a view tip that was cut off last frame.
///
/// The tip (follow or pinned) is not interactable, so its own
/// `ScrollArea` never sees wheel input. Must run before any other
/// `ScrollArea` this frame so the tree underneath does not scroll too.
pub(crate) fn claim_view_tip_scroll(ctx: &egui::Context) {
    let key = view_tip_scroll_key();
    let Some(mut scroll) = ctx.data(|d| d.get_temp::<ViewTipScroll>(key)) else {
        return;
    };
    if scroll.max_offset <= 0.0 || scroll.pass + 1 != ctx.cumulative_pass_nr() {
        return;
    }
    let dy = ctx.input(|i| i.smooth_scroll_delta.y);
    if dy == 0.0 {
        return;
    }
    scroll.offset = (scroll.offset - dy).clamp(0.0, scroll.max_offset);
    ctx.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
    ctx.data_mut(|d| d.insert_temp(key, scroll));
}

/// Paint a read-only hover tip for an action (tree rows + Add Action defaults preview).
///
/// `pinned_at` freezes placement at that pointer; `None` follows the live pointer.
/// When pinned, `pin_drag` offsets placement and the tip is draggable; returns this
/// frame's drag delta for the caller to accumulate.
pub(crate) fn show_action_view_tip(
    ctx: &egui::Context,
    tip_id: egui::Id,
    action: &Action,
    paint: &mut CatalogPaint<'_>,
    theme: VarTheme<'_>,
    pinned_at: Option<egui::Pos2>,
    pin_drag: egui::Vec2,
) -> egui::Vec2 {
    let catalog = paint.catalog;
    let CatalogPaint {
        icons, previews, ..
    } = paint;
    let VarTheme {
        known_vars,
        is_dark,
    } = theme;
    let pinned = pinned_at.is_some();
    let Some(pointer) = pinned_at.or_else(|| ctx.pointer_interact_pos()) else {
        return egui::Vec2::ZERO;
    };
    let type_key = action.type_key();
    let label = action_type_label(type_key);
    let description = action_type_description(type_key);
    let params = action.display_params_for_tree();
    let (_, extra) = split_display_params(&params);
    let pastel = crate::theme::rgba(action_pastel_color(type_key, is_dark));
    let coord_preview = crate::preview_tooltip::coordinate_ref_for_preview(action);
    let summary_pills = action.tree_summary_pills();

    // Prefer growing left when near the right edge so constrain() is less likely
    // to slide the tip over the hovered row (which would steal hover).
    let screen = crate::widgets::dialog_constrain_rect(ctx);
    let max_w = tip_max_width(screen.width());
    let preferred_w = tip_preferred_width(ctx, action, &extra, catalog, max_w);
    let near_right = pointer.x + TIP_POINTER_ALONG + max_w > screen.right();
    let (pivot, pos) = if near_right {
        (
            egui::Align2::RIGHT_TOP,
            pointer + Vec2::new(-TIP_POINTER_BACK, TIP_POINTER_ALONG),
        )
    } else {
        (
            egui::Align2::LEFT_TOP,
            pointer + Vec2::new(TIP_POINTER_ALONG, TIP_POINTER_ALONG),
        )
    };
    let pos = pos + pin_drag;
    let scroll_key = view_tip_scroll_key();
    let pass = ctx.cumulative_pass_nr();
    let offset = ctx
        .data(|d| d.get_temp::<ViewTipScroll>(scroll_key))
        .filter(|s| s.tip_id == tip_id && s.pass + 1 >= pass)
        .map_or(0.0, |s| s.offset);
    let max_body_h = (screen.height() - view_tip_chrome_h(ctx)).max(TIP_FALLBACK_ORIGIN);
    // Follow tips pass clicks through; pinned tips capture drag so they can move.
    let area = egui::Area::new(tip_id)
        .order(Order::Tooltip)
        .pivot(pivot)
        .fixed_pos(pos)
        .interactable(pinned)
        .sense(if pinned {
            egui::Sense::drag()
        } else {
            egui::Sense::hover()
        })
        .constrain_to(screen)
        .show(ctx, |ui| {
            crate::theme::popup_frame(ui).show(ui, |ui| {
                // Area content is capped at last frame's size; lift both axes so
                // the tip can grow up to the constrain rect before scrolling.
                // Width uses the content-derived preferred width, not `max_w`,
                // so wrap-capable children (prose, captions, error labels)
                // cannot inflate the tip to the half-viewport cap.
                ui.set_max_width(preferred_w);
                ui.set_max_height(max_body_h);
                // V-only: tip body wraps prose and icon grids to the body width.
                // The frame's max height is the cap. A second `max_height` on
                // the scroll pins the bar inside the frame padding.
                // Wheel claiming in `claim_view_tip_scroll` tracks Y offset.
                let out = crate::widgets::show_scroll_edge_fit(
                    ui,
                    crate::widgets::scroll_vertical()
                        .id_salt("view_tip_body")
                        .vertical_scroll_offset(offset),
                    |ui| {
                        tree_chrome::paint_pill_tip(ui, label, pastel);
                        ui.label(egui::RichText::new(description).small().weak());
                        if !summary_pills.is_empty() {
                            crate::theme::add_section_gap(ui);
                            sections::tip_wrapped_section(ui, |ui| {
                                crate::widgets::with_dense_spacing(ui, |ui| {
                                    let band_h = crate::paint_metrics::summary_pill_height(ui);
                                    for pill in &summary_pills {
                                        tree_chrome::paint_summary_pill_cell(
                                            ui,
                                            action,
                                            pill,
                                            catalog,
                                            icons,
                                            VarTheme {
                                                known_vars,
                                                is_dark,
                                            },
                                            band_h,
                                            true,
                                        );
                                    }
                                });
                            });
                        }
                        if let Some((coord_ref, kind)) = coord_preview {
                            sections::tip_section(ui, |ui| {
                                previews.paint_for_coordinate_ref(
                                    ui, catalog, &coord_ref, kind, false, false,
                                );
                            });
                        }
                        if let ActionKind::ImageSearch(d) = &action.kind {
                            if !d.targets.is_empty() || !d.target_tags.is_empty() {
                                sections::tip_section(ui, |ui| {
                                    tree_chrome::paint_image_search_tooltip_thumbs_pub(
                                        ui, action, catalog, icons,
                                    );
                                });
                            }
                        }
                        if !extra.is_empty() {
                            sections::tip_section(ui, |ui| {
                                for p in &extra {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{}:", p.label))
                                                .small()
                                                .strong(),
                                        );
                                        if p.label.eq_ignore_ascii_case("Program") {
                                            crate::icon_cache::paint_program_icon(
                                                ui,
                                                catalog,
                                                icons,
                                                p.minimal(),
                                            );
                                        } else if p.label.eq_ignore_ascii_case("App") {
                                            if let ActionKind::FocusWindow {
                                                process_path,
                                                window_title,
                                                ..
                                            } = &action.kind
                                            {
                                                crate::icon_cache::paint_leading_process_icon(
                                                    ui,
                                                    icons,
                                                    process_path,
                                                    window_title,
                                                );
                                            }
                                        }
                                        var_pills::paint_var_ref_content(
                                            ui,
                                            p.minimal(),
                                            known_vars,
                                            is_dark,
                                            if p.minimal() == CoordinateRef::UNSET_LABEL {
                                                crate::theme::warn_fg()
                                            } else {
                                                ui.visuals().text_color()
                                            },
                                        );
                                    });
                                }
                            });
                        }
                    },
                );
                let max_offset = (out.content_size.y - out.inner_rect.height()).max(0.0);
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        scroll_key,
                        ViewTipScroll {
                            tip_id,
                            offset: out.state.offset.y.min(max_offset),
                            max_offset,
                            pass,
                        },
                    )
                });
            });
        });
    if pinned {
        if area.response.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if area.response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    area.response.drag_delta()
}

pub(super) fn show_view_tip(
    ctx: &egui::Context,
    tip_id: egui::Id,
    action: &Action,
    paint: &mut CatalogPaint<'_>,
    theme: VarTheme<'_>,
    pinned_at: Option<egui::Pos2>,
    pin_drag: egui::Vec2,
) -> egui::Vec2 {
    show_action_view_tip(ctx, tip_id, action, paint, theme, pinned_at, pin_drag)
}
