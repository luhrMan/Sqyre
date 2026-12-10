//! Right-panel entity list (cached against catalog generation).

use super::nav::ListCache;
use super::tabs::SearchScope;
use super::{DataEditor, EditorTab};
use crate::data_editor::preview::show_file_hover;
use crate::editor_programs::{editor_program_names, is_editor_listed_program};
use crate::help;
use crate::help::chrome as ht;
use crate::icons::cache::IconCache;
use crate::model::program_entities;
use crate::preview_tooltip::PreviewTooltipCache;
use egui;
use sqyre_domain::{CoordKind, ProgramEntityKind};
use sqyre_persist::{CatalogView, OverlayButtonConfig, ProgramSearchArea, UserSettings};
use std::cell::Cell;
use std::collections::HashMap;

impl DataEditor {
    /// Expand/collapse-all for All-programs entity lists. Sits beside the
    /// list-scope funnel and is omitted unless that grouped view is active.
    pub(crate) fn paint_list_expand_collapse(&self, ui: &mut egui::Ui, catalog: CatalogView<'_>) {
        if !matches!(self.nav.search_scope, SearchScope::AllPrograms) {
            return;
        }
        let program_names: Vec<String> = editor_program_names(catalog).cloned().collect();
        if program_names.is_empty() {
            return;
        }
        let tab = self.nav.tab;
        if !matches!(
            tab,
            EditorTab::Entity(ProgramEntityKind::Item) | EditorTab::MatchCheck
        ) {
            crate::layout::expand_collapse_all_button(ui, list_id(tab));
            return;
        }
        let ids: Vec<egui::Id> = program_names
            .iter()
            .map(|n| crate::pickers::items_icon_grid_collapse_id(n))
            .collect();
        crate::pickers::collapse_all_button(ui, ids.iter().copied(), |ctx, open| {
            crate::pickers::set_items_icon_grid_openness(
                ctx,
                program_names.iter().map(|n| n.as_str()),
                open,
            );
        });
    }

    pub(crate) fn draw_entities(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        previews: &mut PreviewTooltipCache,
        settings: &mut UserSettings,
    ) -> Option<OverlayEnable> {
        match self.nav.tab {
            // The program list in the left panel is the Programs tab's list.
            EditorTab::Programs => None,
            EditorTab::Entity(ProgramEntityKind::Item) | EditorTab::MatchCheck => {
                self.draw_items_grid(ui, catalog, icons, settings);
                None
            }
            _ => self.draw_entity_list(ui, catalog, icons, previews, settings),
        }
    }

