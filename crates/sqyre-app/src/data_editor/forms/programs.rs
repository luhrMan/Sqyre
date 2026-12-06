//! Program and Item form bodies.
//!
//! Split out of `draw_form`; see `forms.rs` for the tab dispatch.

use super::super::DataEditor;
use super::*;
use sqyre_persist::CatalogView;
use sqyre_ui::help_text as ht;

impl DataEditor {
    pub(super) fn draw_programs_form(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        ctx: FormCtx<'_>,
    ) -> bool {
        let catalog = paint.catalog;
        let CatalogPaint { icons, .. } = paint;
        let FormCtx { macros, .. } = ctx;
        paint_name_field(ui, &mut self.drafts.name);
        let title = self.drafts.program.window_title.trim().to_string();
        let path = self.drafts.program.process_path.trim().to_string();
        let process_icon = if path.is_empty() {
            None
        } else {
            icons
                .for_process(
                    ui.ctx(),
                    &self.drafts.program.process_path,
                    &self.drafts.program.window_title,
                )
                .or_else(|| {
                    let prog = self.nav.selected_program.as_deref()?;
                    let bound = catalog.get(prog)?;
                    if bound.process_path.trim() != path {
                        return None;
                    }
                    icons.for_path(ui.ctx(), &catalog.process_icon_path(prog))
                })
        };
        let row = paint_running_program_row(ui, process_icon.as_ref(), &path, &title);
        if row.pick {
            self.prompts.window_picker = sqyre_ui::pickers::open_window_picker(
                &self.drafts.program.process_path,
                &self.drafts.program.window_title,
            );
        }
        if row.clear {
            self.drafts.program.process_path.clear();
            self.drafts.program.window_title.clear();
        }
        if let Some(reveal) = row.reveal {
            match open_revealed_path(&reveal) {
                Ok(message) => self.set_ok(message),
                Err(message) => self.set_err(message.to_string()),
            }
        }
        let program_names: Vec<String> = catalog.program_names().cloned().collect();
        let macro_tag_completions =
            sqyre_ui::macro_meta::collect_macro_tag_completions(macros, &program_names);
        let name_tag = self.drafts.name.trim().to_string();
        // The name is a locked tag. Drop a typed duplicate so it is not saved again.
        if !name_tag.is_empty() {
            self.drafts.tags.retain(|tag| tag.trim() != name_tag);
        }
        let mut program_icons = icons.program_name_icons(ui.ctx(), catalog);
        if !name_tag.is_empty() {
            // The name chip follows the draft name. A picked window wins; the
            // saved program icon covers a closed app and a rename in progress.
            let draft_icon = if self.drafts.program.process_path.trim().is_empty() {
                None
            } else {
                icons
                    .for_process(
                        ui.ctx(),
                        &self.drafts.program.process_path,
                        &self.drafts.program.window_title,
                    )
                    .or_else(|| {
                        self.nav
                            .selected_program
                            .as_deref()
                            .and_then(|prog| icons.for_program(ui.ctx(), catalog, prog))
                    })
            };
            match draft_icon {
                Some(tex) => {
                    program_icons.insert(name_tag.clone(), tex);
                }
                None => {
                    program_icons.remove(&name_tag);
                }
            }
        }
        let locked = if name_tag.is_empty() {
            Vec::new()
        } else {
            vec![name_tag]
        };
        sqyre_ui::widgets::tag_chip_editor(
            ui,
            &mut self.drafts.tags,
            &mut self.drafts.tag_draft,
            &macro_tag_completions,
            sqyre_ui::widgets::TagChipOptions {
                label_name: Some("Macro tags"),
                draft_hover: Some(help::DE_PROGRAM_MACRO_TAGS),
                locked: &locked,
                locked_hover: Some(help::DE_PROGRAM_NAME_TAG),
                program_icons: Some(&program_icons),
                ..Default::default()
            },
        )
        .submitted
    }

