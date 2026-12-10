//! Item icon variants, mask images, ScreenCap save.

use super::helpers::{copy_image_as_png, image_file_as_png, rgba_as_png};
use sqyre_domain::{EntityKind, EntityTarget, ProgramEntityKind, ORIGINAL_VARIANT};

/// Why saving a ScreenCap failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ScreenCapSaveError {
    /// `create_dir_all` for the screen-cap directory failed.
    #[error("create dir: {0}")]
    CreateDir(#[from] std::io::Error),
    /// Saving the PNG failed.
    #[error("save png: {0}")]
    Save(#[from] image::ImageError),
}
/// Why a ScreenCap preview image cannot be produced.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ScreenCapPreviewError {
    /// Capture rect invalid or empty.
    #[error("{0}: invalid capture dimensions.")]
    InvalidCaptureDimensions(String),
    /// Preview screenshot not ready.
    #[error("{0}: wait for the preview screenshot to finish.")]
    PreviewNotReady(String),
}
/// Why a ScreenCap name is invalid.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ScreenCapNameError {
    /// No name entered.
    #[error("{0}: enter a name.")]
    Empty(String),
    /// `sqyre_validate::validate_entity_name` rejected the name.
    #[error("{0}: {1}")]
    InvalidName(String, #[source] sqyre_validate::ValidateError),
}

use super::helpers::parse_i32;
use super::{DataEditor, DataEditorCtx, EditorTab, PendingConfirm};
use crate::data_editor::preview::{
    fit_panel, fit_thumbnail, pixel_size_text, variant_display_label, variant_name_from_path,
};
use crate::host::file_pick::PickPurpose;
use crate::icons::cache::IconCache;
use egui;
use sqyre_domain::{CoordinateRef, Macro};
use sqyre_persist::{
    screen_cap_path, CatalogView, EntityOp, EntityValue, ProgramCatalog, ProgramItem,
};
use sqyre_validate::{validate_item_grid_fields, validate_name};

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
use std::thread;

/// What a variant's row menu picked.
enum VariantMenu {
    Rename,
    Delete,
}

impl DataEditor {
    pub(crate) fn paint_item_variants_ui(
        &mut self,
        ui: &mut egui::Ui,
        icons: &mut IconCache,
        catalog: CatalogView<'_>,
        target: &str,
        item: &str,
    ) {
        let paths = crate::icons::demo::merged_variant_paths(catalog, target);
        let (mut pick, mut refresh) = (false, false);
        crate::layout::Section::new("Icon variants")
            .count(paths.len())
            .header_with(ui, |ui| {
                pick = ui
                    .add(crate::widgets::Button::add("Add Icon Variant"))
                    .clicked();
                refresh = ui.add(crate::widgets::Button::refresh("Refresh")).clicked();
            });
        if refresh {
            icons.invalidate_target(target);
            for path in &paths {
                icons.invalidate_path(path);
            }
        }
        if pick {
            self.request_variant_pick();
        }
        if paths.is_empty() {
            let fallback = icons.for_target_or_fallback(ui.ctx(), catalog, target);
            let [tw, th] = fallback.size();
            let size = fit_panel(tw as f32, th as f32);
            crate::widgets::image_view::add_checkered_image(
                ui,
                &fallback,
                size,
                egui::Sense::hover(),
                0.0,
                crate::widgets::image_view::CheckerboardEdge::Flush,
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
                let is_demo = !path.is_file() && crate::icons::demo::contains(path);
                let deny = is_demo
                    || !can_delete
                    || variant.is_empty()
                    || EntityKind::Variant.spec().is_fixed(&variant);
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
                                crate::widgets::image_view::add_checkered_image(
                                    ui,
                                    tex,
                                    size,
                                    egui::Sense::hover(),
                                    0.0,
                                    crate::widgets::image_view::CheckerboardEdge::Flush,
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
                let fixed =
                    is_demo || variant.is_empty() || EntityKind::Variant.spec().is_fixed(&variant);
                let picked = crate::widgets::rect_context_menu(
                    ui,
                    menu_id,
                    cell.response.rect,
                    Some(&cell.response),
                    |ui| {
                        if crate::widgets::menu_item(ui, "Rename", !fixed) {
                            Some(VariantMenu::Rename)
                        } else if crate::widgets::menu_item_danger(ui, "Delete", !deny) {
                            Some(VariantMenu::Delete)
                        } else {
                            None
                        }
                    },
                )
                .flatten();
                match picked {
                    Some(VariantMenu::Rename) => self.prompts.ask_variant_rename(variant.clone()),
                    Some(VariantMenu::Delete) => {
                        self.prompts.confirm.open(PendingConfirm::DeleteVariant {
                            variant: variant.clone(),
                        });
                    }
                    None => {}
                }
            }
        });
    }