    /// Items / Match Check: the program item icon grid (grids are not lists).
    fn draw_items_grid(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        settings: &mut UserSettings,
    ) {
        let grouped = matches!(self.nav.search_scope, SearchScope::AllPrograms);
        // The query field lives in the window header, not the pane.
        let opts = crate::layout::SearchListOpts {
            id_salt: Some("data_editor_items"),
            ..Default::default()
        };
        let mut item_selection: Vec<String> = match (
            self.nav.selected_program.as_deref(),
            self.nav.selected_entity.as_deref(),
        ) {
            (Some(p), Some(e)) => vec![format!("{p}{}{e}", sqyre_domain::PROGRAM_DELIMITER)],
            _ => Vec::new(),
        };
        let mut clicked_program: Option<String> = None;
        let mut delete_target: Option<(String, String)> = None;
        // The header row owns the field; the pane shows none, so this copy
        // is never edited.
        let mut search = self.nav.search.clone();
        let scroll_to = Cell::new(std::mem::take(&mut self.nav.scroll_entities_to_selection));
        crate::layout::search_list(ui, &mut search, opts, |ui, q| {
            let mut visible = 0usize;
            ui.set_max_width(ui.available_width());
            let mut item_menu = |ui: &mut egui::Ui, target: &str| {
                if crate::widgets::menu_item_danger(ui, "Delete", true) {
                    if let Some((prog, item)) = target.split_once(sqyre_domain::PROGRAM_DELIMITER) {
                        delete_target = Some((prog.to_string(), item.to_string()));
                    }
                }
            };
            // Match Check reuses the items grid read-only.
            let menu: Option<&mut crate::pickers::IconCellMenu<'_>> =
                if matches!(self.nav.tab, EditorTab::Entity(ProgramEntityKind::Item)) {
                    Some(&mut item_menu)
                } else {
                    None
                };
            let sort = settings.ui.data_editor_items_sort;
            let tag_priority = settings.ui.data_editor_items_tag_priority.as_slice();
            if grouped {
                // Program accordion (grid manages its own scroll flag).
                let mut grid_scroll = scroll_to.get();
                crate::pickers::paint_items_icon_grid(
                    ui,
                    catalog,
                    icons,
                    q,
                    &mut item_selection,
                    &mut clicked_program,
                    crate::pickers::ItemsGridOpts {
                        multi: false,
                        selected_program: self.nav.selected_program.as_deref(),
                        compact_program_headers: settings.ui.compact_program_headers,
                        show_empty_programs: settings.ui.show_empty_program_headers,
                        scroll_to_selected_program: Some(&mut grid_scroll),
                        item_sort: sort,
                        tag_priority,
                        item_menu: menu,
                    },
                );
                scroll_to.set(grid_scroll);
                visible = catalog
                    .program_names()
                    .filter_map(|prog| {
                        let pdata = catalog.get(prog)?;
                        Some(
                            crate::pickers::program_item_targets(
                                pdata,
                                prog,
                                q,
                                true,
                                sort,
                                tag_priority,
                            )
                            .len(),
                        )
                    })
                    .sum();
            } else if let Some(prog) = self.nav.selected_program.clone() {
                // Flat grid of just the selected program's items.
                if let Some(pdata) = catalog.get(&prog) {
                    let targets = crate::pickers::program_item_targets(
                        pdata,
                        &prog,
                        q,
                        false,
                        sort,
                        tag_priority,
                    );
                    visible = crate::pickers::paint_program_items_grid(
                        ui,
                        catalog,
                        icons,
                        &targets,
                        &mut item_selection,
                        false,
                        menu,
                    );
                }
            }
            crate::widgets::list_vacancy(ui, q, visible, "items");
        });
        self.nav.scroll_entities_to_selection = scroll_to.get();
        if let Some((prog, entity)) = delete_target {
            self.select_entity(&prog, &entity, catalog, settings);
            self.request_delete_selected();
        } else if let Some(prog) = clicked_program {
            self.select_program(&prog, catalog, settings);
        } else if let Some(target) = item_selection.first() {
            if let Some((prog, item)) = target.split_once(sqyre_domain::PROGRAM_DELIMITER) {
                let changed = self.nav.selected_program.as_deref() != Some(prog)
                    || self.nav.selected_entity.as_deref() != Some(item);
                if changed {
                    self.select_entity(prog, item, catalog, settings);
                }
            }
        }
    }

