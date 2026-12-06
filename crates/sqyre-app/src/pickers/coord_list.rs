use super::items_grid::set_collapsing_openness;
use super::scroll::maybe_scroll_to;
use super::types::{CollectionCellPick, CoordKind};
use crate::paint_ctx::CatalogPaint;
use eframe::egui;
use sqyre_domain::{CoordinateRef, PROGRAM_DELIMITER};
use sqyre_ui::preview_tooltip::PreviewKind;
use sqyre_ui::text::fuzzy_match_fold;

pub fn coord_list_collapse_id(kind: CoordKind, program: &str) -> egui::Id {
    let kind_key = match kind {
        CoordKind::Point => "point",
        CoordKind::SearchArea => "search_area",
    };
    egui::Id::new(("coord_ref_list", kind_key, program))
}

/// Set open/closed for every program group in a coord picker list.
pub fn set_coord_list_openness<'a>(
    ctx: &egui::Context,
    kind: CoordKind,
    programs: impl IntoIterator<Item = &'a str>,
    open: bool,
) {
    set_collapsing_openness(
        ctx,
        programs
            .into_iter()
            .map(|p| coord_list_collapse_id(kind, p)),
        open,
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "picker list: query, selection, kind, and scroll in one paint"
)]
pub fn paint_coord_ref_list(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    search: &str,
    current: &mut String,
    kind: CoordKind,
    cell_pick: &mut Option<CollectionCellPick>,
    scroll_to_selection: &mut bool,
    compact_program_headers: bool,
) {
    let catalog = paint.catalog;
    let CatalogPaint {
        icons, previews, ..
    } = paint;
    let q = search.trim().to_ascii_lowercase();
    let res = catalog.resolution_key().to_string();
    let preview_kind = match kind {
        CoordKind::Point => PreviewKind::Point,
        CoordKind::SearchArea => PreviewKind::SearchArea,
    };
    let current_ref = CoordinateRef(current.clone());
    let mut did_scroll = false;
    // Caller owns the scroll (picker_searchable_scroll / fill_resize body).
    let list_w = sqyre_ui::layout::visible_width(ui);
    let entity_plural = match kind {
        CoordKind::Point => "points",
        CoordKind::SearchArea => "search areas",
    };
    ui.set_max_width(list_w);
    let mut visible = 0usize;
    for prog in catalog.program_names() {
        let Some(pdata) = catalog.get(prog) else {
            continue;
        };
        #[derive(Clone)]
        struct CoordRow {
            key: String,
            display: String,
            rows: i32,
            cols: i32,
        }
        let mut rows: Vec<CoordRow> = Vec::new();
        let entries: Vec<(&String, &str, i32, i32)> = match kind {
            CoordKind::Point => pdata
                .points
                .get(&res)
                .or_else(|| pdata.points.values().next())
                .map(|m| {
                    m.iter()
                        .map(|(k, pt)| (k, pt.name.as_str(), 1, 1))
                        .collect()
                })
                .unwrap_or_default(),
            CoordKind::SearchArea => pdata
                .search_areas
                .get(&res)
                .or_else(|| pdata.search_areas.values().next())
                .map(|m| {
                    m.iter()
                        .map(|(k, sa)| (k, sa.name.as_str(), sa.rows.max(1), sa.cols.max(1)))
                        .collect()
                })
                .unwrap_or_default(),
        };
        for (key, name, grid_rows, grid_cols) in entries {
            let display = if name.trim().is_empty() {
                key.clone()
            } else {
                name.to_string()
            };
            if q.is_empty()
                || fuzzy_match_fold(&q, key)
                || fuzzy_match_fold(&q, &display)
                || fuzzy_match_fold(&q, prog)
            {
                rows.push(CoordRow {
                    key: key.clone(),
                    display,
                    rows: grid_rows,
                    cols: grid_cols,
                });
            }
        }
        if rows.is_empty() {
            continue;
        }
        visible += rows.len();
        rows.sort_by(|a, b| {
            a.display
                .to_ascii_lowercase()
                .cmp(&b.display.to_ascii_lowercase())
                .then_with(|| a.key.cmp(&b.key))
        });

        let contains_selection = rows.iter().any(|row| {
            let whole = current
                .strip_prefix(prog)
                .and_then(|rest| rest.strip_prefix(PROGRAM_DELIMITER))
                == Some(row.key.as_str());
            let cells = current_ref.is_collection()
                && current_ref.program() == Some(prog.as_str())
                && current_ref.name() == row.key;
            whole || cells
        });

        // Absolute id so expand/collapse-all (outside this ui stack) can target the same state.
        let id = coord_list_collapse_id(kind, prog);
        // Open the group that holds the current selection so scroll-to can find it.
        sqyre_ui::layout::collapsing_state(ui, id, *scroll_to_selection && contains_selection)
            .show_header(ui, |ui| {
                sqyre_ui::icon_cache::paint_program_label(
                    ui,
                    catalog,
                    icons,
                    prog,
                    sqyre_ui::icon_cache::ProgramLabelStyle::Header {
                        selected: None,
                        child_count: rows.len(),
                    },
                    compact_program_headers,
                );
            })
            .body(|ui| {
                for row in &rows {
                    let target = format!("{prog}{PROGRAM_DELIMITER}{}", row.key);
                    let cell_selected = current_ref.is_collection()
                        && current_ref.program() == Some(prog.as_str())
                        && current_ref.name() == row.key;
                    let selected = current == &target || cell_selected;
                    let label = if row.display == row.key {
                        format!("  {}", row.key)
                    } else {
                        format!("  {}", row.display)
                    };
                    let gridded =
                        matches!(kind, CoordKind::SearchArea) && (row.rows > 1 || row.cols > 1);
                    ui.horizontal(|ui| {
                        let resp =
                            ui.selectable_label(selected, egui::RichText::new(label).small());
                        previews.show_for_entity(ui, &resp, catalog, prog, &row.key, preview_kind);
                        if selected && *scroll_to_selection && !did_scroll {
                            maybe_scroll_to(ui, &resp, scroll_to_selection);
                            did_scroll = true;
                        }
                        if resp.clicked() {
                            *current = target;
                        }
                        if gridded
                            && ui
                                .small_button(sqyre_ui::icons::COLLECTION)
                                .on_hover_text("Pick cells")
                                .clicked()
                        {
                            let initial = if cell_selected {
                                current_ref.cell_selection()
                            } else {
                                None
                            };
                            *cell_pick = Some(
                                CollectionCellPick::new(prog, &row.key, row.rows, row.cols)
                                    .with_initial_sel(initial),
                            );
                        }
                    });
                }
            });
    }
    sqyre_ui::widgets::list_vacancy(ui, &q, visible, entity_plural);
    if *scroll_to_selection && !did_scroll {
        // Selection not visible under current filter — don't keep retrying every frame.
        *scroll_to_selection = false;
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, RawInput};

    /// The coord list must fill the remaining body — the old 52pt reserved
    /// footer under a floating Save left a large empty band in pickers.
    #[test]
    fn coord_list_height_fills_remaining_body() {
        let ctx = egui::Context::default();
        let body_h = 460.0_f32;
        let mut list_h = 0.0_f32;
        let mut after_search = 0.0_f32;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(560.0, body_h),
                )),
                ..Default::default()
            },
            |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(560.0, body_h), egui::Sense::hover());
                let mut body = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                body.set_max_size(rect.size());
                // Search row (same placement as the coord picker header).
                let _ = body.label("Search…");
                after_search = body.available_height();
                // Mirror paint_coord_ref_list's height choice.
                list_h = body
                    .available_height()
                    .max(sqyre_ui::layout::metrics::MIN_SCROLL_BODY_H);
                let list_w = body.available_width();
                sqyre_ui::layout::sqyre_scroll_area(
                    sqyre_ui::layout::ScrollAxis::Both,
                    sqyre_ui::layout::DragScroll::Never,
                )
                .max_width((list_w).max(1.0))
                .max_height((list_h).max(1.0))
                .show(&mut body, |ui| {
                    ui.label("row");
                });
            },
        )
        .drop_without_applying_deltas();

        assert!(
            (list_h - after_search).abs() < 1.0,
            "list height must equal remaining body ({list_h} vs {after_search})"
        );
        assert!(
            list_h > body_h - 52.0 - 40.0,
            "list must not leave a 52pt footer dead band (list_h={list_h}, body_h={body_h})"
        );
    }
}
