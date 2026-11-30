//! Collection and Atlas form bodies.
//!
//! Split out of `draw_form`; see `forms.rs` for the tab dispatch.

use super::super::DataEditor;
use super::*;
use crate::data_editor::form_fields::AtlasMember;
use crate::data_editor_preview::{AtlasMemberMenuAction, AtlasPreviewMember};
use crate::help_text as ht;
use sqyre_persist::{CatalogView, UserSettings};

impl DataEditor {
    pub(super) fn draw_collections_form(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        ctx: FormCtx<'_>,
    ) {
        let catalog = paint.catalog;
        let CatalogPaint {
            icons, previews, ..
        } = paint;
        let FormCtx {
            screen_click,
            active_macro,
            known,
            is_dark,
            ..
        } = ctx;
        let rows = parse_i32(&self.drafts.rows).unwrap_or(1).max(1);
        let cols = parse_i32(&self.drafts.cols).unwrap_or(1).max(1);
        {
            // Collection name == search-area name; offer areas that are free or
            // the currently selected collection (so retarget/rename still works).
            let selected = self.nav.selected_entity.clone();
            let areas: Vec<String> = self
                .nav
                .selected_program
                .as_deref()
                .map(|p| {
                    let res = catalog.resolution_key();
                    let Some(prog) = catalog.get(p) else {
                        return Vec::new();
                    };
                    let keys = prog
                        .search_areas
                        .get(res)
                        .or_else(|| prog.search_areas.values().next())
                        .map(|m| m.keys().cloned().collect::<Vec<_>>())
                        .unwrap_or_default();
                    keys.into_iter()
                        .filter(|sa| {
                            selected.as_deref() == Some(sa.as_str())
                                || !prog.collections.contains_key(sa)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let prog = self.nav.selected_program.clone();
            let mut on_hover = |ui: &mut egui::Ui, resp: &egui::Response, name: &str| {
                if name.is_empty() {
                    return;
                }
                let Some(prog) = prog.as_deref() else {
                    return;
                };
                previews.show_for_entity(ui, resp, catalog, prog, name, PreviewKind::SearchArea);
            };
            let changed = crate::widgets::labeled_searchable_combo(
                ui,
                crate::model_icons::SEARCH_AREA,
                "Search area",
                help::DE_COLLECTION_AREA,
                "collection_sa",
                &mut self.drafts.search_area,
                SearchableComboOpts {
                    options: &areas,
                    empty_text: sqyre_domain::EMPTY_NONE,
                    none_label: None,
                    width: None,
                    on_option_hover: Some(&mut on_hover),
                    option_icon: None,
                    closed_icon: true,
                    option_label: None,
                },
                None,
            );
            if changed {
                if let Some(prog) = self.nav.selected_program.clone() {
                    let name = self.drafts.search_area.clone();
                    self.load_draft_search_area_bounds(catalog, &prog, name.trim());
                } else {
                    self.drafts.monitor = 1;
                    self.drafts.rect = Default::default();
                }
            }
        }
        crate::widgets::wrapped_row(ui, |ui| {
            crate::widgets::num_text_field_opts(
                ui,
                egui_phosphor::regular::ROWS,
                "Rows",
                help::DE_COLLECTION_ROWS,
                &mut self.drafts.rows,
                crate::widgets::NumFieldOpts {
                    width: 80.0,
                    range: 1..=i32::MAX,
                },
            );
            crate::widgets::num_text_field_opts(
                ui,
                egui_phosphor::regular::COLUMNS,
                "Cols",
                help::DE_COLLECTION_COLS,
                &mut self.drafts.cols,
                crate::widgets::NumFieldOpts {
                    width: 80.0,
                    range: 1..=i32::MAX,
                },
            );
        });
        if let (Some(prog), Some(col_name)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) {
            let path = catalog.collection_image_path(&prog, &col_name);
            let capturing = self.jobs.collection_capture_pending.is_some();
            let mut replace = false;
            crate::widgets::wrapped_row(ui, |ui| {
                let tip = if path.is_file() {
                    ht::ED_COLLECTION_IMAGE
                } else {
                    ht::ED_COLLECTION_IMAGE_MISSING
                };
                let img = crate::widgets::icon_button(ui, egui_phosphor::regular::IMAGE, tip);
                show_file_hover(
                    ui,
                    &img,
                    icons,
                    path.as_path(),
                    &format!("{prog}{PROGRAM_DELIMITER}{col_name}"),
                );
                if ui
                    .add_enabled(
                        !capturing,
                        crate::widgets::IconButton::new(
                            egui_phosphor::regular::CAMERA,
                            ht::ED_REPLACE_COLLECTION_IMAGE,
                            None,
                        ),
                    )
                    .clicked()
                {
                    replace = true;
                }
                if capturing {
                    crate::widgets::brand_spinner(ui);
                }
            });
            if replace && !capturing {
                let col = ProgramCollection {
                    name: col_name.clone(),
                    rows,
                    cols,
                };
                if let Err(e) = self.start_collection_capture(catalog, &prog, &col, None) {
                    self.set_err(e);
                }
            }
        }
        self.paint_monitor_slot(ui);
        let (lx, ty, rx, by) = form_desktop_area(
            catalog,
            self.drafts.monitor,
            &self.drafts.rect.left,
            &self.drafts.rect.top,
            &self.drafts.rect.right,
            &self.drafts.rect.bottom,
        );
        self.sync_coord_preview_view();
        let refresh = if self.previews.take_force() {
            crate::preview_tooltip::PreviewRefresh::Hard
        } else {
            crate::preview_tooltip::PreviewRefresh::None
        };
        let (rect, preview_image_size) = previews.paint_search_area_panel(
            ui,
            lx,
            ty,
            rx,
            by,
            Some((rows, cols)),
            refresh,
            &mut self.previews.coord.transform,
        );
        self.paint_search_area_tail(
            ui,
            rect,
            preview_image_size,
            (lx, ty, rx, by),
            screen_click,
            ht::ED_REC_AREA,
            "Recording… click two corners.",
            known,
            is_dark,
            active_macro,
        );
    }

    pub(super) fn draw_atlases_form(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        settings: &UserSettings,
    ) {
        let catalog = paint.catalog;
        let CatalogPaint {
            icons, previews, ..
        } = paint;
        paint_name_field(ui, &mut self.drafts.name);
        let available: Vec<String> = self
            .nav
            .selected_program
            .as_deref()
            .and_then(|p| catalog.get(p))
            .map(|prog| {
                prog.collections
                    .keys()
                    .filter(|k| !self.drafts.atlas.members.iter().any(|m| m.name == **k))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        {
            let prog = self.nav.selected_program.clone();
            let mut on_hover = |ui: &mut egui::Ui, resp: &egui::Response, name: &str| {
                if name.is_empty() {
                    return;
                }
                let Some(prog) = prog.as_deref() else {
                    return;
                };
                previews.show_for_entity(ui, resp, catalog, prog, name, PreviewKind::Collection);
            };
            let can_add = !self.drafts.atlas.add.trim().is_empty();
            let mut add_clicked = false;
            let mut trailing = |ui: &mut egui::Ui| {
                if crate::widgets::add_button(ui, "Add collection", can_add).clicked() {
                    add_clicked = true;
                }
            };
            let _ = crate::widgets::labeled_searchable_combo(
                ui,
                crate::model_icons::COLLECTION,
                "Collections",
                help::DE_ATLAS_MEMBERS,
                "atlas_add_member",
                &mut self.drafts.atlas.add,
                SearchableComboOpts {
                    options: &available,
                    empty_text: "(add collection)",
                    none_label: None,
                    width: None,
                    on_option_hover: Some(&mut on_hover),
                    option_icon: None,
                    closed_icon: true,
                    option_label: None,
                },
                Some(&mut trailing),
            );
            if add_clicked {
                let name = self.drafts.atlas.add.trim().to_string();
                if !name.is_empty() && !self.drafts.atlas.members.iter().any(|m| m.name == name) {
                    self.drafts.atlas.members.push(AtlasMember {
                        name,
                        enabled: true,
                    });
                }
                self.drafts.atlas.add.clear();
            }
        }
        let mut picked = None;
        for member in &self.drafts.atlas.members {
            let (row, action) = paint_atlas_member_row(ui, member);
            if let Some(prog) = self.nav.selected_program.as_deref() {
                previews.show_for_entity(
                    ui,
                    &row,
                    catalog,
                    prog,
                    &member.name,
                    PreviewKind::Collection,
                );
            }
            if let Some(action) = action {
                picked = Some((member.name.clone(), action));
            }
        }
        let plane = {
            let preview_members: Vec<AtlasPreviewMember<'_>> = self
                .drafts
                .atlas
                .members
                .iter()
                .map(|member| AtlasPreviewMember {
                    name: &member.name,
                    enabled: member.enabled,
                })
                .collect();
            if let (Some(prog), Some(atlas_name)) = (
                self.nav.selected_program.clone(),
                self.nav.selected_entity.clone(),
            ) {
                let key = (prog.clone(), atlas_name.clone());
                self.previews.atlas.sync_key(key);
                paint_zoomable_atlas_preview(
                    ui,
                    icons,
                    catalog,
                    &prog,
                    &preview_members,
                    &mut self.previews.atlas.transform,
                )
            } else if !preview_members.is_empty() {
                self.nav.selected_program.clone().and_then(|prog| {
                    paint_zoomable_atlas_preview(
                        ui,
                        icons,
                        catalog,
                        &prog,
                        &preview_members,
                        &mut self.previews.atlas.transform,
                    )
                })
            } else {
                None
            }
        };
        if let Some((name, action)) = picked.or(plane) {
            self.apply_atlas_member_action(&name, action, catalog, settings);
        }
    }

    /// Edit, Disable/Enable, or Delete on one atlas member. Draft-only until Update.
    /// Edit switches to that collection and drops unsaved atlas edits, same as the tab combo.
    pub(crate) fn apply_atlas_member_action(
        &mut self,
        name: &str,
        action: AtlasMemberMenuAction,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        match action {
            AtlasMemberMenuAction::Edit => {
                let Some(prog) = self.nav.selected_program.clone() else {
                    return;
                };
                self.switch_tab(EditorTab::Collections, catalog, settings);
                self.select_entity(&prog, name, catalog, settings);
            }
            AtlasMemberMenuAction::ToggleEnabled => {
                if let Some(member) = self
                    .drafts
                    .atlas
                    .members
                    .iter_mut()
                    .find(|member| member.name == name)
                {
                    member.enabled = !member.enabled;
                }
            }
            AtlasMemberMenuAction::Delete => {
                self.drafts
                    .atlas
                    .members
                    .retain(|member| member.name != name);
            }
        }
    }
}

fn atlas_member_label(member: &AtlasMember) -> String {
    if member.enabled {
        member.name.clone()
    } else {
        format!("{} (disabled)", member.name)
    }
}

fn atlas_member_color(ui: &egui::Ui, enabled: bool) -> egui::Color32 {
    if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals()
            .weak_text_color()
            .gamma_multiply(crate::tree_chrome::DISABLED_ROW_OPACITY)
    }
}

/// Full-width collection row. Right-click opens Edit, Disable/Enable, and Delete.
fn paint_atlas_member_row(
    ui: &mut egui::Ui,
    member: &AtlasMember,
) -> (egui::Response, Option<AtlasMemberMenuAction>) {
    let label = atlas_member_label(member);
    let color = atlas_member_color(ui, member.enabled);
    let row_h = crate::paint_metrics::row_height(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_h),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.clone()));
    crate::widgets::controls::paint_keyboard_focus_ring(ui, rect, &resp);

    let font = egui::TextStyle::Body.resolve(ui.style());
    let icon = crate::widgets::elide::single_line_galley(
        ui,
        crate::model_icons::COLLECTION,
        font.clone(),
        color,
        row_h,
    );
    let gap = ui.spacing().item_spacing.x;
    let text_x = rect.left() + icon.size().x + gap;
    let name = crate::widgets::elide::single_line_galley(
        ui,
        &label,
        font,
        color,
        (rect.right() - text_x).max(0.0),
    );
    let painter = ui.painter();
    painter.galley(
        egui::pos2(rect.left(), rect.center().y - icon.size().y * 0.5),
        icon,
        color,
    );
    painter.galley(
        egui::pos2(text_x, rect.center().y - name.size().y * 0.5),
        name,
        color,
    );

    let menu_id = ui.id().with(("atlas_member_menu", member.name.as_str()));
    let action = crate::widgets::rect_context_menu(ui, menu_id, rect, Some(&resp), |ui| {
        crate::data_editor_preview::atlas_member_menu(ui, member.enabled)
    })
    .flatten();
    (resp, action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use sqyre_persist::{ProgramCatalog, ProgramCollection};

    struct EditorProbe {
        editor: DataEditor,
        catalog: ProgramCatalog,
        settings: UserSettings,
    }

    fn probe() -> EditorProbe {
        let mut catalog = ProgramCatalog::default();
        catalog.create_program("Game").unwrap();
        catalog
            .upsert_collection(
                "Game",
                ProgramCollection {
                    name: "Bag".into(),
                    rows: 2,
                    cols: 2,
                },
            )
            .unwrap();
        let mut editor = DataEditor::default();
        editor.nav.open = true;
        editor.nav.tab = EditorTab::Atlases;
        editor.nav.selected_program = Some("Game".into());
        editor.nav.selected_entity = Some("Inv".into());
        editor.drafts.atlas.members = vec![AtlasMember {
            name: "Bag".into(),
            enabled: true,
        }];
        EditorProbe {
            editor,
            catalog,
            settings: UserSettings::default(),
        }
    }

    fn paint_probe(ui: &mut egui::Ui, probe: &mut EditorProbe) {
        let members = probe.editor.drafts.atlas.members.clone();
        let mut picked = None;
        for member in &members {
            let (_row, action) = paint_atlas_member_row(ui, member);
            if let Some(action) = action {
                picked = Some((member.name.clone(), action));
            }
        }
        if let Some((name, action)) = picked {
            probe.editor.apply_atlas_member_action(
                &name,
                action,
                CatalogView::from(&probe.catalog),
                &probe.settings,
            );
        }
    }

    fn secondary_at(
        harness: &mut egui_kittest::Harness<'_, EditorProbe>,
        pos: egui::Pos2,
        pressed: bool,
    ) {
        let input = harness.input_mut();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn open_member_menu(harness: &mut egui_kittest::Harness<'_, EditorProbe>, label: &str) {
        harness.run_steps(2);
        let pos = harness.get_by_label(label).rect().center();
        secondary_at(harness, pos, true);
        harness.run_steps(1);
        secondary_at(harness, pos, false);
        harness.run_steps(1);
    }

    fn member_harness() -> egui_kittest::Harness<'static, EditorProbe> {
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(360.0, 240.0))
            .build_ui_state(paint_probe, probe())
    }

    #[test]
    fn atlas_member_menu_offers_edit_disable_and_delete() {
        let mut harness = member_harness();
        open_member_menu(&mut harness, "Bag");
        assert!(harness.query_by_label("Edit").is_some());
        assert!(harness
            .query_by_label(crate::tree_chrome::MENU_DISABLE)
            .is_some());
        assert!(harness.query_by_label("Delete").is_some());
        assert!(harness
            .query_by_label(crate::tree_chrome::MENU_ENABLE)
            .is_none());
    }

    #[test]
    fn disabled_atlas_member_is_labeled_and_offers_enable() {
        let mut harness = member_harness();
        open_member_menu(&mut harness, "Bag");
        harness
            .get_by_label(crate::tree_chrome::MENU_DISABLE)
            .click_accesskit();
        harness.run();
        assert!(!harness.state().editor.drafts.atlas.members[0].enabled);
        open_member_menu(&mut harness, "Bag (disabled)");
        assert!(harness
            .query_by_label(crate::tree_chrome::MENU_DISABLE)
            .is_none());
        assert!(harness
            .query_by_label(crate::tree_chrome::MENU_ENABLE)
            .is_some());
    }

    #[test]
    fn delete_removes_atlas_member_from_the_draft() {
        let mut harness = member_harness();
        open_member_menu(&mut harness, "Bag");
        harness.get_by_label("Delete").click_accesskit();
        harness.run();
        assert!(harness.state().editor.drafts.atlas.members.is_empty());
    }

    #[test]
    fn edit_atlas_member_opens_the_collection_tab() {
        let mut harness = member_harness();
        open_member_menu(&mut harness, "Bag");
        harness.get_by_label("Edit").click_accesskit();
        harness.run();
        let editor = &harness.state().editor;
        assert_eq!(editor.nav.tab, EditorTab::Collections);
        assert_eq!(editor.nav.selected_program.as_deref(), Some("Game"));
        assert_eq!(editor.nav.selected_entity.as_deref(), Some("Bag"));
        assert_eq!(editor.drafts.search_area, "Bag");
    }
}
