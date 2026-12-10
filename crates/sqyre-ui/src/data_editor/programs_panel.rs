//! Data Editor left panel: program list (middle) and the editor tabs (bottom
//! bar). The program bar on top lives in [`super::toolbar`].

use super::tabs::EditorSection;
use super::{DataEditor, DataEditorCtx, EditorTab};
use crate::editor_programs::{default_editor_program, editor_program_names};
use crate::icons::cache::IconCache;
use egui;
use sqyre_domain::ProgramEntityKind;
use sqyre_persist::{CatalogView, UserSettings};

/// What the program list's row menu asked for this frame.
enum ProgramAction {
    Delete(String),
}

impl DataEditor {
    /// Entity tabs always work on a program: default to General (first listed
    /// otherwise) until the user picks one. Programs manages its own selection
    /// — auto-picking there would fill the name field and make New clone the
    /// default program.
    pub(super) fn ensure_program_for_tab(
        &mut self,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        if self.nav.selected_program.is_some() || matches!(self.nav.tab, EditorTab::Programs) {
            return;
        }
        if let Some(name) = default_editor_program(catalog) {
            self.select_program(&name, catalog, settings);
        }
    }

    /// How many of the active tab's models `program` has (the program row's
    /// trailing count). `None` on Programs, which has no model kind to count.
    fn tab_model_count(&mut self, catalog: CatalogView<'_>, program: &str) -> Option<usize> {
        match self.nav.tab {
            EditorTab::Programs => None,
            EditorTab::Entity(ProgramEntityKind::OverlayButton) => {
                Some(catalog.get(program)?.overlay_buttons.len())
            }
            _ => Some(self.entity_names(catalog, program).len()),
        }
    }

    /// Left-panel New program: shows the Programs tab and creates a program.
    pub(super) fn new_program(&mut self, env: &mut DataEditorCtx<'_>) {
        self.switch_tab(
            EditorTab::Programs,
            CatalogView::new(env.library.catalog()),
            env.settings,
        );
        self.drafts.name.clear();
        self.on_new(env);
    }

    /// Left-panel program list; each row trails its count of the active tab's
    /// models. A click selects the program on every tab
    /// (the entity list and form follow it); Delete in the row menu shows the
    /// Programs tab and asks to delete that program.
    pub(super) fn draw_programs(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        settings: &UserSettings,
    ) {
        let ctx = ui.ctx().clone();
        let mut rows: Vec<crate::layout::ListRow<String>> = Vec::new();
        for name in editor_program_names(catalog) {
            let mut row = crate::layout::ListRow::new(name.clone(), name);
            if let Some(tex) = icons.for_program(&ctx, catalog, name) {
                row = row.image(tex.id());
            }
            if let Some(count) = self.tab_model_count(catalog, name) {
                row = row.trailing(count.to_string());
            }
            rows.push(row);
        }
        let search = self.nav.program_search.clone();
        let out = crate::layout::ListView::<String, ProgramAction>::new(
            egui::Id::new("data_editor_programs"),
            "programs",
        )
        .order(crate::layout::ListOrder::Given)
        .query(crate::text::Query::new(&search))
        .selected(self.nav.selected_program.clone())
        .separators(true)
        .row_menu(|ui, prog| {
            let fixed = sqyre_domain::EntityKind::Program.spec().is_fixed(prog);
            crate::widgets::menu_item_danger(ui, "Delete", !fixed)
                .then(|| ProgramAction::Delete(prog.clone()))
        })
        .show(ui, &rows);
        match out.action {
            Some(ProgramAction::Delete(prog)) => {
                self.switch_tab(EditorTab::Programs, catalog, settings);
                self.select_program(&prog, catalog, settings);
                self.request_delete_selected();
            }
            None => {
                if let Some(prog) = out.selected {
                    if self.nav.selected_program.as_deref() != Some(prog.as_str()) {
                        self.select_program(&prog, catalog, settings);
                    }
                }
            }
        }
    }