    pub(crate) fn request_variant_pick(&mut self) {
        if self.nav.selected_program.is_none() || self.nav.selected_entity.is_none() {
            self.status_banner.set_err("Select an item first.");
            return;
        }
        crate::host::get().pick_file(
            PickPurpose::IconVariant,
            "Add icon variant",
            Some(&screen_cap_path()),
        );
    }

    /// The selected item, as the owner of its variants; otherwise the
    /// banner asks for one.
    fn selected_item_target(&mut self) -> Option<EntityTarget> {
        match (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) {
            (Some(prog), Some(item)) => Some(EntityTarget::of(ProgramEntityKind::Item, prog, item)),
            _ => {
                self.status_banner.set_err("Select an item first.");
                None
            }
        }
    }

    /// Finish [`Self::request_variant_pick`] with the chosen image: an
    /// item's first variant is Original; a later one is named in a prompt.
    pub fn add_picked_variant(&mut self, env: &mut DataEditorCtx<'_>, path: PathBuf) {
        let Some(item) = self.selected_item_target() else {
            return;
        };
        if item_variant_names(env.library.catalog(), &item).is_empty() {
            self.add_icon_variant(env, ORIGINAL_VARIANT, &path);
        } else {
            self.prompts.ask_variant_name(path);
        }
    }