    pub(super) fn draw_items_form(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
    ) -> bool {
        let catalog = paint.catalog;
        let CatalogPaint { icons, .. } = paint;
        paint_name_field(ui, &mut self.drafts.name);
        let tag_submit = self.paint_item_param_fields(ui, catalog, icons);
        if let (Some(prog), Some(item)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) {
            let target = format!("{prog}{PROGRAM_DELIMITER}{item}");
            self.paint_item_variants_ui(ui, icons, catalog, &target, &item);
        }
        tag_submit
    }

    /// Tags, grid footprint, stack max, and mask — shared by Items and ScreenCap New Item.
    pub(super) fn paint_item_param_fields(
        &mut self,
        ui: &mut egui::Ui,
        catalog: CatalogView<'_>,
        icons: &mut sqyre_ui::icon_cache::IconCache,
    ) -> bool {
        let program_tags = self
            .nav
            .selected_program
            .as_deref()
            .map(|prog| collect_program_item_tags(catalog, prog))
            .unwrap_or_default();
        let program_icons = icons.program_name_icons(ui.ctx(), catalog);
        let tag_submit = sqyre_ui::widgets::tag_chip_editor(
            ui,
            &mut self.drafts.tags,
            &mut self.drafts.tag_draft,
            &program_tags,
            sqyre_ui::widgets::TagChipOptions {
                label_name: Some("Tags"),
                draft_hover: Some(help::DE_TAGS),
                program_icons: Some(&program_icons),
                ..Default::default()
            },
        )
        .submitted;
        sqyre_ui::layout::wrapped_row(ui, |ui| {
            for (icon, label, help_text, value, range) in [
                (
                    egui_phosphor::regular::COLUMNS,
                    "Cols",
                    help::DE_COLS,
                    &mut self.drafts.cols,
                    1..=i32::MAX,
                ),
                (
                    egui_phosphor::regular::ROWS,
                    "Rows",
                    help::DE_ROWS,
                    &mut self.drafts.rows,
                    1..=i32::MAX,
                ),
                (
                    egui_phosphor::regular::STACK,
                    "Stack max",
                    help::DE_STACK_MAX,
                    &mut self.drafts.item.stack_max,
                    0..=i32::MAX,
                ),
            ] {
                sqyre_ui::widgets::num_text_field_opts(
                    ui,
                    icon,
                    label,
                    help_text,
                    value,
                    sqyre_ui::widgets::NumFieldOpts { width: 80.0, range },
                );
            }
        });
        let masks: Vec<String> = self
            .nav
            .selected_program
            .as_deref()
            .and_then(|p| catalog.get(p))
            .map(|p| p.masks.keys().cloned().collect())
            .unwrap_or_default();
        let prog = self.nav.selected_program.clone();
        let mut on_hover = |ui: &mut egui::Ui, resp: &egui::Response, name: &str| {
            if name.is_empty() {
                return;
            }
            let Some(prog) = prog.as_deref() else {
                return;
            };
            show_file_hover(
                ui,
                resp,
                icons,
                &catalog.mask_image_path(prog, name),
                &format!("{prog}~{name}"),
            );
        };
        let _ = sqyre_ui::widgets::labeled_searchable_combo(
            ui,
            sqyre_ui::icons::MASK,
            "Mask",
            help::DE_MASK,
            "item_mask",
            &mut self.drafts.item.mask,
            sqyre_ui::widgets::SearchableComboOpts {
                options: &masks,
                empty_text: sqyre_domain::EMPTY_NONE,
                none_label: Some(sqyre_domain::EMPTY_NONE),
                width: None,
                on_option_hover: Some(&mut on_hover),
                option_icon: None,
                closed_icon: true,
                option_label: None,
            },
            None,
        );
        if let (Some(prog), mask) = (
            self.nav.selected_program.as_deref(),
            self.drafts.item.mask.as_str(),
        ) {
            if !mask.is_empty() {
                if let Some(m) = catalog.get(prog).and_then(|p| p.masks.get(mask)) {
                    let detail = if catalog.mask_image_path(prog, mask).is_file() {
                        "Image mask on disk".to_string()
                    } else if m.shape == sqyre_domain::MaskShape::Circle {
                        format!("Circle @ ({}, {}) r={}", m.center_x, m.center_y, m.radius)
                    } else {
                        format!(
                            "Rectangle @ ({}, {}) {}×{}",
                            m.center_x, m.center_y, m.base, m.height
                        )
                    };
                    ui.weak(detail);
                }
            }
        }
        tag_submit
    }
}