    /// Left bottom bar: the editor tabs as icon buttons, one group per section.
    pub(super) fn draw_tabs(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        let groups: Vec<Vec<(EditorTab, &str, &str)>> = EditorSection::ALL
            .iter()
            .filter(|sec| sec.is_available())
            .map(|sec| {
                sec.subtabs()
                    .iter()
                    .map(|&t| (t, t.icon(), t.label()))
                    .collect()
            })
            .collect();
        if let Some(tab) = crate::layout::shell::icon_tab_groups(
            ui,
            groups.iter().map(Vec::as_slice),
            self.nav.tab,
        ) {
            self.switch_tab(tab, catalog, settings);
            self.ensure_program_for_tab(catalog, settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_editor::nav::EditorNav;
    use egui_kittest::kittest::Queryable;
    use sqyre_domain::ProgramEntityKind;
    use sqyre_persist::ProgramCatalog;

    struct LeftHarness {
        ed: DataEditor,
        cat: ProgramCatalog,
        icons: IconCache,
        settings: UserSettings,
    }

    fn left_harness(nav: EditorNav) -> egui_kittest::Harness<'static, LeftHarness> {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.apply(&[sqyre_persist::EntityOp::create_program("Game")])
            .unwrap();
        cat.apply(&[sqyre_persist::EntityOp::create_program("Editor")])
            .unwrap();
        let harness = crate::widgets::test_util::harness_ui(
            egui::vec2(260.0, 500.0),
            |ui, h: &mut LeftHarness| {
                h.ed.paint_programs(ui, &h.cat, &mut h.icons, &h.settings);
                h.ed.paint_tabs(ui, &h.cat, &h.settings);
            },
            LeftHarness {
                ed: DataEditor {
                    nav,
                    ..Default::default()
                },
                cat,
                icons: IconCache::new(),
                settings: UserSettings::default(),
            },
        );
        crate::theme::install_fonts(&harness.ctx, Default::default());
        harness
    }

    #[test]
    fn clicking_a_tab_button_switches_the_editor_tab() {
        let mut harness = left_harness(EditorNav::default());
        harness.run();
        harness.get_by_label("Search Areas").click();
        harness.run();
        let nav = &harness.state().ed.nav;
        assert_eq!(nav.tab, EditorTab::Entity(ProgramEntityKind::SearchArea));
        assert!(
            nav.selected_program.is_some(),
            "an entity tab always works on a program"
        );
    }

    #[test]
    fn clicking_a_program_selects_it_and_clears_the_entity() {
        let mut harness = left_harness(EditorNav {
            tab: EditorTab::Entity(ProgramEntityKind::Point),
            selected_program: Some("Game".into()),
            selected_entity: Some("Gate".into()),
            ..Default::default()
        });
        harness.run();
        harness.get_by_label("Editor").click();
        harness.run();
        let nav = &harness.state().ed.nav;
        assert_eq!(
            nav.tab,
            EditorTab::Entity(ProgramEntityKind::Point),
            "the tab stays"
        );
        assert_eq!(nav.selected_program.as_deref(), Some("Editor"));
        assert_eq!(nav.selected_entity, None);
    }

    #[test]
    fn tab_model_count_matches_current_tab_models() {
        use sqyre_domain::ScalarValue;
        use sqyre_persist::{OverlayButtonConfig, ProgramItem, ProgramPoint};
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.apply(&[sqyre_persist::EntityOp::create_program("Game")])
            .unwrap();
        for name in ["Potion", "Elixir"] {
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )])
            .unwrap();
        }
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramSearchArea {
                name: "hud".into(),
                monitor: 1,
                left_x: ScalarValue::Int(0),
                top_y: ScalarValue::Int(0),
                right_x: ScalarValue::Int(100),
                bottom_y: ScalarValue::Int(100),
                rows: 1,
                cols: 1,
            },
        )])
        .unwrap();
        cat.apply(&[sqyre_persist::EntityOp::create_program("Other")])
            .unwrap();
        for (prog, name) in [("Game", "b1"), ("Game", "b2"), ("Other", "b3")] {
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                prog,
                OverlayButtonConfig::new(name, ""),
            )])
            .unwrap();
        }
        let mut ed = DataEditor::default();
        let view = CatalogView::from(&cat);
        for (tab, want) in [
            (EditorTab::Entity(ProgramEntityKind::Item), Some(2)),
            (EditorTab::Entity(ProgramEntityKind::Point), Some(1)),
            (EditorTab::ScreenCap, Some(1)),
            (EditorTab::Entity(ProgramEntityKind::OverlayButton), Some(2)),
            (EditorTab::Programs, None),
        ] {
            ed.nav.tab = tab;
            assert_eq!(ed.tab_model_count(view, "Game"), want, "{tab:?}");
        }
    }

    #[test]
    fn program_rows_trail_the_active_tab_count() {
        let mut harness = left_harness(EditorNav {
            tab: EditorTab::Entity(ProgramEntityKind::Point),
            selected_program: Some("Game".into()),
            ..Default::default()
        });
        harness
            .state_mut()
            .cat
            .apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                sqyre_persist::ProgramPoint {
                    name: "Gate".into(),
                    monitor: 1,
                    x: sqyre_domain::ScalarValue::Int(1),
                    y: sqyre_domain::ScalarValue::Int(2),
                },
            )])
            .unwrap();
        harness.run();
        assert!(harness.query_by_label("1").is_some(), "Game has one point");
        assert!(harness.query_by_label("0").is_some(), "Editor has none");
        harness.state_mut().ed.nav.tab = EditorTab::Programs;
        harness.run();
        assert!(
            harness.query_by_label("1").is_none(),
            "Programs has no count"
        );
    }

    #[test]
    fn program_search_filters_the_program_list() {
        let mut harness = left_harness(EditorNav::default());
        harness.run();
        assert!(harness.query_by_label("Game").is_some());
        harness.state_mut().ed.nav.program_search = "edi".into();
        harness.run();
        assert!(harness.query_by_label("Editor").is_some());
        assert!(harness.query_by_label("Game").is_none());
    }
}