    /// Add the image at `source` as the selected item's variant `name`; a
    /// name the item already uses asks to overwrite that variant.
    pub(crate) fn add_icon_variant(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        name: &str,
        source: &std::path::Path,
    ) {
        let Some(item) = self.selected_item_target() else {
            return;
        };
        let name = name.trim();
        if item_variant_names(env.library.catalog(), &item)
            .iter()
            .any(|n| n == name)
        {
            self.prompts.confirm.open(PendingConfirm::OverwriteVariant {
                variant: name.to_string(),
                source: source.to_path_buf(),
            });
            return;
        }
        let png = match image_file_as_png(source) {
            Ok(png) => png,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        let ops = [EntityOp::Create {
            kind: EntityKind::Variant,
            owner: Some(item.clone()),
            preferred: name.to_string(),
            value: Some(EntityValue::Variant(png)),
        }];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        let added = committed
            .report
            .created
            .first()
            .map(|t| t.name().to_string())
            .unwrap_or_default();
        variant_files_changed(env.library.catalog(), env.icons, &item);
        crate::host::play_cue(&env.settings.sound, crate::host::SoundCue::Add);
        self.say_saved(&format!("Added variant “{added}”."), committed);
    }

    /// Replace the image of the selected item's variant `variant` with the
    /// one at `source`.
    pub(crate) fn overwrite_icon_variant(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        variant: &str,
        source: &std::path::Path,
    ) {
        let Some(item) = self.selected_item_target() else {
            return;
        };
        let png = match image_file_as_png(source) {
            Ok(png) => png,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        let ops = [EntityOp::Update {
            target: variant_of(&item, variant),
            value: EntityValue::Variant(png),
        }];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        variant_files_changed(env.library.catalog(), env.icons, &item);
        self.say_saved(&format!("Overwrote variant “{variant}”."), committed);
    }

    /// Rename the selected item's variant `from` to `to`; the Image Search
    /// targets that name it follow.
    pub(crate) fn rename_icon_variant(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        from: &str,
        to: &str,
    ) {
        let Some(item) = self.selected_item_target() else {
            return;
        };
        let ops = [EntityOp::Rename {
            target: variant_of(&item, from),
            new_name: to.to_string(),
            replace: None,
        }];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        variant_files_changed(env.library.catalog(), env.icons, &item);
        self.say_saved(&format!("Renamed variant “{from}” to “{to}”."), committed);
    }

    /// Delete the selected item's icon variant `variant`; the Image Search
    /// targets that name it go with it.
    pub(crate) fn delete_icon_variant(&mut self, env: &mut DataEditorCtx<'_>, variant: &str) {
        let Some(item) = self.selected_item_target() else {
            return;
        };
        let ops = [EntityOp::Delete {
            target: variant_of(&item, variant),
        }];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        variant_files_changed(env.library.catalog(), env.icons, &item);
        crate::host::play_cue(&env.settings.sound, crate::host::SoundCue::Delete);
        self.say_saved(&format!("Deleted variant “{variant}”."), committed);
    }

    pub(crate) fn request_mask_image_pick(&mut self) {
        if self.nav.selected_program.is_none() || self.nav.selected_entity.is_none() {
            self.status_banner.set_err("Select a mask first.");
            return;
        }
        crate::host::get().pick_file(PickPurpose::MaskImage, "Upload mask image", None);
    }

    /// Finish [`Self::request_mask_image_pick`] with the chosen image.
    pub fn upload_mask_image(
        &mut self,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        src: PathBuf,
    ) {
        let (Some(prog), Some(mask)) = (
            self.nav.selected_program.clone(),
            self.nav.selected_entity.clone(),
        ) else {
            self.status_banner.set_err("Select a mask first.");
            return;
        };
        let dest = catalog.mask_image_path(&prog, &mask);
        if let Some(parent) = dest.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                self.status_banner.set_err(format!(
                    "create mask dir: {}",
                    crate::widgets::status_banner::user_error_detail(&e)
                ));
                return;
            }
        }
        match copy_image_as_png(&src, &dest) {
            Ok(()) => {
                icons.invalidate_path(&dest);
                crate::host::get().search_images_changed(&dest);
                sqyre_persist::invalidate_icon_fs_cache_under(&dest);
                self.status_banner.set_ok("Uploaded mask image.");
            }
            Err(e) => self.status_banner.set_err(e.to_string()),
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
                crate::host::get().search_images_changed(&path);
                sqyre_persist::invalidate_icon_fs_cache_under(&path);
                self.status_banner.set_ok("Removed mask image.");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                icons.invalidate_path(&path);
                crate::host::get().search_images_changed(&path);
                sqyre_persist::invalidate_icon_fs_cache_under(&path);
                self.status_banner.set_ok("Removed mask image.");
            }
            Err(e) => self
                .status_banner
                .set_err(format!("remove mask image: {e}")),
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
                self.status_banner
                    .set_err(format!("{}: {e}", self.nav.tab.label()));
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

    fn screen_cap_name(&self) -> Result<String, ScreenCapNameError> {
        let name = self.drafts.name.trim().to_string();
        if name.is_empty() {
            return Err(ScreenCapNameError::Empty(
                EditorTab::ScreenCap.label().to_string(),
            ));
        }
        validate_name(EntityKind::Of(ProgramEntityKind::Item), &name).map_err(|e| {
            ScreenCapNameError::InvalidName(EditorTab::ScreenCap.label().to_string(), e)
        })?;
        Ok(name)
    }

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
        if crate::host::get().has_capture() {
            if self.jobs.screen_cap_pending.is_some() {
                self.status_banner
                    .set_ok(format!("{}: saving…", EditorTab::ScreenCap.label()));
                return;
            }
            let name = match self.screen_cap_name() {
                Ok(n) => n,
                Err(e) => {
                    self.status_banner.set_err(e.to_string());
                    return;
                }
            };
            let img = match self.screen_cap_preview_image(catalog, previews) {
                Ok(img) => img,
                Err(e) => {
                    self.status_banner.set_err(e.to_string());
                    return;
                }
            };

            let (tx, result_rx) = mpsc::channel();
            let area_name = name.clone();
            thread::spawn(move || {
                let result = (|| -> Result<String, ScreenCapSaveError> {
                    let dir = screen_cap_path();
                    std::fs::create_dir_all(&dir).map_err(ScreenCapSaveError::CreateDir)?;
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
                    img.save(&full).map_err(ScreenCapSaveError::Save)?;
                    Ok(format!(
                        "{}: saved {}",
                        EditorTab::ScreenCap.label(),
                        full.display()
                    ))
                })();
                let _ = tx.send(result);
            });
            self.jobs.screen_cap_pending = Some(result_rx);
            self.status_banner
                .set_ok(format!("{}: saving…", EditorTab::ScreenCap.label()));
        } else {
            self.status_banner.set_err(format!(
                "{} requires the desktop app.",
                EditorTab::ScreenCap.label()
            ));
        }
    }