/// What the running-program row asked for this frame.
struct RunningProgramRow {
    pick: bool,
    clear: bool,
    /// Process path whose folder the user asked to open.
    reveal: Option<String>,
}

/// One leading icon (the process icon, or the window glyph), the bound name,
/// and a folder that reveals `process_path`.
///
/// The process icon and the window glyph used to sit side by side. The icon
/// is the picker: click it to choose a window.
fn paint_running_program_row(
    ui: &mut egui::Ui,
    process_icon: Option<&egui::TextureHandle>,
    process_path: &str,
    window_title: &str,
) -> RunningProgramRow {
    let path = process_path.trim();
    let title = window_title.trim();
    // Window title when bound; the path is the name when there is no title.
    // The folder tooltip carries the full path either way.
    let name = if path.is_empty() {
        sqyre_domain::EMPTY_NONE.to_string()
    } else if title.is_empty() {
        path.to_string()
    } else {
        title.to_string()
    };
    let has_bound = !path.is_empty() || !name.is_empty();
    let mut pick = false;
    let mut clear = false;
    let mut reveal = None;
    sqyre_ui::layout::pair_leading(
        ui,
        |ui| {
            pick = match process_icon {
                Some(tex) => sqyre_ui::widgets::image_icon_button(
                    ui,
                    tex,
                    sqyre_ui::widgets::image_view::PROCESS_ICON_SIDE,
                    ht::ED_PICK_WINDOW,
                )
                .clicked(),
                None => {
                    sqyre_ui::widgets::icon_button(ui, sqyre_ui::icons::WINDOW, ht::ED_PICK_WINDOW)
                        .clicked()
                }
            };
        },
        |ui| {
            // Clear sits next to the picker it empties, not at the row's far end.
            if ui
                .add_enabled(
                    has_bound,
                    sqyre_ui::widgets::IconButton::new(
                        egui_phosphor::regular::ERASER,
                        "Clear",
                        has_bound.then_some(sqyre_ui::theme::tokens().run_stop),
                    ),
                )
                .clicked()
            {
                clear = true;
            }
            help::tip(
                ui.label(egui::RichText::new(name.as_str()).monospace()),
                help::DE_RUNNING_PROGRAM,
            );
            if !path.is_empty()
                && sqyre_ui::widgets::icon_button(ui, egui_phosphor::regular::FOLDER, path)
                    .clicked()
            {
                reveal = Some(path.to_string());
            }
        },
    );
    RunningProgramRow {
        pick,
        clear,
        reveal,
    }
}

/// Open the location named by the folder tooltip. Returns the status line.
///
/// Desktop opens the file manager. Android's path is a package name, so the
/// folder opens that package's system App info screen.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct OpenRevealedPathError(String);

