use super::icon_grid::{paint_even_icon_grid, IconCellMenu, IconGridKind, IconGridOps};
use super::query::query_matches_name_or_tags;
use super::scroll::maybe_scroll_to;
use crate::help::chrome as ht;
use crate::icons::cache::IconCache;
use crate::text::fuzzy_match_fold;
use egui;
use sqyre_domain::PROGRAM_DELIMITER;
use sqyre_persist::{CatalogView, ProgramData};

pub(crate) fn items_icon_grid_collapse_id(program: &str) -> egui::Id {
    egui::Id::new(("items_icon_grid", program))
}

/// Set open/closed for every program group in the items icon grid.
pub(crate) fn set_items_icon_grid_openness<'a>(
    ctx: &egui::Context,
    programs: impl IntoIterator<Item = &'a str>,
    open: bool,
) {
    set_collapsing_openness(
        ctx,
        programs.into_iter().map(items_icon_grid_collapse_id),
        open,
    );
}

/// Store open/closed for each collapsing id (expand/collapse-all).
pub(crate) fn set_collapsing_openness(
    ctx: &egui::Context,
    ids: impl IntoIterator<Item = egui::Id>,
    open: bool,
) {
    for id in ids {
        let mut state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, false);
        state.set_open(open);
        state.store(ctx);
    }
}

/// Expand/collapse-all toggle for grouped model lists — trails the search row
/// (pickers, Data Editor, macro list). Expand all while any group is closed;
/// Collapse all once every group is open.
pub(crate) fn collapse_all_button(
    ui: &mut egui::Ui,
    ids: impl IntoIterator<Item = egui::Id>,
    mut on_set: impl FnMut(&egui::Context, bool),
) {
    let any_collapsed = ids.into_iter().any(|id| {
        !egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .is_open()
    });
    let (icon, tip) = if any_collapsed {
        (egui_phosphor::regular::TREE_VIEW, "Expand all")
    } else {
        (
            egui_phosphor::regular::SQUARE_SPLIT_VERTICAL,
            "Collapse all",
        )
    };
    if crate::widgets::icon_button(ui, icon, tip).clicked() {
        // Match the macro-tree toolbar: expand when any group is closed.
        on_set(ui.ctx(), any_collapsed);
    }
}

/// One program's `prog␟item` targets after search filtering and sort/tag priority.
///
/// `match_program` makes a program-name hit keep every item (program-grouped
/// lists); flat single-program lists pass `false` so only name/tag hits show.
pub(crate) fn program_item_targets(
    pdata: &ProgramData,
    prog: &str,
    q: &str,
    match_program: bool,
    item_sort: sqyre_domain::CatalogItemSort,
    tag_priority: &[String],
) -> Vec<String> {
    let items: Vec<_> = pdata
        .items
        .iter()
        .filter(|(name, item)| {
            if q.is_empty() {
                return true;
            }
            (match_program && fuzzy_match_fold(q, prog))
                || query_matches_name_or_tags(q, name, &item.tags)
        })
        .map(|(name, _)| name.clone())
        .collect();
    let infos: Vec<sqyre_domain::ItemSortInfo> = items
        .iter()
        .map(|item_key| {
            let item = pdata.items.get(item_key);
            let display = item
                .map(|it| {
                    if it.name.trim().is_empty() {
                        item_key.clone()
                    } else {
                        it.name.clone()
                    }
                })
                .unwrap_or_else(|| item_key.clone());
            let (rows, cols, tags) = item
                .map(|it| (it.grid_rows, it.grid_cols, it.tags.clone()))
                .unwrap_or((1, 1, Vec::new()));
            sqyre_domain::ItemSortInfo::from_parts(
                format!("{prog}{PROGRAM_DELIMITER}{item_key}"),
                display,
                rows,
                cols,
                tags,
            )
        })
        .collect();
    sqyre_domain::ordered_catalog_items(&infos, item_sort, tag_priority)
}