    /// A new item from the Screen Cap preview, with the capture as its
    /// Original variant: one change of two creates.
    pub(crate) fn create_item_from_screen_cap(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &crate::preview_tooltip::PreviewTooltipCache,
    ) {
        let label = EditorTab::ScreenCap.label();
        if !crate::host::get().has_capture() {
            self.status_banner
                .set_err(format!("{label} requires the desktop app."));
            return;
        }
        let Some(prog) = self.nav.selected_program.clone() else {
            self.status_banner
                .set_err(format!("{label}: select a program for the new item."));
            return;
        };
        let requested = match self.screen_cap_name() {
            Ok(n) => n,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        if let Err(e) = validate_item_grid_fields(
            &self.drafts.cols,
            &self.drafts.rows,
            &self.drafts.item.stack_max,
        ) {
            self.status_banner.set_err(format!("{label}: {e}"));
            return;
        }
        let img = match self
            .screen_cap_preview_image(CatalogView::new(env.library.catalog()), previews)
        {
            Ok(img) => img,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        let png = match rgba_as_png(img.as_ref()) {
            Ok(png) => png,
            Err(e) => {
                self.status_banner.set_err(format!("{label}: {e}"));
                return;
            }
        };
        let item = ProgramItem {
            name: requested.clone(),
            mask: self.drafts.item.mask.clone(),
            stack_max: parse_i32(&self.drafts.item.stack_max).unwrap_or(0),
            grid_cols: parse_i32(&self.drafts.cols).unwrap_or(1),
            grid_rows: parse_i32(&self.drafts.rows).unwrap_or(1),
            tags: self.drafts.tags.clone(),
        };
        let create_item = EntityOp::Create {
            kind: EntityKind::Of(ProgramEntityKind::Item),
            owner: Some(EntityTarget::Program(prog)),
            preferred: requested,
            value: Some(item.into()),
        };
        // The name the item will get, so its variant can be created in it.
        let item = match env.library.preview(std::slice::from_ref(&create_item), &[]) {
            Ok(report) => report.created.into_iter().next(),
            Err(e) => {
                self.status_banner.set_err(format!("{label}: {e}"));
                return;
            }
        };
        let Some(item) = item else {
            return;
        };
        let ops = [
            create_item,
            EntityOp::Create {
                kind: EntityKind::Variant,
                owner: Some(item.clone()),
                preferred: ORIGINAL_VARIANT.into(),
                value: Some(EntityValue::Variant(png)),
            },
        ];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        variant_files_changed(env.library.catalog(), env.icons, &item);
        crate::host::play_cue(&env.settings.sound, crate::host::SoundCue::Add);
        let name = item.name().to_string();
        self.say_saved(
            &format!("{label}: created item “{name}” with Original from capture."),
            committed,
        );
        self.drafts.name = name;
    }

    pub(crate) fn poll_screen_cap(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.jobs.screen_cap_pending.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.jobs.screen_cap_pending = None;
                self.status_banner.set_ok(msg);
            }
            Ok(Err(e)) => {
                self.jobs.screen_cap_pending = None;
                self.status_banner.set_err(e.to_string());
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint();
            }
            Err(TryRecvError::Disconnected) => {
                self.jobs.screen_cap_pending = None;
                self.status_banner
                    .set_err(format!("{}: capture failed", EditorTab::ScreenCap.label()));
            }
        }
    }