fn open_revealed_path(path: &str) -> Result<&'static str, OpenRevealedPathError> {
    let detail = |e: &dyn std::fmt::Display| sqyre_ui::widgets::status_banner::user_error_detail(e);
    #[cfg(target_os = "android")]
    {
        sqyre_android::bridge::open_app_info(path)
            .map(|()| "Opened app info.")
            .map_err(|e| OpenRevealedPathError(format!("Open app info failed: {}", detail(&e))))
    }
    #[cfg(not(target_os = "android"))]
    {
        sqyre_persist::reveal_path_in_file_manager(path)
            .map(|()| "Opened folder.")
            .map_err(|e| OpenRevealedPathError(format!("Open folder failed: {}", detail(&e))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph_centers(output: &egui::FullOutput, glyph: &str) -> Vec<egui::Pos2> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == glyph => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .collect()
    }

    fn paint_row(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        icon: Option<&egui::TextureHandle>,
        path: &str,
        title: &str,
        frame: usize,
    ) -> (egui::FullOutput, RunningProgramRow) {
        let mut row = RunningProgramRow {
            pick: false,
            clear: false,
            reveal: None,
        };
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 240.0),
                )),
                time: Some(frame as f64 * 0.25),
                predicted_dt: 0.25,
                events,
                ..Default::default()
            },
            |ui| {
                ui.ctx()
                    .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
                row = paint_running_program_row(ui, icon, path, title);
            },
        );
        (output, row)
    }

    #[test]
    fn unbound_row_has_one_window_glyph() {
        let ctx = egui::Context::default();
        let (output, row) = paint_row(&ctx, Vec::new(), None, "", "", 0);
        assert_eq!(glyph_centers(&output, sqyre_ui::icons::WINDOW).len(), 1);
        assert!(glyph_centers(&output, egui_phosphor::regular::FOLDER).is_empty());
        assert!(!row.pick);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn process_icon_replaces_the_window_glyph() {
        let ctx = egui::Context::default();
        let tex = ctx.load_texture(
            "cursor-agents",
            egui::ColorImage::filled([4, 4], egui::Color32::RED),
            egui::TextureOptions::LINEAR,
        );
        let (output, _) = paint_row(
            &ctx,
            Vec::new(),
            Some(&tex),
            "/usr/bin/cursor",
            "Cursor Agents",
            0,
        );
        assert!(glyph_centers(&output, sqyre_ui::icons::WINDOW).is_empty());
        assert_eq!(
            glyph_centers(&output, egui_phosphor::regular::FOLDER).len(),
            1
        );
        let tex_id = tex.id();
        assert!(output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Mesh(mesh) if mesh.texture_id == tex_id
        )));
        output.drop_without_applying_deltas();
    }

    fn shows_path(output: &egui::FullOutput, path: &str) -> bool {
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.text().contains(path),
            _ => false,
        })
    }

    #[test]
    fn folder_click_reveals_the_tooltip_path() {
        let ctx = egui::Context::default();
        let path = "/usr/share/cursor/cursor";
        let (output, _) = paint_row(&ctx, Vec::new(), None, path, "Cursor Agents", 0);
        let folder = glyph_centers(&output, egui_phosphor::regular::FOLDER);
        assert_eq!(folder.len(), 1);
        output.drop_without_applying_deltas();
        let pos = folder[0];
        let mut saw_tip = false;
        for frame in 1..6 {
            let (output, _) = paint_row(
                &ctx,
                vec![egui::Event::PointerMoved(pos)],
                None,
                path,
                "Cursor Agents",
                frame,
            );
            saw_tip |= shows_path(&output, path);
            output.drop_without_applying_deltas();
        }
        assert!(saw_tip, "folder tooltip did not show {path}");
        let (output, _) = paint_row(
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            path,
            "Cursor Agents",
            6,
        );
        output.drop_without_applying_deltas();
        let (_, row) = paint_row(
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            path,
            "Cursor Agents",
            7,
        );
        assert_eq!(row.reveal.as_deref(), Some(path));
    }

    #[test]
    fn window_glyph_click_picks_a_window() {
        let ctx = egui::Context::default();
        let (output, _) = paint_row(&ctx, Vec::new(), None, "", "", 0);
        let window = glyph_centers(&output, sqyre_ui::icons::WINDOW);
        assert_eq!(window.len(), 1);
        output.drop_without_applying_deltas();
        let pos = window[0];
        let (output, _) = paint_row(
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            "",
            "",
            1,
        );
        output.drop_without_applying_deltas();
        let (_, row) = paint_row(
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            "",
            "",
            2,
        );
        assert!(row.pick);
    }
}