    /// Coordinates, masks, atlases, screen caps, and overlay buttons on the
    /// shared [`crate::layout::ListView`]. Rows are keyed `(program, entity)`.
    fn draw_entity_list(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        previews: &mut PreviewTooltipCache,
        settings: &mut UserSettings,
    ) -> Option<OverlayEnable> {
        let tab = self.nav.tab;
        // Entity tabs list only the selected program by default; the All
        // programs scope groups every program under a header.
        let grouped = matches!(self.nav.search_scope, SearchScope::AllPrograms);
        let search = self.nav.search.clone();
        let q = crate::text::Query::new(&search);
        let ctx = ui.ctx().clone();
        let mut program_icons: HashMap<String, egui::TextureId> = HashMap::new();
        let mut icon_of = |icons: &mut IconCache, prog: &str| {
            let tex = icons.for_program(&ctx, catalog, prog).map(|t| t.id());
            if let Some(tex) = tex {
                program_icons.insert(prog.to_owned(), tex);
            }
            tex
        };

        let mut rows: Vec<crate::layout::ListRow<RowKey>> = Vec::new();
        let mut declared: Vec<String> = Vec::new();
        let mut overlay_buttons: HashMap<String, OverlayButtonConfig> = HashMap::new();
        let in_collection = tab == EditorTab::ScreenCap
            && sqyre_domain::CoordinateRef(self.drafts.search_area.clone()).is_collection();
        match tab {
            EditorTab::Entity(ProgramEntityKind::OverlayButton) => {
                let live_preview = self.overlay_edit_preview();
                let progs: Vec<String> = if grouped {
                    editor_program_names(catalog).cloned().collect()
                } else {
                    self.nav.selected_program.clone().into_iter().collect()
                };
                for prog in &progs {
                    let buttons: Vec<_> = catalog
                        .get(prog)
                        .into_iter()
                        .flat_map(|p| p.overlay_buttons.values())
                        .collect();
                    if grouped && (settings.ui.show_empty_program_headers || !buttons.is_empty()) {
                        let _ = icon_of(icons, prog);
                        declared.push(prog.clone());
                    }
                    for btn in buttons {
                        let paint = live_preview
                            .as_ref()
                            .filter(|p| p.id == btn.id)
                            .unwrap_or(btn);
                        let mut row = crate::layout::ListRow::new(
                            (prog.clone(), btn.name.clone()),
                            &btn.name,
                        )
                        .weak(!btn.enabled);
                        if !btn.enabled {
                            row = row.hover(ht::ED_ROW_DISABLED);
                        }
                        if grouped {
                            row = row.group(prog.clone());
                        }
                        rows.push(row);
                        overlay_buttons.insert(btn.id.clone(), paint.clone());
                    }
                }
            }
            EditorTab::Entity(ProgramEntityKind::Point)
            | EditorTab::Entity(ProgramEntityKind::SearchArea)
            | EditorTab::Entity(ProgramEntityKind::Mask)
            | EditorTab::Entity(ProgramEntityKind::Atlas)
            | EditorTab::ScreenCap => {
                for prog in self.grouped_program_list(catalog, grouped) {
                    let entities = self.entity_names(catalog, &prog);
                    if grouped && (settings.ui.show_empty_program_headers || !entities.is_empty()) {
                        let _ = icon_of(icons, &prog);
                        declared.push(prog.clone());
                    }
                    for ent in entities {
                        let mut row = crate::layout::ListRow::new((prog.clone(), ent.clone()), ent);
                        if grouped {
                            row = row.group(prog.clone());
                        }
                        rows.push(row);
                    }
                }
            }
            EditorTab::Programs
            | EditorTab::Entity(ProgramEntityKind::Item)
            | EditorTab::MatchCheck => {
                unreachable!("programs list in the left panel; items use the icon grid")
            }
        }

        let selected = match (
            tab,
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) {
            (EditorTab::ScreenCap, Some(_), Some(_)) if in_collection => None,
            (_, Some(p), Some(e)) => Some((p, e)),
            _ => None,
        };
        let kind = tab.listed_kind().and_then(|k| k.spec().coord_kind);
        let scroll = std::mem::take(&mut self.nav.scroll_entities_to_selection);
        let mut list =
            crate::layout::ListView::<RowKey, RowAction>::new(list_id(tab), tab_noun(tab))
                .order(crate::layout::ListOrder::Given)
                .query(q)
                .selected(selected)
                .groups(declared)
                .select_groups(true)
                .selected_group(self.nav.selected_program.clone())
                .group_icons(|prog| program_icons.get(prog).copied().into_iter().collect())
                .compact_groups(settings.ui.compact_program_headers)
                .separators(!grouped)
                .scroll_to_selected(scroll)
                .row_menu(|ui, (prog, ent)| {
                    if tab == EditorTab::Entity(ProgramEntityKind::OverlayButton) {
                        let id = sqyre_persist::overlay_button_id(prog, ent);
                        let enabled = overlay_buttons.get(&id).is_some_and(|b| b.enabled);
                        let mut on = enabled;
                        if ui
                            .add(
                                crate::widgets::Checkbox::new(&mut on, "Enabled")
                                    .tip(help::DE_OVERLAY_ENABLED),
                            )
                            .changed()
                        {
                            return Some(RowAction::SetEnabled(id, on));
                        }
                        let button = sqyre_domain::EntityKind::Of(ProgramEntityKind::OverlayButton);
                        if button.spec().is_fixed(ent) {
                            return None;
                        }
                    }
                    crate::widgets::menu_item_danger(ui, "Delete", true)
                        .then(|| RowAction::Delete(prog.clone(), ent.clone()))
                })
                .row_hover(|ui, resp, (prog, ent)| {
                    if let Some(kind) = kind {
                        previews.show_for_entity(ui, resp, catalog, prog, ent, kind);
                    } else if tab == EditorTab::Entity(ProgramEntityKind::Mask) {
                        show_file_hover(
                            ui,
                            resp,
                            icons,
                            &catalog.mask_image_path(prog, ent),
                            &format!("{prog}~{ent}"),
                        );
                    }
                });
        if tab == EditorTab::Entity(ProgramEntityKind::OverlayButton) {
            list = list
                .size(crate::layout::RowSize::Thumb)
                .row_leading(|ui, (prog, ent), side| {
                    let id = sqyre_persist::overlay_button_id(prog, ent);
                    if let Some(btn) = overlay_buttons.get(&id) {
                        paint_overlay_list_thumb(ui, btn, side);
                    }
                });
        }
        if tab == EditorTab::ScreenCap {
            list = list.row_trailing(|ui, (prog, ent)| {
                let (rows, cols) = search_area_grid(catalog, prog, ent)?;
                ((rows > 1 || cols > 1)
                    && ui
                        .add(crate::widgets::Button::icon(
                            crate::icons::COLLECTION,
                            "Pick cells",
                        ))
                        .clicked())
                .then(|| RowAction::PickCells(prog.clone(), ent.clone(), rows, cols))
            });
        }
        let out = list.show(ui, &rows);

        let mut enable = None;
        match out.action {
            Some(RowAction::Delete(prog, entity)) => {
                self.select_entity(&prog, &entity, catalog, settings);
                self.request_delete_selected();
            }
            Some(RowAction::SetEnabled(id, enabled)) => {
                enable = Some(OverlayEnable { id, enabled })
            }
            Some(RowAction::PickCells(prog, ent, rows, cols)) => {
                self.open_screencap_cells(&prog, &ent, rows, cols);
            }
            None => {}
        }
        if let Some(prog) = out.group_clicked {
            self.select_program(&prog, catalog, settings);
        } else if let Some((prog, ent)) = out.selected {
            self.select_entity(&prog, &ent, catalog, settings);
        }
        enable
    }

