//! Zoomable atlas preview: monitor planes, members, and member menus.

use super::*;

/// Per-monitor `(x, y, w, h)` in virtual-desktop coordinates for the atlas plane.
/// Catalog layout first so monitor boxes match [`sqyre_persist::ProgramCatalog::resolve_search_area`].
pub(super) fn atlas_monitor_rects(
    catalog: sqyre_persist::CatalogView<'_>,
) -> Vec<(i32, i32, i32, i32)> {
    let cached = catalog.monitor_rects();
    if !cached.is_empty() {
        return cached.to_vec();
    }
    let live: Vec<_> = crate::host::get()
        .monitor_rects()
        .into_iter()
        .map(|r| (r.x, r.y, r.w, r.h))
        .collect();
    if !live.is_empty() {
        return live;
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

/// Desktop extent: union of monitors and collection member bounds.
pub(super) fn atlas_plane_desktop_bounds(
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
    if crate::widgets::menu_item(ui, "Edit", true) {
        return Some(AtlasMemberMenuAction::Edit);
    }
    let toggle = if enabled {
        crate::tree::MENU_DISABLE
    } else {
        crate::tree::MENU_ENABLE
    };
    if crate::widgets::menu_item(ui, toggle, true) {
        return Some(AtlasMemberMenuAction::ToggleEnabled);
    }
    if crate::widgets::menu_item_danger(ui, "Delete", true) {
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

pub(super) fn member_ref(program: &str, name: &str) -> sqyre_domain::CoordinateRef {
    if program.is_empty() {
        sqyre_domain::CoordinateRef(name.to_string())
    } else {
        sqyre_domain::CoordinateRef(format!(
            "{program}{}{name}",
            sqyre_domain::PROGRAM_DELIMITER
        ))
    }
}

pub(super) fn enabled_layout_nodes(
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

    crate::layout::section_separator(ui);
    crate::help::tip(
        ui.label(egui::RichText::new("Atlas plane").strong()),
        crate::help::DE_ATLAS_PLANE,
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
        crate::widgets::status_icon(
            ui,
            crate::widgets::Severity::Warn,
            &format!("Unresolved: {}", unresolved.join(", ")),
        );
    }
    if nodes.is_empty() {
        crate::widgets::empty_state(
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
                (rect.width() - PILL_PAD.x * 2.0).max(0.0),
            );
            let chip = egui::Rect::from_center_size(rect.center(), pill_size(galley.size()));
            paint_pill_galley(
                &painter,
                chip,
                theme::tokens().scrim_label,
                galley.clone(),
                label_color,
            );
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
            egui::Stroke::new(crate::theme::STROKE_MARK, theme::tokens().info_line);
        let disabled_stroke = egui::Stroke::new(
            crate::theme::STROKE_MARK,
            theme::tokens()
                .info_line
                .gamma_multiply(crate::tree::DISABLED_ROW_OPACITY),
        );
        let arrow = egui::Stroke::new(crate::theme::STROKE_FOCUS, theme::tokens().accent);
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
                egui::Color32::from_white_alpha((crate::tree::DISABLED_ROW_OPACITY * 255.0) as u8)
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
                            .gamma_multiply(crate::tree::DISABLED_ROW_OPACITY)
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
                    crate::theme::RADIUS_XS,
                    fill.gamma_multiply(if enabled {
                        1.0
                    } else {
                        crate::tree::DISABLED_ROW_OPACITY
                    }),
                );
            }
            painter.rect_stroke(
                rect,
                crate::theme::RADIUS_XS,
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
                crate::tree::DISABLED_ROW_OPACITY
            });
            let galley = single_line_galley(
                ui,
                &label,
                small.clone(),
                label_color,
                (rect.width() - PILL_PAD.x * 2.0).max(0.0),
            );
            let chip = egui::Rect::from_min_size(label_pos, pill_size(galley.size()));
            paint_pill_galley(
                &painter,
                chip,
                theme::tokens().scrim_label,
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
                    crate::widgets::rect_context_menu(ui, menu_id, hit, Some(&anchor), |ui| {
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