/// One program's icon grid body: a Select-all row when `multi`, then the even
/// grid. Returns the number of cells painted.
pub(crate) fn paint_program_items_grid(
    ui: &mut egui::Ui,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    targets: &[String],
    selected: &mut Vec<String>,
    multi: bool,
    item_menu: Option<&mut IconCellMenu<'_>>,
) -> usize {
    let selected_in_group = targets
        .iter()
        .filter(|t| selected.iter().any(|s| s == *t))
        .count();
    let all_label = if selected_in_group == targets.len() && !targets.is_empty() {
        "Deselect all"
    } else {
        "Select all"
    };
    if multi {
        ui.horizontal(|ui| {
            if ui
                .small_button(all_label)
                .on_hover_text(ht::PICK_SELECT_ALL)
                .clicked()
            {
                toggle_select_all_filtered(selected, targets);
            }
            if selected_in_group > 0 && selected_in_group < targets.len() {
                ui.weak(format!("{selected_in_group}/{}", targets.len()));
            }
        });
    }
    let mut clicked: Option<String> = None;
    let mut on_cell = |_i, t: &str| {
        clicked = Some(t.to_string());
    };
    paint_even_icon_grid(
        ui,
        catalog,
        icons,
        targets,
        |t| selected.iter().any(|s| s == t),
        IconGridKind::Picker,
        IconGridOps {
            on_cell: Some(&mut on_cell),
            // Shorten the menu's object lifetime to the grid borrow (`&mut` is
            // invariant, so `Option` will not coerce it on its own).
            cell_menu: item_menu.map(|m| m as &mut IconCellMenu<'_>),
            ..Default::default()
        },
    );
    if let Some(target) = clicked {
        let is_sel = selected.iter().any(|t| t == &target);
        if multi {
            if is_sel {
                selected.retain(|t| t != &target);
            } else {
                selected.push(target);
            }
        } else {
            *selected = vec![target];
        }
    }
    targets.len()
}

/// How [`paint_items_icon_grid`] selects, orders, and decorates its programs.
#[derive(Default)]
pub(crate) struct ItemsGridOpts<'a> {
    /// Click toggles membership in the selection; otherwise it replaces it.
    /// Each program header then also gets an All control over its filtered targets.
    pub multi: bool,
    /// Highlighted program header (data editor); headers report clicks either way.
    pub selected_program: Option<&'a str>,
    pub compact_program_headers: bool,
    /// Keep programs that have no items (they are skipped otherwise).
    pub show_empty_programs: bool,
    /// When armed, expand the selected program header and scroll it into view
    /// (data editor tab switch); cleared once handled.
    pub scroll_to_selected_program: Option<&'a mut bool>,
    pub item_sort: sqyre_domain::CatalogItemSort,
    pub tag_priority: &'a [String],
    /// Fills the right-click menu of each item cell.
    pub item_menu: Option<&'a mut IconCellMenu<'a>>,
}

/// Program accordion of item icon grids filtered by `search`; see
/// [`ItemsGridOpts`] for selection behavior. A clicked program header writes
/// its name into `clicked_program`.
pub(crate) fn paint_items_icon_grid(
    ui: &mut egui::Ui,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    search: &str,
    selected: &mut Vec<String>,
    clicked_program: &mut Option<String>,
    opts: ItemsGridOpts<'_>,
) {
    let ItemsGridOpts {
        multi,
        selected_program,
        compact_program_headers,
        show_empty_programs,
        mut scroll_to_selected_program,
        item_sort,
        tag_priority,
        mut item_menu,
    } = opts;
    let q = search.trim().to_ascii_lowercase();
    let pane_w = ui.available_width();
    ui.set_max_width(pane_w);
    let mut did_scroll = false;
    let mut first_top = true;
    for prog in catalog.program_names() {
        let Some(pdata) = catalog.get(prog) else {
            continue;
        };
        let targets = program_item_targets(pdata, prog, &q, true, item_sort, tag_priority);
        let keep_empty = show_empty_programs
            && pdata.items.is_empty()
            && (q.is_empty() || fuzzy_match_fold(&q, prog));
        if targets.is_empty() && !keep_empty {
            continue;
        }

        if !first_top {
            crate::layout::list_item_separator(ui);
        }
        first_top = false;

        let prog_selected = selected_program == Some(prog.as_str());
        // Absolute id so expand/collapse-all (outside this ui stack) can target the same state.
        let id = items_icon_grid_collapse_id(prog);
        let want_scroll = scroll_to_selected_program.as_ref().is_some_and(|s| **s) && prog_selected;
        crate::layout::collapsing_state(ui, id, want_scroll)
            .show_header(ui, |ui| {
                let resp = crate::icons::cache::paint_program_label(
                    ui,
                    catalog,
                    icons,
                    prog,
                    crate::icons::cache::ProgramLabelStyle::Header {
                        selected: Some(prog_selected),
                        child_count: pdata.items.len(),
                    },
                    compact_program_headers,
                );
                if let Some(scroll) = scroll_to_selected_program.as_deref_mut() {
                    if prog_selected && *scroll && !did_scroll {
                        maybe_scroll_to(ui, &resp, scroll);
                        did_scroll = true;
                    }
                }
                if resp.clicked() {
                    *clicked_program = Some(prog.clone());
                }
            })
            .body(|ui| {
                ui.set_max_width(pane_w);
                paint_program_items_grid(
                    ui,
                    catalog,
                    icons,
                    &targets,
                    selected,
                    multi,
                    item_menu.as_deref_mut(),
                );
            });
    }
    if let Some(scroll) = scroll_to_selected_program {
        if *scroll && !did_scroll {
            *scroll = false;
        }
    }
}