    /// Cached entity keys for `program` on the current tab.
    pub(crate) fn entity_names(&mut self, catalog: CatalogView<'_>, program: &str) -> Vec<String> {
        self.ensure_list_cache(catalog);
        self.nav
            .list_cache
            .entities_by_program
            .get(program)
            .cloned()
            .unwrap_or_default()
    }

    /// Programs to iterate for the current list scope (grouped = all, else selection).
    fn grouped_program_list(&mut self, catalog: CatalogView<'_>, grouped: bool) -> Vec<String> {
        self.ensure_list_cache(catalog);
        if grouped {
            self.nav.list_cache.program_names.clone()
        } else {
            self.nav.selected_program.clone().into_iter().collect()
        }
    }

    pub(crate) fn ensure_list_cache(&mut self, catalog: CatalogView<'_>) {
        let gen = catalog.generation();
        let res = catalog.resolution_key();
        if self.nav.list_cache.catalog_generation == gen
            && self.nav.list_cache.resolution_key == res
            && self.nav.list_cache.tab == self.nav.tab
        {
            return;
        }
        self.rebuild_list_cache(catalog);
    }

    pub(crate) fn rebuild_list_cache(&mut self, catalog: CatalogView<'_>) {
        let gen = catalog.generation();
        let res = catalog.resolution_key().to_string();
        let tab = self.nav.tab;
        let mut entities_by_program: HashMap<String, Vec<String>> = HashMap::new();
        let program_names: Vec<String> = editor_program_names(catalog).cloned().collect();
        for prog in &program_names {
            let names = compute_entity_names(catalog, tab, prog);
            entities_by_program.insert(prog.clone(), names);
        }
        self.nav.list_cache = ListCache {
            catalog_generation: gen,
            resolution_key: res,
            tab,
            program_names,
            entities_by_program,
        };
    }

    pub(crate) fn select_program(
        &mut self,
        name: &str,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        if !is_editor_listed_program(name) {
            return;
        }
        self.nav.selected_program = Some(name.to_string());
        self.nav.selected_entity = None;
        self.load_form(catalog, settings);
    }

