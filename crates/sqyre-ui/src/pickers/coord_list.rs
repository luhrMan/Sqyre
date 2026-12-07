use super::types::{CollectionCellPick, CoordKind};
use crate::layout::{ListRow, ListView};
use crate::paint_ctx::CatalogPaint;
use crate::preview_tooltip::PreviewKind;
use egui;
use sqyre_domain::{CoordinateRef, PROGRAM_DELIMITER};
use std::collections::HashMap;

/// The coord picker list's [`ListView`] id (open groups, expand-all).
pub(crate) fn coord_list_id(kind: CoordKind) -> egui::Id {
    egui::Id::new((
        "coord_ref_list",
        match kind {
            CoordKind::Point => "point",
            CoordKind::SearchArea => "search_area",
        },
    ))
}

/// Height the coord list takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoordListHeight {
    /// Fill the rest of the host (picker panel).
    Fill,
    /// Hug the rows up to this many (inside another scroll, e.g. run prompt).
    Rows(usize),
}

/// What [`paint_coord_ref_list`] lists and how it lays out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CoordListOpts {
    pub kind: CoordKind,
    pub compact_program_headers: bool,
    pub height: CoordListHeight,
}

/// Point / search-area references grouped by program on a [`ListView`].
/// Rows are keyed `program␟key`; a collection cell selection highlights its
/// search area. Gridded search areas offer Pick cells. Returns whether Enter
/// activated the selection.
pub(crate) fn paint_coord_ref_list(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    search: &str,
    current: &mut String,
    cell_pick: &mut Option<CollectionCellPick>,
    scroll_to_selection: &mut bool,
    opts: CoordListOpts,
) -> bool {
    let CoordListOpts {
        kind,
        compact_program_headers,
        height,
    } = opts;
    let catalog = paint.catalog;
    let CatalogPaint {
        icons, previews, ..
    } = paint;
    let res = catalog.resolution_key().to_string();
    let preview_kind = match kind {
        CoordKind::Point => PreviewKind::Point,
        CoordKind::SearchArea => PreviewKind::SearchArea,
    };
    let entity_plural = match kind {
        CoordKind::Point => "points",
        CoordKind::SearchArea => "search areas",
    };
    let mut rows: Vec<ListRow<String>> = Vec::new();
    // `program␟key` → (program, key, grid rows, grid cols).
    let mut meta: HashMap<String, (String, String, i32, i32)> = HashMap::new();
    let mut program_icons: HashMap<String, egui::TextureId> = HashMap::new();
    for prog in catalog.program_names() {
        let Some(pdata) = catalog.get(prog) else {
            continue;
        };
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
        if entries.is_empty() {
            continue;
        }
        if let Some(tex) = icons.for_program(ui.ctx(), catalog, prog) {
            program_icons.insert(prog.clone(), tex.id());
        }
        for (key, name, grid_rows, grid_cols) in entries {
            let display = if name.trim().is_empty() {
                key.clone()
            } else {
                name.to_string()
            };
            let target = format!("{prog}{PROGRAM_DELIMITER}{key}");
            rows.push(
                ListRow::new(target.clone(), display)
                    .keywords([key.clone()])
                    .group(prog.clone()),
            );
            meta.insert(target, (prog.clone(), key.clone(), grid_rows, grid_cols));
        }
    }

    let current_ref = CoordinateRef(current.clone());
    let selected = if current_ref.is_collection() {
        current_ref
            .program()
            .map(|p| format!("{p}{PROGRAM_DELIMITER}{}", current_ref.name()))
    } else {
        (!current.is_empty()).then(|| current.clone())
    };
    let list_h = match height {
        CoordListHeight::Fill => ui
            .available_height()
            .max(crate::layout::metrics::MIN_SCROLL_BODY_H),
        CoordListHeight::Rows(max) => {
            let q = search.trim();
            let shown = rows.iter().filter(|r| r.matches_query(q)).count() + program_icons.len();
            shown.clamp(1, max) as f32 * crate::layout::RowSize::Compact.height(ui)
        }
    };
    let scroll = std::mem::take(scroll_to_selection);
    let out = ui
        .allocate_ui(egui::vec2(ui.available_width(), list_h), |ui| {
            ListView::<String, (String, String, i32, i32)>::new(coord_list_id(kind), entity_plural)
                .query(search.trim())
                .selected(selected)
                // Arrow keys only when the list owns the host (a prompt's
                // text answers below must keep their keys).
                .keys(height == CoordListHeight::Fill)
                .scroll_to_selected(scroll)
                .group_icons(|prog| program_icons.get(prog).copied().into_iter().collect())
                .compact_groups(compact_program_headers)
                .row_hover(|ui, resp, target| {
                    if let Some((prog, key, ..)) = meta.get(target) {
                        previews.show_for_entity(ui, resp, catalog, prog, key, preview_kind);
                    }
                })
                .row_trailing(|ui, target| {
                    let (prog, key, r, c) = meta.get(target)?;
                    (matches!(kind, CoordKind::SearchArea)
                        && (*r > 1 || *c > 1)
                        && ui
                            .add(crate::widgets::Button::icon(
                                crate::icons::COLLECTION,
                                "Pick cells",
                            ))
                            .clicked())
                    .then(|| (prog.clone(), key.clone(), *r, *c))
                })
                .show(ui, &rows)
        })
        .inner;
    if let Some(target) = out.selected {
        *current = target;
    }
    if let Some((prog, key, r, c)) = out.action {
        let initial = (current_ref.is_collection()
            && current_ref.program() == Some(prog.as_str())
            && current_ref.name() == key)
            .then(|| current_ref.cell_selection())
            .flatten();
        *cell_pick = Some(CollectionCellPick::new(&prog, &key, r, c).with_initial_sel(initial));
    }
    out.activated.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::ScalarValue;
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramPoint};

    #[test]
    fn clicking_a_point_picks_program_and_key() {
        use egui_kittest::kittest::Queryable;
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.create_program("Game").unwrap();
        cat.upsert_point(
            "Game",
            ProgramPoint {
                name: "Gate".into(),
                monitor: 1,
                x: ScalarValue::Int(1),
                y: ScalarValue::Int(2),
            },
        )
        .unwrap();
        let mut icons = crate::icons::cache::IconCache::new();
        let mut previews = crate::preview_tooltip::PreviewTooltipCache::new();
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, current: &mut String| {
                let mut paint = CatalogPaint {
                    catalog: CatalogView::from(&cat),
                    icons: &mut icons,
                    previews: &mut previews,
                };
                let _ = paint_coord_ref_list(
                    ui,
                    &mut paint,
                    "",
                    current,
                    &mut None,
                    &mut false,
                    CoordListOpts {
                        kind: CoordKind::Point,
                        compact_program_headers: false,
                        height: CoordListHeight::Fill,
                    },
                );
            },
            String::new(),
        );
        harness.run();
        harness.get_by_label("Gate").click();
        harness.run();
        assert_eq!(*harness.state(), format!("Game{PROGRAM_DELIMITER}Gate"));
    }
}
