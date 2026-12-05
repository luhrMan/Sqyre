//! Item icon variants, mask images, ScreenCap save.

use super::helpers::copy_image_as_png;

/// Why saving a ScreenCap failed.
#[derive(Debug, thiserror::Error)]
pub enum ScreenCapSaveError {
    /// `create_dir_all` for the screen-cap directory failed.
    #[error("{0}")]
    CreateDir(String),
    /// Saving the PNG failed.
    #[error("{0}")]
    Save(String),
}
/// Why a ScreenCap preview image cannot be produced.
#[derive(Debug, thiserror::Error)]
pub enum ScreenCapPreviewError {
    /// Capture rect invalid or empty.
    #[error("{0}: invalid capture dimensions.")]
    InvalidCaptureDimensions(String),
    /// Preview screenshot not ready.
    #[error("{0}: wait for the preview screenshot to finish.")]
    PreviewNotReady(String),
}
/// Why a ScreenCap name is invalid.
#[derive(Debug, thiserror::Error)]
pub enum ScreenCapNameError {
    /// No name entered.
    #[error("{0}: enter a name.")]
    Empty(String),
    /// `sqyre_validate::validate_entity_name` rejected the name.
    #[error("{0}: {1}")]
    InvalidName(String, #[source] sqyre_validate::ValidateError),
}

#[cfg(any(test, feature = "native-runtime"))]
use super::helpers::{parse_i32, unique_name};
use super::{DataEditor, DataEditorCtx, EditorTab, PendingConfirm};
use crate::data_editor_preview::{
    fit_panel, fit_thumbnail, pixel_size_text, variant_display_label, variant_name_from_path,
};
use crate::file_dialogs::PickPurpose;
use crate::icon_cache::IconCache;
use crate::icon_variants::{self, AddVariantError};
use eframe::egui;
use sqyre_domain::{CoordinateRef, Macro, PROGRAM_DELIMITER};
#[cfg(any(test, feature = "native-runtime"))]
use sqyre_persist::ProgramItem;
use sqyre_persist::{screen_cap_path, CatalogView, ProgramCatalog, UserSettings};
#[cfg(feature = "native-runtime")]
use sqyre_validate::{validate_entity_name, validate_item_grid_fields};
#[cfg(feature = "native-runtime")]
use sqyre_vision::invalidate_search_masks_under;

#[cfg(not(feature = "native-runtime"))]
fn invalidate_search_masks_under(_path: &std::path::Path) {}
use std::path::PathBuf;
#[cfg(feature = "native-runtime")]
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
#[cfg(feature = "native-runtime")]
use std::thread;

impl DataEditor {
    pub(crate) fn paint_item_variants_ui(
        &mut self,
        ui: &mut egui::Ui,
        icons: &mut IconCache,
        catalog: CatalogView<'_>,
        target: &str,
        item: &str,
    ) {
        let paths = crate::demo_icons::merged_variant_paths(catalog, target);
        crate::widgets::section_separator(ui);
        // Cap to the visible row width — `set_min_width(available_width)` inside a
        // ScrollArea ratchets content wider than the viewport once a scrollbar
        // appears, which clips the trailing buttons.
        let row_w = ui.available_width().max(0.0);
        let count = crate::widgets::count_text(paths.len());
        let icon_side = crate::widgets::icon_btn_side(ui);
        let need = crate::widgets::text_width(ui, "Icon variants", egui::TextStyle::Button)
            + crate::widgets::text_width(ui, &count, egui::TextStyle::Body)
            + icon_side * 2.0
            + ui.spacing().item_spacing.x * 4.0
            + 16.0;
        if need <= row_w {
            ui.allocate_ui_with_layout(
                crate::widgets::row_min_size(ui, row_w),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(egui::RichText::new("Icon variants").strong());
                    crate::widgets::right_button_row(ui, |ui| {
                        if crate::widgets::add_button(ui, "Add Icon Variant", true).clicked() {
                            self.request_variant_pick();
                        }
                        if crate::widgets::icon_button(ui, "↻", "Refresh").clicked() {
                            icons.invalidate_target(target);
                            for path in &paths {
                                icons.invalidate_path(path);
                            }
                        }
                        crate::widgets::count_suffix(ui, paths.len());
                    });
                },
            );
        } else {
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(egui::RichText::new("Icon variants").strong());
                crate::widgets::count_suffix(ui, paths.len());
                if crate::widgets::icon_button(ui, "↻", "Refresh").clicked() {
                    icons.invalidate_target(target);
                    for path in &paths {
                        icons.invalidate_path(path);
                    }
                }
                if crate::widgets::add_button(ui, "Add Icon Variant", true).clicked() {
                    self.request_variant_pick();
                }
            });
        }
        if paths.is_empty() {
            let fallback = icons.for_target_or_fallback(ui.ctx(), catalog, target);
            let [tw, th] = fallback.size();
            let size = fit_panel(tw as f32, th as f32);
            crate::image_view::add_checkered_image(
                ui,
                &fallback,
                size,
                egui::Sense::hover(),
                0.0,
                crate::image_view::CheckerboardEdge::Flush,
            );
            ui.small(pixel_size_text(tw as i32, th as i32));
            crate::widgets::empty_state(ui, "No icon variants on disk", None, None, None);
            return;
        }
        let on_disk = paths.iter().filter(|p| p.is_file()).count();
        let can_delete = on_disk > 1;
        // Fixed-height cells so each cell is one correctly-measured wrapping unit
        // (a nested `ui.vertical` inside `wrap_unit` overflows instead of moving
        // the whole unit to the next row).
        const VARIANT_CELL_W: f32 = 112.0;
        ui.horizontal_wrapped(|ui| {
            for path in &paths {
                let variant = variant_name_from_path(path, item);
                let is_demo = !path.is_file() && crate::demo_icons::contains(path);
                let deny = is_demo || !can_delete || variant.is_empty() || variant == "Original";
                let tex = icons.for_path(ui.ctx(), path);
                let small_h = ui.text_style_height(&egui::TextStyle::Small);
                let gap_y = ui.spacing().item_spacing.y;
                let img_h = tex
                    .as_ref()
                    .map(|t| {
                        let [tw, th] = t.size();
                        fit_thumbnail(tw as f32, th as f32).y
                    })
                    .unwrap_or_else(|| ui.text_style_height(&egui::TextStyle::Body));
                let label_rows = 1 + usize::from(is_demo) + usize::from(tex.is_some());
                let cell_h = img_h + label_rows as f32 * (small_h + gap_y);
                let cell = ui.allocate_ui_with_layout(
                    egui::vec2(VARIANT_CELL_W, cell_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        match &tex {
                            Some(tex) => {
                                let [tw, th] = tex.size();
                                let size = fit_thumbnail(tw as f32, th as f32);
                                crate::image_view::add_checkered_image(
                                    ui,
                                    tex,
                                    size,
                                    egui::Sense::hover(),
                                    0.0,
                                    crate::image_view::CheckerboardEdge::Flush,
                                );
                                ui.small(pixel_size_text(tw as i32, th as i32));
                            }
                            None => {
                                ui.weak("Missing");
                            }
                        }
                        ui.small(variant_display_label(&variant));
                        if is_demo {
                            ui.weak("demo");
                        }
                    },
                );
                let menu_id = egui::Id::new(("icon_variant_menu", item, &variant));
                if crate::widgets::rect_danger_menu(
                    ui,
                    menu_id,
                    cell.response.rect,
                    Some(&cell.response),
                    "Delete",
                    !deny,
                ) {
                    self.prompts.confirm = Some(PendingConfirm::DeleteVariant {
                        variant: variant.clone(),
                    });
                }
            }
        });
    }

    pub(crate) fn request_variant_pick(&mut self) {
        if self.nav.selected_program.is_none() || self.nav.selected_entity.is_none() {
            self.set_err("Select an item first.");
            return;
        }
        crate::file_dialogs::request(
            PickPurpose::IconVariant,
            "Add icon variant",
            Some(&screen_cap_path()),
        );
    }

    /// Finish [`Self::request_variant_pick`] with the chosen image.
    pub(crate) fn add_picked_variant(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        settings: &UserSettings,
        path: PathBuf,
    ) {
        let (Some(prog), Some(item)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            self.set_err("Select an item first.");
            return;
        };
        let existing = icon_variants::variant_names(catalog, &prog, &item);
        if existing.is_empty() {
            self.add_icon_variant(catalog, icons, settings, "Original", &path);
        } else {
            self.prompts.ask_variant_name(path);
        }
    }

    pub(crate) fn add_icon_variant(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        settings: &UserSettings,
        name: &str,
        source: &std::path::Path,
    ) {
        let (Some(prog), Some(item)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            self.set_err("Select an item first.");
            return;
        };
        match icon_variants::add_variant(catalog, &prog, &item, name, source) {
            Ok(added) => {
                if let Ok(path) = icon_variants::variant_path(catalog, &prog, &item, &added) {
                    icons.invalidate_path(&path);
                }
                let target = format!("{prog}{PROGRAM_DELIMITER}{item}");
                icons.invalidate_target(&target);
                self.set_ok(format!("Added variant “{added}”."));

                crate::sound::play_add_sound_if(
                    settings.sound.play_add_sound,
                    settings.sound.sound_volume,
                    &settings.sound.add_sound_file,
                );
            }
            Err(AddVariantError::Exists(e)) => {
                self.prompts.confirm = Some(PendingConfirm::OverwriteVariant {
                    variant: e.variant_name,
                    source: source.to_path_buf(),
                });
            }
            Err(AddVariantError::Copy(e)) => self.set_err(e.to_string()),
            Err(AddVariantError::Message(err)) => self.set_err(err),
        }
    }

    pub(crate) fn overwrite_icon_variant(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        variant: &str,
        source: &std::path::Path,
    ) {
        let (Some(prog), Some(item)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            return;
        };
        match icon_variants::overwrite_variant(catalog, &prog, &item, variant, source) {
            Ok(()) => {
                if let Ok(path) = icon_variants::variant_path(catalog, &prog, &item, variant) {
                    icons.invalidate_path(&path);
                }
                let target = format!("{prog}{PROGRAM_DELIMITER}{item}");
                icons.invalidate_target(&target);
                self.set_ok(format!("Overwrote variant “{variant}”."));
            }
            Err(e) => self.set_err(e.to_string()),
        }
    }

    pub(crate) fn delete_icon_variant(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        settings: &UserSettings,
        variant: &str,
    ) {
        let (Some(prog), Some(item)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            return;
        };
        let names = icon_variants::variant_names(catalog, &prog, &item);
        if names.len() <= 1 {
            self.set_err("Cannot delete the last icon variant.");
            return;
        }
        if variant == "Original" {
            self.set_err("The 'Original' variant cannot be deleted.");
            return;
        }
        match icon_variants::delete_variant(catalog, &prog, &item, variant) {
            Ok(()) => {
                if let Ok(path) = icon_variants::variant_path(catalog, &prog, &item, variant) {
                    icons.invalidate_path(&path);
                }
                let target = format!("{prog}{PROGRAM_DELIMITER}{item}");
                icons.invalidate_target(&target);
                self.set_ok(format!("Deleted variant “{variant}”."));

                crate::sound::play_delete_sound_if(
                    settings.sound.play_delete_sound,
                    settings.sound.sound_volume,
                    &settings.sound.delete_sound_file,
                );
            }
            Err(e) => self.set_err(e.to_string()),
        }
    }

    pub(crate) fn request_mask_image_pick(&mut self) {
        if self.nav.selected_program.is_none() || self.nav.selected_entity.is_none() {
            self.set_err("Select a mask first.");
            return;
        }
        crate::file_dialogs::request(PickPurpose::MaskImage, "Upload mask image", None);
    }

    /// Finish [`Self::request_mask_image_pick`] with the chosen image.
    pub(crate) fn upload_mask_image(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        src: PathBuf,
    ) {
        let (Some(prog), Some(mask)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            self.set_err("Select a mask first.");
            return;
        };
        let dest = catalog.mask_image_path(&prog, &mask);
        if let Some(parent) = dest.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                self.set_err(format!(
                    "create mask dir: {}",
                    crate::status_banner::user_error_detail(&e)
                ));
                return;
            }
        }
        match copy_image_as_png(&src, &dest) {
            Ok(()) => {
                icons.invalidate_path(&dest);
                invalidate_search_masks_under(&dest);
                sqyre_persist::invalidate_icon_fs_cache_under(&dest);
                self.set_ok("Uploaded mask image.");
            }
            Err(e) => self.set_err(e.to_string()),
        }
    }

    pub(crate) fn remove_mask_image(&mut self, catalog: CatalogView<'_>, icons: &mut IconCache) {
        let (Some(prog), Some(mask)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            return;
        };
        let path = catalog.mask_image_path(&prog, &mask);
        match std::fs::remove_file(&path) {
            Ok(()) => {
                icons.invalidate_path(&path);
                invalidate_search_masks_under(&path);
                sqyre_persist::invalidate_icon_fs_cache_under(&path);
                self.set_ok("Removed mask image.");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                icons.invalidate_path(&path);
                invalidate_search_masks_under(&path);
                sqyre_persist::invalidate_icon_fs_cache_under(&path);
                self.set_ok("Removed mask image.");
            }
            Err(e) => self.set_err(format!("remove mask image: {e}")),
        }
    }

    /// Apply resolved search-area / collection-cell bounds into the form preview
    /// fields. Does **not** change the selected program/entity (Match Check keeps
    /// the chosen item when the search area changes).
    pub(crate) fn apply_search_area_bounds(
        &mut self,
        catalog: CatalogView<'_>,
        coord: &CoordinateRef,
    ) -> bool {
        let macro_ = Macro::new("", 0, vec![]);
        let (lx, ty, rx, by) = match catalog.resolve_search_area(coord, &macro_) {
            Ok(bounds) => bounds,
            Err(e) => {
                self.set_err(format!("{}: {e}", self.nav.tab.label()));
                return false;
            }
        };
        let (monitor, lx, ty, rx, by) = sqyre_persist::absolute_area_to_relative(
            catalog.monitor_rects(),
            lx,
            ty,
            lx,
            ty,
            rx,
            by,
        );
        self.drafts.monitor = monitor;
        self.drafts.rect.load_displays(
            lx.to_string(),
            ty.to_string(),
            rx.to_string(),
            by.to_string(),
        );
        self.drafts.search_area = coord.0.clone();
        self.previews.coord.clear();
        true
    }

    /// Seed ScreenCap form buffers from a search-area or collection-cell reference,
    /// and select that reference as the current entity (Screen Cap list row).
    /// Returns `true` when the reference resolved to desktop bounds.
    pub(crate) fn apply_screen_cap_reference(
        &mut self,
        catalog: CatalogView<'_>,
        coord: CoordinateRef,
    ) -> bool {
        if !self.apply_search_area_bounds(catalog, &coord) {
            return false;
        }
        self.drafts.name = match coord.cell_selection() {
            Some(sel) if sel.len() == 1 => {
                let (row, col) = sel.iter().next().unwrap_or((1, 1));
                format!("{}_r{row}c{col}", coord.name())
            }
            Some(sel) if sel.is_filled_rect() => {
                let (r1, c1, r2, c2) = sel.bounding_range().unwrap_or((1, 1, 1, 1));
                format!("{}_r{r1}c{c1}-r{r2}c{c2}", coord.name())
            }
            Some(sel) => {
                let cells = sel
                    .iter()
                    .map(|(row, col)| format!("r{row}c{col}"))
                    .collect::<Vec<_>>()
                    .join("+");
                format!("{}_{cells}", coord.name())
            }
            None => coord.name().to_string(),
        };
        if let Some(prog) = coord.program() {
            self.nav.selected_program = Some(prog.to_string());
        }
        self.nav.selected_entity = Some(coord.name().to_string());
        true
    }

    #[cfg(feature = "native-runtime")]
    fn screen_cap_name(&self) -> Result<String, ScreenCapNameError> {
        let name = self.drafts.name.trim().to_string();
        if name.is_empty() {
            return Err(ScreenCapNameError::Empty(
                EditorTab::ScreenCap.label().to_string(),
            ));
        }
        validate_entity_name(&name).map_err(|e| {
            ScreenCapNameError::InvalidName(EditorTab::ScreenCap.label().to_string(), e)
        })?;
        Ok(name)
    }

    #[cfg(feature = "native-runtime")]
    fn screen_cap_preview_image(
        &self,
        catalog: CatalogView<'_>,
        previews: &crate::preview_tooltip::PreviewTooltipCache,
    ) -> Result<std::sync::Arc<image::RgbaImage>, ScreenCapPreviewError> {
        let (Some(lx), Some(ty), Some(rx), Some(by)) = super::helpers::form_desktop_area(
            catalog,
            self.drafts.monitor,
            &self.drafts.rect.left,
            &self.drafts.rect.top,
            &self.drafts.rect.right,
            &self.drafts.rect.bottom,
        ) else {
            return Err(ScreenCapPreviewError::InvalidCaptureDimensions(
                EditorTab::ScreenCap.label().to_string(),
            ));
        };
        let (norm_lx, norm_rx) = if lx <= rx { (lx, rx) } else { (rx, lx) };
        let (norm_ty, norm_by) = if ty <= by { (ty, by) } else { (by, ty) };
        if norm_rx - norm_lx <= 0 || norm_by - norm_ty <= 0 {
            return Err(ScreenCapPreviewError::InvalidCaptureDimensions(
                EditorTab::ScreenCap.label().to_string(),
            ));
        }
        previews
            .screen_cap_image(lx, ty, rx, by)
            .ok_or(ScreenCapPreviewError::PreviewNotReady(
                EditorTab::ScreenCap.label().to_string(),
            ))
    }

    pub(crate) fn save_screen_cap(
        &mut self,
        catalog: CatalogView<'_>,
        previews: &crate::preview_tooltip::PreviewTooltipCache,
    ) {
        #[cfg(not(feature = "native-runtime"))]
        {
            let _ = (catalog, previews);
            self.set_err(format!(
                "{} requires the desktop app.",
                EditorTab::ScreenCap.label()
            ));
        }
        #[cfg(feature = "native-runtime")]
        {
            if self.jobs.screen_cap_pending.is_some() {
                self.set_ok(format!("{}: saving…", EditorTab::ScreenCap.label()));
                return;
            }
            let name = match self.screen_cap_name() {
                Ok(n) => n,
                Err(e) => {
                    self.set_err(e.to_string());
                    return;
                }
            };
            let img = match self.screen_cap_preview_image(catalog, previews) {
                Ok(img) => img,
                Err(e) => {
                    self.set_err(e.to_string());
                    return;
                }
            };

            let (tx, result_rx) = mpsc::channel();
            let area_name = name.clone();
            thread::spawn(move || {
                let result = (|| -> Result<String, ScreenCapSaveError> {
                    let dir = screen_cap_path();
                    std::fs::create_dir_all(&dir).map_err(|e| {
                        ScreenCapSaveError::CreateDir(format!(
                            "{}: create dir: {e}",
                            EditorTab::ScreenCap.label()
                        ))
                    })?;
                    let stamp = {
                        use web_time::{SystemTime, UNIX_EPOCH};
                        let dur = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default();
                        // Timestamp without chrono: YYYYMMDD_HHMMSS UTC.
                        let secs = dur.as_secs() as i64;
                        let days = secs.div_euclid(86_400);
                        let day_secs = secs.rem_euclid(86_400) as u32;
                        let hh = day_secs / 3600;
                        let mm = (day_secs % 3600) / 60;
                        let ss = day_secs % 60;
                        // Civil date from Unix days (algorithm from civil_from_days / Howard Hinnant).
                        let z = days + 719_468;
                        let era = z.div_euclid(146_097);
                        let doe = (z - era * 146_097) as u32;
                        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                        let y = yoe as i64 + era * 400;
                        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                        let mp = (5 * doy + 2) / 153;
                        let d = doy - (153 * mp + 2) / 5 + 1;
                        let m = if mp < 10 { mp + 3 } else { mp - 9 };
                        let y = if m <= 2 { y + 1 } else { y };
                        format!("{y:04}{m:02}{d:02}_{hh:02}{mm:02}{ss:02}")
                    };
                    let filename = format!("{stamp}_{area_name}.png");
                    let full = dir.join(&filename);
                    img.save(&full).map_err(|e| {
                        ScreenCapSaveError::Save(format!(
                            "{}: save {}: {e}",
                            EditorTab::ScreenCap.label(),
                            full.display()
                        ))
                    })?;
                    Ok(format!(
                        "{}: saved {}",
                        EditorTab::ScreenCap.label(),
                        full.display()
                    ))
                })();
                let _ = tx.send(result);
            });
            self.jobs.screen_cap_pending = Some(result_rx);
            self.set_ok(format!("{}: saving…", EditorTab::ScreenCap.label()));
        }
    }

    pub(crate) fn create_item_from_screen_cap(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &crate::preview_tooltip::PreviewTooltipCache,
    ) {
        #[cfg(not(feature = "native-runtime"))]
        {
            let _ = (env, previews);
            self.set_err(format!(
                "{} requires the desktop app.",
                EditorTab::ScreenCap.label()
            ));
        }
        #[cfg(feature = "native-runtime")]
        {
            let DataEditorCtx {
                db,
                macros,
                catalog,
                icons,
                settings,
                ..
            } = env;
            let Some(prog) = self.nav.selected_program.clone() else {
                self.set_err(format!(
                    "{}: select a program for the new item.",
                    EditorTab::ScreenCap.label()
                ));
                return;
            };
            let requested = match self.screen_cap_name() {
                Ok(n) => n,
                Err(e) => {
                    self.set_err(e.to_string());
                    return;
                }
            };
            if let Err(e) = validate_item_grid_fields(
                &self.drafts.cols,
                &self.drafts.rows,
                &self.drafts.item.stack_max,
            ) {
                self.set_err(format!("{}: {e}", EditorTab::ScreenCap.label()));
                return;
            }
            let img = match self.screen_cap_preview_image(CatalogView::new(catalog), previews) {
                Ok(img) => img,
                Err(e) => {
                    self.set_err(e.to_string());
                    return;
                }
            };
            let item = ProgramItem {
                name: requested,
                mask: self.drafts.item.mask.clone(),
                stack_max: parse_i32(&self.drafts.item.stack_max).unwrap_or(0),
                grid_cols: parse_i32(&self.drafts.cols).unwrap_or(1),
                grid_rows: parse_i32(&self.drafts.rows).unwrap_or(1),
                tags: self.drafts.tags.clone(),
            };
            match create_item_with_original(catalog, &prog, item, img.as_ref()) {
                Ok(name) => {
                    let target = format!("{prog}{PROGRAM_DELIMITER}{name}");
                    if let Ok(path) = icon_variants::variant_path(
                        CatalogView::new(catalog),
                        &prog,
                        &name,
                        "Original",
                    ) {
                        icons.invalidate_path(&path);
                    }
                    icons.invalidate_target(&target);
                    if let Err(e) = self.persist(db, macros, catalog) {
                        self.set_err(e.to_string());
                    } else {
                        crate::sound::play_add_sound_if(
                            settings.sound.play_add_sound,
                            settings.sound.sound_volume,
                            &settings.sound.add_sound_file,
                        );
                        self.set_ok(format!(
                            "{}: created item “{name}” with Original from capture.",
                            EditorTab::ScreenCap.label()
                        ));
                        self.drafts.name = name;
                    }
                }
                Err(e) => self.set_err(format!("{}: {e}", EditorTab::ScreenCap.label())),
            }
        }
    }

    pub(crate) fn poll_screen_cap(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.jobs.screen_cap_pending.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.jobs.screen_cap_pending = None;
                self.set_ok(msg);
            }
            Ok(Err(e)) => {
                self.jobs.screen_cap_pending = None;
                self.set_err(e.to_string());
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint();
            }
            Err(TryRecvError::Disconnected) => {
                self.jobs.screen_cap_pending = None;
                self.set_err(format!("{}: capture failed", EditorTab::ScreenCap.label()));
            }
        }
    }

    pub(crate) fn start_collection_capture(
        &mut self,
        catalog: CatalogView<'_>,
        program: &str,
        name: &str,
    ) -> Result<(), crate::collection_capture::CollectionCaptureError> {
        #[cfg(not(feature = "native-runtime"))]
        {
            let _ = (catalog, program, name);
            self.set_err("Search area capture requires the desktop app.");
            Ok(())
        }
        #[cfg(feature = "native-runtime")]
        {
            use crate::collection_capture::{capture_search_area_to_png, search_area_capture_job};
            use crate::native_capture;
            use std::sync::mpsc;
            use std::thread;

            if self.jobs.collection_capture_pending.is_some() {
                self.set_ok("Search area: capturing…");
                return Ok(());
            }
            let (path, left, top, right, bottom) = search_area_capture_job(catalog, program, name)?;
            let path_for_thread = path.clone();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let result = (|| {
                    let mut capturer = native_capture::open_shared_run().map_err(|e| {
                        crate::collection_capture::CollectionCaptureError::Capture(format!(
                            "collection capture: {e}"
                        ))
                    })?;
                    capture_search_area_to_png(
                        &mut capturer,
                        left,
                        top,
                        right,
                        bottom,
                        &path_for_thread,
                    )
                })();
                let _ = tx.send(result);
            });
            self.jobs.collection_capture_pending =
                Some(super::jobs::CollectionCapturePending { path, rx });
            self.set_ok("Search area: capturing…");
            Ok(())
        }
    }

    pub(crate) fn poll_collection_capture(
        &mut self,
        ctx: &egui::Context,
        catalog: &mut ProgramCatalog,
        icons: &mut crate::icon_cache::IconCache,
    ) {
        use std::sync::mpsc::TryRecvError;

        let Some(pending) = self.jobs.collection_capture_pending.take() else {
            return;
        };
        match pending.rx.try_recv() {
            Ok(Ok(())) => {
                icons.invalidate_path(&pending.path);
                self.set_ok("Search area image saved.");
            }
            Ok(Err(e)) => {
                let _ = catalog;
                self.set_err(e.to_string());
            }
            Err(TryRecvError::Empty) => {
                self.jobs.collection_capture_pending = Some(pending);
                ctx.request_repaint();
            }
            Err(TryRecvError::Disconnected) => {
                let _ = catalog;
                self.set_err("Search area: capture failed");
            }
        }
    }
}