    /// Open Coordinates → Points with a filled entity (docs screenshots).
    pub fn open_points_for_tests(&mut self, program: &str, point: &str, catalog: CatalogView<'_>) {
        let settings = UserSettings::default();
        self.switch_tab(
            EditorTab::Entity(ProgramEntityKind::Point),
            catalog,
            &settings,
        );
        self.select_entity(program, point, catalog, &settings);
    }

    pub(crate) fn select_entity(
        &mut self,
        program: &str,
        entity: &str,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        if !is_editor_listed_program(program) {
            return;
        }
        self.nav.selected_program = Some(program.to_string());
        self.nav.selected_entity = Some(entity.to_string());
        self.load_form(catalog, settings);
    }

    /// Screen Cap grid button: open the cell picker for this search area.
    fn open_screencap_cells(&mut self, prog: &str, name: &str, rows: i32, cols: i32) {
        let current = sqyre_domain::CoordinateRef(self.drafts.search_area.clone());
        let initial =
            if current.is_collection() && current.program() == Some(prog) && current.name() == name
            {
                current.cell_selection()
            } else {
                None
            };
        self.nav.selected_program = Some(prog.to_string());
        self.nav.selected_entity = Some(name.to_string());
        self.prompts.window_picker = crate::pickers::ActivePicker::Coord {
            kind: CoordKind::SearchArea,
            search: String::new(),
            value: self.drafts.search_area.clone(),
            cell_pick: Some(
                crate::pickers::CollectionCellPick::new(prog, name, rows, cols)
                    .with_initial_sel(initial),
            ),
            scroll_to_selection: false,
        };
    }
}

/// `(program, entity)`.
type RowKey = (String, String);

/// What a row menu / row button asked for this frame.
/// An overlay button's Enabled toggle from its list row menu; applied by
/// [`DataEditor::paint_entities`], which can save the catalog.
pub(crate) struct OverlayEnable {
    /// Overlay viewport id.
    pub(crate) id: String,
    pub(crate) enabled: bool,
}

enum RowAction {
    /// Delete one of a program's entities.
    Delete(String, String),
    /// Overlay button id → enabled.
    SetEnabled(String, bool),
    /// Screen Cap: open the cell picker (program, search area, rows, cols).
    PickCells(String, String, i32, i32),
}

/// One list (and one open / closed group state) per tab.
fn list_id(tab: EditorTab) -> egui::Id {
    egui::Id::new(("data_editor_list", tab))
}

/// Plural for the empty state.
fn tab_noun(tab: EditorTab) -> &'static str {
    match tab {
        EditorTab::Programs => "programs",
        EditorTab::Entity(ProgramEntityKind::OverlayButton) => "overlay buttons",
        EditorTab::ScreenCap => "captures",
        EditorTab::Entity(kind) => kind.spec().plural,
        EditorTab::MatchCheck => ProgramEntityKind::Item.spec().plural,
    }
}

fn search_area_grid(catalog: CatalogView<'_>, program: &str, name: &str) -> Option<(i32, i32)> {
    let res = catalog.resolution_key();
    let pdata = catalog.get(program)?;
    let sa = pdata
        .listed::<ProgramSearchArea>(res)
        .and_then(|bucket| bucket.get(name))?;
    Some((sa.rows.max(1), sa.cols.max(1)))
}

/// Miniature overlay button using the configured fill, border, radius, and icon colors.
fn paint_overlay_list_thumb(ui: &mut egui::Ui, btn: &OverlayButtonConfig, row_h: f32) {
    let icon = crate::icons::overlay::resolve(&btn.icon);
    let thumb = (row_h - 4.0).max(1.0);
    let mut style = crate::icons::overlay::OverlayPaintStyle::from_config(btn);
    let k = thumb / btn.size.max(1.0);
    style.corner_radius *= k;
    style.border_width *= k;
    let _ = crate::icons::overlay::style_preview_button(ui, icon, thumb, &style);
}