    pub(crate) fn start_collection_capture(
        &mut self,
        catalog: CatalogView<'_>,
        program: &str,
        name: &str,
    ) -> Result<(), crate::data_editor::collection_capture::CollectionCaptureError> {
        if crate::host::get().has_capture() {
            use crate::data_editor::collection_capture::{
                capture_search_area_to_png, search_area_capture_job,
            };
            use std::sync::mpsc;
            use std::thread;

            if self.jobs.collection_capture_pending.is_some() {
                self.status_banner.set_ok("Search area: capturing…");
                return Ok(());
            }
            let (path, left, top, right, bottom) = search_area_capture_job(catalog, program, name)?;
            let path_for_thread = path.clone();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let result = (|| {
                    let mut capturer = crate::host::get().open_capturer().map_err(|e| {
                        crate::data_editor::collection_capture::CollectionCaptureError::Capture(
                            format!("collection capture: {e}"),
                        )
                    })?;
                    capture_search_area_to_png(
                        capturer.as_mut(),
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
            self.status_banner.set_ok("Search area: capturing…");
            Ok(())
        } else {
            self.status_banner
                .set_err("Search area capture requires the desktop app.");
            Ok(())
        }
    }

    pub(crate) fn poll_collection_capture(
        &mut self,
        ctx: &egui::Context,
        catalog: &mut ProgramCatalog,
        icons: &mut crate::icons::cache::IconCache,
    ) {
        use std::sync::mpsc::TryRecvError;

        let Some(pending) = self.jobs.collection_capture_pending.take() else {
            return;
        };
        match pending.rx.try_recv() {
            Ok(Ok(())) => {
                icons.invalidate_path(&pending.path);
                self.status_banner.set_ok("Search area image saved.");
            }
            Ok(Err(e)) => {
                let _ = catalog;
                self.status_banner.set_err(e.to_string());
            }
            Err(TryRecvError::Empty) => {
                self.jobs.collection_capture_pending = Some(pending);
                ctx.request_repaint();
            }
            Err(TryRecvError::Disconnected) => {
                let _ = catalog;
                self.status_banner.set_err("Search area: capture failed");
            }
        }
    }
}

/// `item`'s variant called `name`.
fn variant_of(item: &EntityTarget, name: &str) -> EntityTarget {
    let (EntityTarget::Of {
        program,
        name: item,
        ..
    }
    | EntityTarget::Variant { program, item, .. }) = item
    else {
        return item.clone();
    };
    EntityTarget::Variant {
        program: program.clone(),
        item: item.clone(),
        name: name.to_string(),
    }
}

/// The names of `item`'s variants on disk.
fn item_variant_names(catalog: &ProgramCatalog, item: &EntityTarget) -> Vec<String> {
    let EntityTarget::Of { program, name, .. } = item else {
        return Vec::new();
    };
    crate::icons::variants::variant_names(CatalogView::new(catalog), program, name)
}

/// Drop what is cached of `item`'s variant images after their files
/// changed: textures, sticky misses and search templates.
fn variant_files_changed(catalog: &ProgramCatalog, icons: &mut IconCache, item: &EntityTarget) {
    let EntityTarget::Of { program, name, .. } = item else {
        return;
    };
    icons.invalidate_item(CatalogView::new(catalog), program, name);
    crate::host::get().search_images_changed(&catalog.icons_dir(program).join(name));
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

    fn catalog_with_bag() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.set_monitor_rects(vec![sqyre_ports::DesktopRect::new(0, 0, 1920, 1080)]);
        cat.create_program("Game").unwrap();
        cat.upsert_entity(
            "Game",
            ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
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
}