#[cfg(any(test, feature = "native-runtime"))]
fn create_item_with_original(
    catalog: &mut ProgramCatalog,
    program: &str,
    mut item: ProgramItem,
    img: &image::RgbaImage,
) -> Result<String, CreateItemError> {
    let name = unique_name(&item.name, |n| {
        catalog.get(program).and_then(|p| p.items.get(n)).is_some()
    });
    item.name = name.clone();
    catalog
        .upsert_item(program, item)
        .map_err(CreateItemError::Catalog)?;
    if let Err(e) = icon_variants::add_variant_image(CatalogView::new(catalog), program, &name, img)
    {
        return Err(match catalog.delete_item(program, &name) {
            Ok(_) => CreateItemError::AddVariant(e.to_string()),
            Err(del) => CreateItemError::Rollback(e.to_string(), del.to_string()),
        });
    }
    Ok(name)
}

/// Why creating an item with an original image failed.
#[derive(Debug, thiserror::Error)]
pub enum CreateItemError {
    /// `catalog.upsert_item` failed.
    #[error(transparent)]
    Catalog(#[from] sqyre_persist::PersistError),
    /// `add_variant_image` failed.
    #[error("{0}")]
    AddVariant(String),
    /// `add_variant_image` failed AND rollback `delete_item` failed.
    #[error("{0}; also failed to remove item: {1}")]
    Rollback(String, String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_editor::form_fields::FormDrafts;
    use crate::data_editor::nav::EditorNav;
    use crate::data_editor::{DataEditor, EditorTab};
    use sqyre_domain::PROGRAM_DELIMITER;
    use sqyre_domain::{CoordinateRef, ScalarValue};
    use sqyre_persist::{CatalogView, ProgramCatalog, ProgramSearchArea};
    use tempfile::tempdir;

    fn catalog_with_icons(root: &std::path::Path) -> ProgramCatalog {
        let mut c = ProgramCatalog::default();
        c.set_images_root(Some(root.to_path_buf()));
        c.create_program("Game").unwrap();
        c
    }

    fn catalog_with_bag() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.set_monitor_rects(vec![(0, 0, 1920, 1080)]);
        cat.create_program("Game").unwrap();
        cat.upsert_item(
            "Game",
            ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_search_area(
            "Game",
            ProgramSearchArea {
                name: "Bag".into(),
                monitor: 1,
                left_x: ScalarValue::Int(10),
                top_y: ScalarValue::Int(20),
                right_x: ScalarValue::Int(110),
                bottom_y: ScalarValue::Int(120),
                rows: 1,
                cols: 1,
            },
        )
        .unwrap();
        cat
    }

    #[test]
    fn apply_search_area_bounds_keeps_selected_item() {
        let cat = catalog_with_bag();
        let mut ed = DataEditor {
            nav: EditorNav {
                tab: EditorTab::MatchCheck,
                selected_program: Some("Game".into()),
                selected_entity: Some("Potion".into()),
                ..Default::default()
            },
            drafts: FormDrafts {
                name: "Potion".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let coord = CoordinateRef(format!("Game{PROGRAM_DELIMITER}Bag"));
        assert!(ed.apply_search_area_bounds(CatalogView::from(&cat), &coord));
        assert_eq!(ed.nav.selected_entity.as_deref(), Some("Potion"));
        assert_eq!(ed.drafts.name, "Potion");
        assert_eq!(ed.drafts.search_area, format!("Game{PROGRAM_DELIMITER}Bag"));
        assert_eq!(ed.drafts.rect.left, "10");
        assert_eq!(ed.drafts.rect.top, "20");
        assert_eq!(ed.drafts.rect.right, "110");
        assert_eq!(ed.drafts.rect.bottom, "120");
    }

    #[test]
    fn apply_screen_cap_reference_selects_search_area_entity() {
        let cat = catalog_with_bag();
        let mut ed = DataEditor {
            nav: EditorNav {
                tab: EditorTab::ScreenCap,
                selected_program: Some("Game".into()),
                selected_entity: Some("Potion".into()),
                ..Default::default()
            },
            drafts: FormDrafts {
                name: "Potion".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let coord = CoordinateRef(format!("Game{PROGRAM_DELIMITER}Bag"));
        assert!(ed.apply_screen_cap_reference(CatalogView::from(&cat), coord));
        assert_eq!(ed.nav.selected_entity.as_deref(), Some("Bag"));
        assert_eq!(ed.drafts.name, "Bag");
        assert_eq!(ed.drafts.search_area, format!("Game{PROGRAM_DELIMITER}Bag"));
    }

    fn sample_item(name: &str) -> ProgramItem {
        ProgramItem {
            name: name.into(),
            mask: String::new(),
            stack_max: 0,
            grid_cols: 1,
            grid_rows: 1,
            tags: Vec::new(),
        }
    }

    #[test]
    fn create_item_with_original_uses_name_and_writes_png() {
        let dir = tempdir().unwrap();
        let mut cat = catalog_with_icons(dir.path());
        let img = image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255]));
        let name =
            create_item_with_original(&mut cat, "Game", sample_item("Potion"), &img).unwrap();
        assert_eq!(name, "Potion");
        let item = cat.get("Game").unwrap().items.get("Potion").unwrap();
        assert_eq!(item.grid_cols, 1);
        assert_eq!(item.grid_rows, 1);
        let path =
            icon_variants::variant_path(CatalogView::from(&cat), "Game", "Potion", "Original")
                .unwrap();
        assert!(path.is_file());
        assert!(icon_variants::validate_png_file(&path).is_ok());
    }

    #[test]
    fn create_item_with_original_applies_item_fields() {
        let dir = tempdir().unwrap();
        let mut cat = catalog_with_icons(dir.path());
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([4, 5, 6, 255]));
        let item = ProgramItem {
            name: "Elixir".into(),
            mask: "round".into(),
            stack_max: 9,
            grid_cols: 2,
            grid_rows: 3,
            tags: vec!["potion".into(), "craft".into()],
        };
        let name = create_item_with_original(&mut cat, "Game", item, &img).unwrap();
        assert_eq!(name, "Elixir");
        let saved = cat.get("Game").unwrap().items.get("Elixir").unwrap();
        assert_eq!(saved.mask, "round");
        assert_eq!(saved.stack_max, 9);
        assert_eq!(saved.grid_cols, 2);
        assert_eq!(saved.grid_rows, 3);
        assert_eq!(saved.tags, ["potion", "craft"]);
    }

    #[test]
    fn create_item_with_original_uniques_existing_name() {
        let dir = tempdir().unwrap();
        let mut cat = catalog_with_icons(dir.path());
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([9, 9, 9, 255]));
        create_item_with_original(&mut cat, "Game", sample_item("Potion"), &img).unwrap();
        let name =
            create_item_with_original(&mut cat, "Game", sample_item("Potion"), &img).unwrap();
        assert_eq!(name, "Potion 2");
        assert!(cat.get("Game").unwrap().items.contains_key("Potion 2"));
        assert!(icon_variants::variant_path(
            CatalogView::from(&cat),
            "Game",
            "Potion 2",
            "Original"
        )
        .unwrap()
        .is_file());
    }
}