fn compute_entity_names(catalog: CatalogView<'_>, tab: EditorTab, program: &str) -> Vec<String> {
    let Some(p) = catalog.get(program) else {
        return Vec::new();
    };
    let res = catalog.resolution_key();
    let Some(kind) = tab.listed_kind() else {
        return Vec::new();
    };
    let mut keys: Vec<(String, String)> = program_entities(p, res, kind)
        .into_iter()
        .map(|e| (e.key.to_string(), e.label.to_string()))
        .collect();
    keys.sort_by(|a, b| {
        a.1.to_ascii_lowercase()
            .cmp(&b.1.to_ascii_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    keys.into_iter().map(|(k, _)| k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A catalog loaded from `yaml`, as `db.yaml` holds programs.
    fn yaml_catalog(yaml: &str) -> ProgramCatalog {
        ProgramCatalog::from_yaml_value(&serde_yaml::from_str(yaml).unwrap()).unwrap()
    }
    use crate::data_editor::nav::EditorNav;
    use sqyre_domain::{ScalarValue, TEMPORARY_PROGRAM};
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramItem, ProgramMask, ProgramPoint};

    fn catalog() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.apply(&[sqyre_persist::EntityOp::create_program("Game")])
            .unwrap();
        cat
    }

    struct ListHarness {
        ed: DataEditor,
        cat: ProgramCatalog,
        icons: IconCache,
        previews: PreviewTooltipCache,
        settings: UserSettings,
    }

    fn points_harness(scope: SearchScope) -> egui_kittest::Harness<'static, ListHarness> {
        let mut cat = catalog();
        for name in ["Gate", "Altar"] {
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                ProgramPoint {
                    name: name.into(),
                    monitor: 1,
                    x: ScalarValue::Int(1),
                    y: ScalarValue::Int(2),
                },
            )])
            .unwrap();
        }
        let ed = DataEditor {
            nav: EditorNav {
                tab: EditorTab::Entity(ProgramEntityKind::Point),
                search_scope: scope,
                selected_program: Some("Game".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        crate::widgets::test_util::harness_ui(
            egui::vec2(300.0, 400.0),
            |ui, h: &mut ListHarness| {
                h.ed.draw_entities(
                    ui,
                    CatalogView::from(&h.cat),
                    &mut h.icons,
                    &mut h.previews,
                    &mut h.settings,
                );
            },
            ListHarness {
                ed,
                cat,
                icons: IconCache::new(),
                previews: PreviewTooltipCache::new(),
                settings: UserSettings::default(),
            },
        )
    }

    #[test]
    fn clicking_a_point_row_selects_it() {
        use egui_kittest::kittest::Queryable;
        let mut harness = points_harness(SearchScope::SelectedProgram);
        harness.run();
        harness.get_by_label("Gate").click();
        harness.run();
        assert_eq!(
            harness.state().ed.nav.selected_entity.as_deref(),
            Some("Gate")
        );
    }

    #[test]
    fn programs_tab_paints_no_entity_list() {
        use egui_kittest::kittest::Queryable;
        let mut harness = points_harness(SearchScope::SelectedProgram);
        harness.state_mut().ed.nav.tab = EditorTab::Programs;
        harness.run();
        assert!(
            harness.query_by_label("Game").is_none(),
            "programs list in the left panel, not the right"
        );
        assert!(harness.query_by_label("Gate").is_none());
    }

    #[test]
    fn all_programs_scope_groups_points_under_a_selectable_program_header() {
        use egui_kittest::kittest::Queryable;
        let mut harness = points_harness(SearchScope::AllPrograms);
        harness.state_mut().ed.nav.selected_entity = Some("Altar".into());
        harness.run();
        assert!(
            harness.query_by_label("Gate").is_some(),
            "group starts open"
        );
        harness.get_by_label("Game").click();
        harness.run();
        let nav = &harness.state().ed.nav;
        assert_eq!(nav.selected_program.as_deref(), Some("Game"));
        assert_eq!(
            nav.selected_entity, None,
            "header click selects the program"
        );
    }

    #[test]
    fn compute_entity_names_sorts_by_display_name() {
        // Keys chosen so key order differs from display-name order, as a
        // hand-edited db.yaml can have them.
        let cat = yaml_catalog(
            "Game:\n  name: Game\n  items:\n    zz:\n      name: Alpha\n    aa:\n      name: Beta\n",
        );
        let names = compute_entity_names(
            CatalogView::from(&cat),
            EditorTab::Entity(ProgramEntityKind::Item),
            "Game",
        );
        assert_eq!(
            names,
            vec!["zz", "aa"],
            "sorted by display name, keys returned"
        );
        // Unknown program → empty.
        assert!(compute_entity_names(
            CatalogView::from(&cat),
            EditorTab::Entity(ProgramEntityKind::Item),
            "Nope"
        )
        .is_empty());
        // Programs / Overlay tabs list no entities.
        assert!(
            compute_entity_names(CatalogView::from(&cat), EditorTab::Programs, "Game").is_empty()
        );
        assert!(compute_entity_names(
            CatalogView::from(&cat),
            EditorTab::Entity(ProgramEntityKind::OverlayButton),
            "Game"
        )
        .is_empty());
    }

    #[test]
    fn compute_entity_names_falls_back_to_key_when_display_blank() {
        // Blank display names are impossible via the validate-upsert path, but
        // can exist in catalogs loaded from older/edited YAML.
        let mut cat =
            yaml_catalog("Game:\n  name: Game\n  masks:\n    maskkey:\n      name: \" \"\n");
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramMask {
                name: "named".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        let names = compute_entity_names(
            CatalogView::from(&cat),
            EditorTab::Entity(ProgramEntityKind::Mask),
            "Game",
        );
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"maskkey".to_string()));
        assert!(names.contains(&"named".to_string()));
    }

    #[test]
    fn compute_entity_names_per_tab() {
        let mut cat = catalog();
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                monitor: 1,
                x: ScalarValue::Int(1),
                y: ScalarValue::Int(2),
            },
        )])
        .unwrap();
        assert_eq!(
            compute_entity_names(
                CatalogView::from(&cat),
                EditorTab::Entity(ProgramEntityKind::Point),
                "Game"
            ),
            vec!["Spawn"]
        );
        // MatchCheck shares the items list.
        assert_eq!(
            compute_entity_names(CatalogView::from(&cat), EditorTab::MatchCheck, "Game"),
            compute_entity_names(
                CatalogView::from(&cat),
                EditorTab::Entity(ProgramEntityKind::Item),
                "Game"
            )
        );
    }

    #[test]
    fn list_cache_refreshes_on_generation_and_tab() {
        let mut cat = catalog();
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        let mut ed = DataEditor {
            nav: EditorNav {
                tab: EditorTab::Entity(ProgramEntityKind::Item),
                ..Default::default()
            },
            ..Default::default()
        };

        assert_eq!(
            ed.entity_names(CatalogView::from(&cat), "Game"),
            vec!["Potion"]
        );
        let gen0 = ed.nav.list_cache.catalog_generation;

        // Mutating the catalog bumps generation → cache rebuild sees the new item.
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramItem {
                name: "Elixir".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        let names = ed.entity_names(CatalogView::from(&cat), "Game");
        assert_eq!(names, vec!["Elixir", "Potion"]);
        assert!(ed.nav.list_cache.catalog_generation > gen0);

        // Switching tabs rebuilds the entity view.
        ed.nav.tab = EditorTab::Entity(ProgramEntityKind::Mask);
        assert!(ed.entity_names(CatalogView::from(&cat), "Game").is_empty());
        assert_eq!(
            ed.nav.list_cache.tab,
            EditorTab::Entity(ProgramEntityKind::Mask)
        );
    }

    #[test]
    fn select_program_and_entity_reject_temporary_program() {
        let mut library = sqyre_persist::Library::new(Vec::new(), Default::default(), catalog());
        library.reset_recording_program().unwrap();
        let cat = library.catalog().clone();
        let settings = UserSettings::default();
        let mut ed = DataEditor::default();

        ed.select_program(TEMPORARY_PROGRAM, CatalogView::from(&cat), &settings);
        assert!(ed.nav.selected_program.is_none());

        ed.select_program("Game", CatalogView::from(&cat), &settings);
        assert_eq!(ed.nav.selected_program.as_deref(), Some("Game"));
        // Selecting a program clears the entity selection.
        ed.nav.selected_entity = Some("old".into());
        ed.select_program("Game", CatalogView::from(&cat), &settings);
        assert!(ed.nav.selected_entity.is_none());

        ed.select_entity(TEMPORARY_PROGRAM, "x", CatalogView::from(&cat), &settings);
        assert_eq!(ed.nav.selected_program.as_deref(), Some("Game"));

        ed.select_entity("Game", "Spawn", CatalogView::from(&cat), &settings);
        assert_eq!(ed.nav.selected_entity.as_deref(), Some("Spawn"));
    }
}