/// Toggle: if every `filtered` target is selected, remove them; otherwise add missing ones.
pub(crate) fn toggle_select_all_filtered(selected: &mut Vec<String>, filtered: &[String]) {
    if filtered.is_empty() {
        return;
    }
    let all_selected = filtered.iter().all(|t| selected.iter().any(|s| s == t));
    if all_selected {
        selected.retain(|s| !filtered.iter().any(|t| t == s));
    } else {
        for t in filtered {
            if !selected.iter().any(|s| s == t) {
                selected.push(t.clone());
            }
        }
    }
}

/// Sort `(key, display_name)` rows by display name (case-insensitive), then key.
#[cfg(test)]
pub(crate) fn sort_by_display_name(rows: &mut [(String, String)]) {
    rows.sort_by(|a, b| {
        a.1.to_ascii_lowercase()
            .cmp(&b.1.to_ascii_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui;
    use egui_kittest::kittest::Queryable;
    use sqyre_persist::{ProgramData, ProgramItem};

    fn pdata() -> ProgramData {
        let mut data = ProgramData::default();
        for (key, name, tags) in [
            ("sword", "Sword", vec!["weapon"]),
            ("shield", "Shield", vec!["armor"]),
        ] {
            data.items.insert(
                key.to_string(),
                ProgramItem {
                    name: name.into(),
                    tags: tags.iter().map(|t| t.to_string()).collect(),
                    ..Default::default()
                },
            );
        }
        data
    }

    #[test]
    fn program_item_targets_match_program_flag() {
        let data = pdata();
        let sort = sqyre_domain::CatalogItemSort::default();
        // A query matching only the program name keeps every item when the
        // caller is rendering program groups…
        let grouped = program_item_targets(&data, "Game", "game", true, sort, &[]);
        assert_eq!(grouped.len(), 2);
        // …but filters to name/tag hits in a flat single-program list.
        let flat = program_item_targets(&data, "Game", "game", false, sort, &[]);
        assert!(flat.is_empty());
        // Item name and tag hits work in both modes.
        let by_name = program_item_targets(&data, "Game", "swo", false, sort, &[]);
        assert_eq!(by_name, vec!["Game~sword"]);
        let by_tag = program_item_targets(&data, "Game", "armor", false, sort, &[]);
        assert_eq!(by_tag, vec!["Game~shield"]);
    }

    fn group_open(ctx: &egui::Context, id: egui::Id) -> bool {
        egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, false).is_open()
    }

    /// Regression: the toggle used to pass `!any_collapsed`, so "Expand all"
    /// only collapsed and the tip/icon never flipped.
    #[test]
    fn collapse_all_button_expands_then_collapses() {
        let ids = [egui::Id::new("collapse_a"), egui::Id::new("collapse_b")];
        let mut harness = egui_kittest::Harness::new_ui(|ui| {
            collapse_all_button(ui, ids, |ctx, open| {
                set_collapsing_openness(ctx, ids, open);
            });
        });
        harness.run();
        assert!(ids.iter().all(|id| !group_open(&harness.ctx, *id)));
        harness.get_by_label("Expand all").click();
        harness.run();
        assert!(
            ids.iter().all(|id| group_open(&harness.ctx, *id)),
            "Expand all should open every group"
        );
        harness.get_by_label("Collapse all").click();
        harness.run();
        assert!(
            ids.iter().all(|id| !group_open(&harness.ctx, *id)),
            "Collapse all should close every group"
        );
        // Tip (and therefore glyph) must flip with openness.
        assert!(harness.query_by_label("Expand all").is_some());
        assert!(harness.query_by_label("Collapse all").is_none());
    }
}
