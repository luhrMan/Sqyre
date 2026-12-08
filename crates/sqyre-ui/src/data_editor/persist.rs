//! Create / update / delete / persist catalog entities.

use super::helpers::{new_overlay_button_id, unique_name};
use super::{DataEditor, DataEditorCtx, EditorTab, PendingConfirm};
use crate::editor_programs::is_editor_listed_program;
use crate::icons::cache::IconCache;
use crate::preview_tooltip::PreviewTooltipCache;
use sqyre_domain::{Macro, ProgramEntityKind, ScalarValue};
use sqyre_persist::{
    merge_fs_warning, CatalogView, Database, FsWarn, OverlayButtonConfig, ProgramAtlas,
    ProgramCatalog, ProgramItem, ProgramMask, ProgramPoint, ProgramSearchArea, UserSettings,
};
use sqyre_ports::ProcessIcon;
use sqyre_validate::validate_entity_name;

pub(super) fn play_ui_add_sound(settings: &UserSettings) {
    crate::host::play_cue(&settings.sound, crate::host::SoundCue::Add);
}

fn play_ui_delete_sound(settings: &UserSettings) {
    crate::host::play_cue(&settings.sound, crate::host::SoundCue::Delete);
}

/// Status after a successful save/delete when filesystem cascades may have failed.
fn status_with_fs_warn(ok_msg: &str, fs_warn: FsWarn) -> (String, bool) {
    match fs_warn {
        Some(w) => (format!("{ok_msg} Warning: {w}"), true),
        None => (ok_msg.to_string(), false),
    }
}

fn set_program_identity(
    catalog: &mut ProgramCatalog,
    icons: &mut IconCache,
    program: &str,
    process_path: String,
    window_title: String,
    tags: Vec<String>,
) -> Result<(), sqyre_persist::PersistError> {
    let prev_path = catalog
        .get(program)
        .map(|p| p.process_path.clone())
        .unwrap_or_default();
    catalog.set_process_binding(program, process_path.clone(), window_title.clone())?;
    catalog.set_program_tags(program, tags)?;
    persist_running_program_icon(
        catalog,
        icons,
        program,
        &prev_path,
        &process_path,
        &window_title,
        None,
    );
    Ok(())
}

/// Save the Running-program OS icon under `images/process/{program}.png`.
///
/// Uses `known_icon`, then picker/OS-retained RGBA; otherwise asks the OS again while the
/// window may still be open. Empty binding is cleared by [`set_process_binding`].
/// When the process path changes and no fresh icon is available, drop any stale PNG.
pub(super) fn persist_running_program_icon(
    catalog: &ProgramCatalog,
    icons: &mut IconCache,
    program: &str,
    prev_process_path: &str,
    process_path: &str,
    window_title: &str,
    known_icon: Option<ProcessIcon>,
) {
    let path = process_path.trim();
    if path.is_empty() {
        return;
    }
    let path_changed = prev_process_path.trim() != path;
    let icon = known_icon
        .or_else(|| icons.process_icon_bytes(path, window_title).cloned())
        .or_else(|| fetch_process_icon(path, window_title));
    let Some(icon) = icon else {
        if path_changed {
            catalog.clear_process_icon(program);
            icons.invalidate_path(&catalog.process_icon_path(program));
        }
        return;
    };
    if let Err(e) = save_process_icon_png(catalog, program, icon) {
        crate::log::warn(format!("save process icon for {program:?}: {e}"));
        return;
    }
    // Prefer the freshly saved file next time live OS lookup misses.
    icons.invalidate_process(path, window_title);
    icons.invalidate_path(&catalog.process_icon_path(program));
}

fn fetch_process_icon(process_path: &str, window_title: &str) -> Option<ProcessIcon> {
    crate::host::windows().process_icon(process_path, window_title)
}

/// Why saving a process icon PNG failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SaveProcessIconError {
    /// `create process icons dir` failed.
    #[error("create process icons dir: {0}")]
    CreateDir(String),
    /// RGBA buffer does not match width×height.
    #[error("process icon rgba does not match width×height")]
    RgbaMismatch,
    /// Saving the PNG failed.
    #[error("save {0}: {1}")]
    Save(String, String),
}

fn save_process_icon_png(
    catalog: &ProgramCatalog,
    program: &str,
    icon: ProcessIcon,
) -> Result<(), SaveProcessIconError> {
    let dest = catalog.process_icon_path(program);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| SaveProcessIconError::CreateDir(e.to_string()))?;
    }
    let img = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
        .ok_or(SaveProcessIconError::RgbaMismatch)?;
    img.save(&dest)
        .map_err(|e| SaveProcessIconError::Save(dest.display().to_string(), e.to_string()))
}

fn new_entity_name(form_name: &str, default_base: &str, exists: impl Fn(&str) -> bool) -> String {
    let base = match form_name.trim() {
        "" => default_base,
        name => name,
    };
    unique_name(base, exists)
}

/// Catalog operations for one kind of named program entity.
struct EntityOps<T> {
    delete: fn(&mut ProgramCatalog, &str, &str) -> Result<FsWarn, sqyre_persist::PersistError>,
    rename:
        fn(&mut ProgramCatalog, &str, &str, &str) -> Result<FsWarn, sqyre_persist::PersistError>,
    upsert: fn(&mut ProgramCatalog, &str, T) -> Result<(), sqyre_persist::PersistError>,
}

const ITEM_OPS: EntityOps<ProgramItem> = EntityOps {
    delete: |c, p, n| c.delete_item(p, n),
    rename: |c, p, old, new| c.rename_item(p, old, new),
    upsert: |c, p, e| c.upsert_item(p, e),
};
const POINT_OPS: EntityOps<ProgramPoint> = EntityOps {
    delete: |c, p, n| c.delete_point(p, n).map(|()| None),
    rename: |c, p, old, new| c.rename_point(p, old, new).map(|()| None),
    upsert: |c, p, e| c.upsert_point(p, e),
};
const SEARCH_AREA_OPS: EntityOps<ProgramSearchArea> = EntityOps {
    delete: |c, p, n| c.delete_search_area(p, n),
    rename: |c, p, old, new| c.rename_search_area(p, old, new),
    upsert: |c, p, e| c.upsert_search_area(p, e),
};
const MASK_OPS: EntityOps<ProgramMask> = EntityOps {
    delete: |c, p, n| c.delete_mask(p, n),
    rename: |c, p, old, new| c.rename_mask(p, old, new),
    upsert: |c, p, e| c.upsert_mask(p, e),
};
const ATLAS_OPS: EntityOps<ProgramAtlas> = EntityOps {
    delete: |c, p, n| c.delete_atlas(p, n).map(|()| None),
    rename: |c, p, old, new| c.rename_atlas(p, old, new).map(|()| None),
    upsert: |c, p, e| c.upsert_atlas(p, e),
};

impl DataEditor {
    /// Selected program name as a `PersistError` when unset.
    fn selected_program_persist(&self) -> Result<String, sqyre_persist::PersistError> {
        self.nav
            .selected_program
            .clone()
            .ok_or_else(|| sqyre_persist::PersistError::NotFound("no program".into()))
    }

    pub(crate) fn on_new(&mut self, env: &mut DataEditorCtx<'_>) {
        let DataEditorCtx {
            db,
            macros,
            catalog,
            screen_click,
            settings,
            ..
        } = env;
        self.clear_status();
        self.jobs.save_after_record = false;
        self.prefer_focused_program_for_new(CatalogView::new(catalog), settings);
        let created = match self.nav.tab {
            EditorTab::Programs => {
                let requested = self.drafts.name.trim();
                if !requested.is_empty() && !is_editor_listed_program(requested) {
                    Err("That name is reserved for recording.".into())
                } else {
                    let name = new_entity_name(&self.drafts.name, "New Program", |n| {
                        catalog.get(n).is_some()
                    });
                    match catalog.create_program(&name) {
                        Ok(()) => {
                            self.nav.selected_program = Some(name.clone());
                            self.drafts.name = name;
                            self.drafts.program.process_path.clear();
                            self.drafts.program.window_title.clear();
                            self.drafts.tags.clear();
                            self.drafts.tag_draft.clear();
                            Ok("Created program.")
                        }
                        Err(e) => Err(e.to_string()),
                    }
                }
            }
            EditorTab::Items => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                let name = new_entity_name(&self.drafts.name, "New Item", |n| {
                    catalog.get(&prog).and_then(|p| p.items.get(n)).is_some()
                });
                let item = ProgramItem {
                    name: name.clone(),
                    mask: String::new(),
                    stack_max: 0,
                    grid_cols: 1,
                    grid_rows: 1,
                    tags: Vec::new(),
                };
                match catalog.upsert_item(&prog, item) {
                    Ok(()) => {
                        self.nav.selected_entity = Some(name.clone());
                        self.load_form(CatalogView::new(catalog), settings);
                        Ok("Created item.")
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            EditorTab::Points => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                let name = new_entity_name(&self.drafts.name, "New Point", |n| {
                    let res = catalog.resolution_key();
                    catalog
                        .get(&prog)
                        .and_then(|p| p.points.get(res))
                        .and_then(|m| m.get(n))
                        .is_some()
                });
                let pt = ProgramPoint {
                    name: name.clone(),
                    monitor: 1,
                    x: ScalarValue::Int(0),
                    y: ScalarValue::Int(0),
                };
                match catalog.upsert_point(&prog, pt) {
                    Ok(()) => {
                        self.nav.selected_entity = Some(name);
                        self.load_form(CatalogView::new(catalog), settings);
                        Ok("Created point.")
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            EditorTab::SearchAreas => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                let name = new_entity_name(&self.drafts.name, "New Search Area", |n| {
                    let res = catalog.resolution_key();
                    catalog
                        .get(&prog)
                        .and_then(|p| p.search_areas.get(res))
                        .and_then(|m| m.get(n))
                        .is_some()
                });
                let sa = ProgramSearchArea {
                    name: name.clone(),
                    monitor: 1,
                    left_x: ScalarValue::Int(0),
                    top_y: ScalarValue::Int(0),
                    right_x: ScalarValue::Int(100),
                    bottom_y: ScalarValue::Int(100),
                    rows: 1,
                    cols: 1,
                };
                match catalog.upsert_search_area(&prog, sa) {
                    Ok(()) => {
                        self.nav.selected_entity = Some(name);
                        self.load_form(CatalogView::new(catalog), settings);
                        Ok("Created search area.")
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            EditorTab::Masks => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                let name = new_entity_name(&self.drafts.name, "New Mask", |n| {
                    catalog.get(&prog).and_then(|p| p.masks.get(n)).is_some()
                });
                let mask = ProgramMask {
                    name: name.clone(),
                    ..Default::default()
                };
                match catalog.upsert_mask(&prog, mask) {
                    Ok(()) => {
                        self.nav.selected_entity = Some(name);
                        self.load_form(CatalogView::new(catalog), settings);
                        Ok("Created mask.")
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            EditorTab::Atlases => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                if self.drafts.atlas.members.is_empty() {
                    self.set_err("Add at least one search area or point to the atlas.");
                    return;
                }
                let name = new_entity_name(&self.drafts.name, "New Atlas", |n| {
                    catalog.get(&prog).and_then(|p| p.atlases.get(n)).is_some()
                });
                let atlas = ProgramAtlas {
                    name: name.clone(),
                    members: self.drafts.atlas.member_ids(),
                    disabled: self.drafts.atlas.disabled_ids(),
                };
                match catalog.upsert_atlas(&prog, atlas) {
                    Ok(()) => {
                        self.nav.selected_entity = Some(name);
                        self.load_form(CatalogView::new(catalog), settings);
                        Ok("Created atlas.")
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            EditorTab::ScreenCap => {
                self.set_err(format!(
                    "Use Save on the {} tab to write the preview screenshot.",
                    EditorTab::ScreenCap.label()
                ));
                return;
            }
            EditorTab::MatchCheck => {
                self.set_err(format!(
                    "{} is read-only — select an item to probe.",
                    EditorTab::MatchCheck.label()
                ));
                return;
            }
            EditorTab::Overlay => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                let n = settings
                    .overlay
                    .overlay_buttons
                    .iter()
                    .filter(|b| b.program == prog)
                    .count();
                let mut btn = OverlayButtonConfig::new(new_overlay_button_id(), &prog);
                btn.icon = crate::icons::overlay::DEFAULT_ICON_ID.into();
                let (x, y) = super::overlay::default_overlay_xy(catalog, n);
                btn.x = x;
                btn.y = y;
                // New-button defaults from Settings → Overlays.
                btn.size = settings.overlay.overlay_default_size;
                btn.corner_radius = settings.overlay.overlay_default_corner_radius;
                btn.border_width = settings.overlay.overlay_default_border_width;
                let accent = settings.overlay.overlay_default_accent_color.trim();
                if !accent.is_empty() {
                    btn.border_color = accent.to_string();
                    btn.icon_hover_color = accent.to_string();
                }
                let icon_color = settings.overlay.overlay_default_icon_color.trim();
                if !icon_color.is_empty() {
                    btn.icon_color = icon_color.to_string();
                }
                btn.visibility_gate.interval_ms = settings.overlay.overlay_gate_default_interval_ms;
                if let Some(first) = macros.first() {
                    btn.macro_name = first.name.clone();
                }
                let id = btn.id.clone();
                settings.overlay.overlay_buttons.push(btn);
                self.nav.selected_entity = Some(id);
                self.load_form(CatalogView::new(catalog), settings);
                if self.persist_overlay_settings(settings) {
                    self.set_ok("Created overlay button.");
                    play_ui_add_sound(settings);
                }
                return;
            }
        };
        match created {
            Ok(msg) => {
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.set_err(e.to_string());
                } else {
                    play_ui_add_sound(settings);
                    match self.nav.tab {
                        EditorTab::Points if !screen_click.is_armed() => {
                            self.jobs.save_after_record = true;
                            screen_click.arm_point();
                            self.set_ok(format!("{msg} Recording… left-click to capture X/Y."));
                        }
                        EditorTab::SearchAreas if !screen_click.is_armed() => {
                            self.jobs.save_after_record = true;
                            screen_click.arm_search_area();
                            self.set_ok(format!("{msg} Recording… click two corners."));
                        }
                        _ => self.set_ok(msg),
                    }
                }
            }
            Err(e) => self.set_err(e),
        }
    }

    pub(crate) fn on_update(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        // Check overwrite for renames onto existing keys
        if let Some((kind, name)) = self.would_overwrite(env.catalog) {
            self.prompts.confirm = Some(PendingConfirm::Overwrite { kind, name });
            return;
        }
        self.apply_update(env, false, previews);
    }

    pub(crate) fn would_overwrite(
        &self,
        catalog: &ProgramCatalog,
    ) -> Option<(&'static str, String)> {
        let new = self.drafts.name.trim();
        match self.nav.tab {
            EditorTab::Programs => {
                let old = self.nav.selected_program.as_deref()?;
                if old != new && catalog.get(new).is_some() {
                    return Some(("Program", new.to_string()));
                }
            }
            EditorTab::Items => {
                let prog = self.nav.selected_program.as_deref()?;
                let old = self.nav.selected_entity.as_deref()?;
                if old != new && catalog.get(prog).and_then(|p| p.items.get(new)).is_some() {
                    return Some(("Item", new.to_string()));
                }
            }
            EditorTab::Points => {
                let prog = self.nav.selected_program.as_deref()?;
                let old = self.nav.selected_entity.as_deref()?;
                let res = catalog.resolution_key();
                if old != new
                    && catalog
                        .get(prog)
                        .and_then(|p| p.points.get(res))
                        .and_then(|m| m.get(new))
                        .is_some()
                {
                    return Some(("Point", new.to_string()));
                }
            }
            EditorTab::SearchAreas => {
                let prog = self.nav.selected_program.as_deref()?;
                let old = self.nav.selected_entity.as_deref()?;
                let res = catalog.resolution_key();
                if old != new
                    && catalog
                        .get(prog)
                        .and_then(|p| p.search_areas.get(res))
                        .and_then(|m| m.get(new))
                        .is_some()
                {
                    return Some(("Search area", new.to_string()));
                }
            }
            EditorTab::Masks => {
                let prog = self.nav.selected_program.as_deref()?;
                let old = self.nav.selected_entity.as_deref()?;
                if old != new && catalog.get(prog).and_then(|p| p.masks.get(new)).is_some() {
                    return Some(("Mask", new.to_string()));
                }
            }
            EditorTab::Atlases => {
                let prog = self.nav.selected_program.as_deref()?;
                let old = self.nav.selected_entity.as_deref()?;
                if old != new && catalog.get(prog).and_then(|p| p.atlases.get(new)).is_some() {
                    return Some(("Atlas", new.to_string()));
                }
            }
            EditorTab::ScreenCap | EditorTab::MatchCheck => {}
            EditorTab::Overlay => {}
        }
        None
    }

    pub(crate) fn apply_update(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        overwrite: bool,
        previews: &mut PreviewTooltipCache,
    ) {
        let overlay_ppp = env.ctx.pixels_per_point();
        let DataEditorCtx {
            db,
            macros,
            catalog,
            settings,
            icons,
            hotkey_tag_filters,
            ..
        } = env;
        self.clear_status();
        if matches!(self.nav.tab, EditorTab::Overlay) {
            self.apply_overlay_update(settings, overlay_ppp);
            return;
        }
        let new_name = self.drafts.name.trim().to_string();
        if let Err(e) = validate_entity_name(&new_name) {
            self.set_err(format!("Invalid name: {e}"));
            return;
        }

        let old_entity = self.nav.selected_entity.clone();
        let mut overlay_settings_dirty = false;
        let result: Result<FsWarn, sqyre_persist::PersistError> = match self.nav.tab {
            EditorTab::Programs => {
                if let Some(old) = self.nav.selected_program.clone() {
                    if old == new_name {
                        set_program_identity(
                            catalog,
                            icons,
                            &old,
                            self.drafts.program.process_path.clone(),
                            self.drafts.program.window_title.clone(),
                            self.drafts.tags.clone(),
                        )
                        .map(|()| None)
                    } else {
                        if overwrite {
                            let _ = catalog.delete_program(&new_name);
                        }
                        catalog.rename_program(&old, &new_name).and_then(|fs_warn| {
                            sqyre_domain::rename_tags_for_program(
                                &mut self.drafts.tags,
                                &old,
                                &new_name,
                            );
                            self.drafts.tags.retain(|tag| tag.trim() != new_name);
                            set_program_identity(
                                catalog,
                                icons,
                                &new_name,
                                self.drafts.program.process_path.clone(),
                                self.drafts.program.window_title.clone(),
                                self.drafts.tags.clone(),
                            )?;
                            for m in macros.iter_mut() {
                                m.rename_program(&old, &new_name);
                            }
                            for btn in settings.overlay.overlay_buttons.iter_mut() {
                                if btn.program == old {
                                    btn.program = new_name.clone();
                                }
                            }
                            let _ = settings.rename_overlay_point_program(&old, &new_name);
                            // Destructuring `&mut DataEditorCtx` reborrows this field once more.
                            let live_filters = &mut **hotkey_tag_filters;
                            sqyre_domain::rename_tags_for_program(live_filters, &old, &new_name);
                            let _ = settings.rename_hotkey_tag_program(&old, &new_name);
                            if settings.runtime.hotkey_tag_filters != *live_filters {
                                settings.runtime.hotkey_tag_filters.clone_from(live_filters);
                            }
                            overlay_settings_dirty = true;
                            self.jobs.hotkey_refresh = true;
                            self.nav.selected_program = Some(new_name.clone());
                            Ok(fs_warn)
                        })
                    }
                } else {
                    catalog.create_program(&new_name).and_then(|()| {
                        set_program_identity(
                            catalog,
                            icons,
                            &new_name,
                            self.drafts.program.process_path.clone(),
                            self.drafts.program.window_title.clone(),
                            self.drafts.tags.clone(),
                        )?;
                        self.nav.selected_program = Some(new_name.clone());
                        Ok(None)
                    })
                }
            }
            EditorTab::Items => self.update_item(catalog, icons, macros, &new_name, overwrite),
            EditorTab::Points => self.update_point(
                catalog,
                macros,
                settings,
                &mut overlay_settings_dirty,
                &new_name,
                overwrite,
            ),
            EditorTab::SearchAreas => self.update_search_area(
                catalog,
                macros,
                settings,
                &mut overlay_settings_dirty,
                &new_name,
                overwrite,
            ),
            EditorTab::Masks => self.update_mask(catalog, &new_name, overwrite),
            EditorTab::Atlases => self.update_atlas(catalog, macros, &new_name, overwrite),
            EditorTab::ScreenCap | EditorTab::MatchCheck | EditorTab::Overlay => Ok(None),
        };

        match result {
            Ok(fs_warn) => {
                if matches!(self.nav.tab, EditorTab::Points | EditorTab::SearchAreas) {
                    if let Some(old) = old_entity.as_deref() {
                        previews.invalidate_entity(old);
                    }
                    previews.invalidate_entity(&new_name);
                }
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.set_err(e.to_string());
                } else {
                    let overlay_ok =
                        !overlay_settings_dirty || self.persist_overlay_settings(settings);
                    self.load_form(CatalogView::new(catalog), settings);
                    if overlay_ok {
                        let (msg, is_err) = status_with_fs_warn("Saved.", fs_warn);
                        if is_err {
                            self.set_err(msg);
                        } else {
                            self.set_ok(msg);
                        }
                    }
                }
            }
            Err(e) => self.set_err(e.to_string()),
        }
    }

    pub(crate) fn update_item(
        &mut self,
        catalog: &mut ProgramCatalog,
        icons: &mut IconCache,
        macros: &mut [Macro],
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let prog = self.selected_program_persist()?;
        let item = self.drafts.item().ok_or_else(|| {
            sqyre_persist::PersistError::Message(
                "grid and stack sizes must be whole numbers".into(),
            )
        })?;
        self.save_entity(
            catalog,
            &prog,
            new_name,
            overwrite,
            &ITEM_OPS,
            item,
            |catalog, old| {
                icons.invalidate_item(CatalogView::new(catalog), &prog, old);
                icons.invalidate_item(CatalogView::new(catalog), &prog, new_name);
                for m in macros.iter_mut() {
                    m.rename_program_entity(ProgramEntityKind::Item, &prog, old, new_name);
                }
            },
        )
    }

    pub(crate) fn update_point(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        settings: &mut UserSettings,
        overlay_settings_dirty: &mut bool,
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let prog = self.selected_program_persist()?;
        let pt = self.drafts.point();
        self.save_entity(
            catalog,
            &prog,
            new_name,
            overwrite,
            &POINT_OPS,
            pt,
            |_, old| {
                for m in macros.iter_mut() {
                    m.rename_program_entity(ProgramEntityKind::Point, &prog, old, new_name);
                }
                if settings.rename_overlay_point_entity(&prog, old, new_name) {
                    *overlay_settings_dirty = true;
                }
            },
        )
    }

    pub(crate) fn update_search_area(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        settings: &mut UserSettings,
        overlay_settings_dirty: &mut bool,
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let prog = self.selected_program_persist()?;
        let sa = self.drafts.search_area().ok_or_else(|| {
            sqyre_persist::PersistError::Message(
                "grid rows and columns must be whole numbers".into(),
            )
        })?;
        self.save_entity(
            catalog,
            &prog,
            new_name,
            overwrite,
            &SEARCH_AREA_OPS,
            sa,
            |_, old| {
                for m in macros.iter_mut() {
                    m.rename_program_entity(ProgramEntityKind::SearchArea, &prog, old, new_name);
                }
                if settings.rename_overlay_search_area_entity(&prog, old, new_name) {
                    *overlay_settings_dirty = true;
                }
            },
        )
    }

    pub(crate) fn update_mask(
        &mut self,
        catalog: &mut ProgramCatalog,
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let prog = self.selected_program_persist()?;
        let mask = self.drafts.mask().ok_or_else(|| {
            sqyre_persist::PersistError::Message("mask shape must be rectangle or circle".into())
        })?;
        self.save_entity(
            catalog,
            &prog,
            new_name,
            overwrite,
            &MASK_OPS,
            mask,
            |_, _| {},
        )
    }

    pub(crate) fn update_atlas(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let prog = self.selected_program_persist()?;
        if self.drafts.atlas.members.is_empty() {
            return Err(sqyre_persist::PersistError::Message(
                "atlas needs at least one search area or point".into(),
            ));
        }
        let res = catalog.resolution_key().to_string();
        if let Some(p) = catalog.get(&prog) {
            for member in &self.drafts.atlas.members {
                let present = match member.kind {
                    sqyre_domain::AtlasMemberKind::SearchArea => p
                        .search_areas_for(&res)
                        .is_some_and(|bucket| bucket.contains_key(&member.name)),
                    sqyre_domain::AtlasMemberKind::Point => p
                        .points_for(&res)
                        .is_some_and(|bucket| bucket.contains_key(&member.name)),
                };
                if !present {
                    return Err(sqyre_persist::PersistError::Message(format!(
                        "{} {:?} not in program {prog}",
                        member.kind.label(),
                        member.name
                    )));
                }
            }
        }
        let atlas = self.drafts.atlas();
        self.save_entity(
            catalog,
            &prog,
            new_name,
            overwrite,
            &ATLAS_OPS,
            atlas,
            |_, old| {
                for m in macros.iter_mut() {
                    m.rename_program_entity(ProgramEntityKind::Atlas, &prog, old, new_name);
                }
            },
        )
    }

    /// Store `entity`, named `new_name`, in `prog`. When the selected entity is
    /// being renamed, `overwrite` first deletes an entity already holding the new
    /// name, then the rename runs and `on_rename(catalog, old)` updates references
    /// to it. Leaves the stored entity selected.
    fn save_entity<T>(
        &mut self,
        catalog: &mut ProgramCatalog,
        prog: &str,
        new_name: &str,
        overwrite: bool,
        ops: &EntityOps<T>,
        entity: T,
        on_rename: impl FnOnce(&ProgramCatalog, &str),
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let mut fs_warn = None;
        let renamed_from = self
            .nav
            .selected_entity
            .clone()
            .filter(|old| *old != new_name);
        if let Some(old) = renamed_from {
            if overwrite {
                if let Ok(w) = (ops.delete)(catalog, prog, new_name) {
                    merge_fs_warning(&mut fs_warn, w);
                }
            }
            merge_fs_warning(&mut fs_warn, (ops.rename)(catalog, prog, &old, new_name)?);
            on_rename(catalog, &old);
            self.nav.selected_entity = Some(new_name.to_string());
        }
        (ops.upsert)(catalog, prog, entity)?;
        self.nav.selected_entity = Some(new_name.to_string());
        Ok(fs_warn)
    }

    /// Carry out a confirm the user accepted in [`super::dialogs::EditorPrompts`].
    pub(super) fn apply_confirm(
        &mut self,
        confirmed: PendingConfirm,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        let catalog = CatalogView::new(env.catalog);
        match confirmed {
            PendingConfirm::Delete { .. } => self.on_delete(env, previews),
            PendingConfirm::Overwrite { .. } => self.apply_update(env, true, previews),
            PendingConfirm::DeleteVariant { variant } => {
                self.delete_icon_variant(catalog, env.icons, env.settings, &variant);
            }
            PendingConfirm::OverwriteVariant { variant, source } => {
                self.overwrite_icon_variant(catalog, env.icons, &variant, &source);
            }
            PendingConfirm::DeleteMaskImage => self.remove_mask_image(catalog, env.icons),
        }
    }

    pub(crate) fn on_delete(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        let DataEditorCtx {
            db,
            macros,
            catalog,
            icons,
            settings,
            ..
        } = env;
        self.clear_status();
        if matches!(self.nav.tab, EditorTab::Overlay) {
            let Some(id) = self.nav.selected_entity.clone() else {
                return;
            };
            if sqyre_persist::is_quick_access_hub_id(&id) {
                self.set_err("The Quick Access hub cannot be deleted. Disable it instead.");
                return;
            }
            settings.overlay.overlay_buttons.retain(|b| b.id != id);
            if self.prompts.overlay_icon_picker_for.as_deref() == Some(id.as_str()) {
                self.prompts.overlay_icon_picker_for = None;
            }
            self.nav.selected_entity = None;
            self.reset_overlay_form();
            if self.persist_overlay_settings(settings) {
                self.set_ok("Deleted overlay button.");
                play_ui_delete_sound(settings);
            }
            return;
        }
        let deleted_name = self.nav.selected_entity.clone();
        let result: Result<FsWarn, sqyre_persist::PersistError> = match self.nav.tab {
            EditorTab::Programs => {
                let Some(name) = self.nav.selected_program.clone() else {
                    return;
                };
                catalog.delete_program(&name).inspect(|_| {
                    if settings.remove_overlay_buttons_for_program(&name) {
                        if let Some(id) = self.prompts.overlay_icon_picker_for.as_deref() {
                            if !settings.overlay.overlay_buttons.iter().any(|b| b.id == id) {
                                self.prompts.overlay_icon_picker_for = None;
                            }
                        }
                        let _ = self.persist_overlay_settings(settings);
                    }
                    self.nav.selected_program = None;
                    self.drafts.name.clear();
                })
            }
            tab => {
                let delete = match tab {
                    EditorTab::Items => ITEM_OPS.delete,
                    EditorTab::Points => POINT_OPS.delete,
                    EditorTab::SearchAreas => SEARCH_AREA_OPS.delete,
                    EditorTab::Masks => MASK_OPS.delete,
                    EditorTab::Atlases => ATLAS_OPS.delete,
                    _ => return,
                };
                let (Some(prog), Some(name)) = (
                    self.nav.selected_program.clone(),
                    self.nav.selected_entity.clone(),
                ) else {
                    return;
                };
                delete(catalog, &prog, &name).inspect(|_| {
                    let overlay_refs_cleared = match tab {
                        EditorTab::Items => {
                            icons.invalidate_item(CatalogView::new(catalog), &prog, &name);
                            false
                        }
                        EditorTab::Points => settings.clear_overlay_point_refs(&prog, &name),
                        EditorTab::SearchAreas => {
                            settings.clear_overlay_search_area_refs(&prog, &name)
                        }
                        _ => false,
                    };
                    if overlay_refs_cleared {
                        let _ = self.persist_overlay_settings(settings);
                    }
                    self.nav.selected_entity = None;
                    match tab {
                        EditorTab::Items => self.reset_item_form(),
                        EditorTab::Masks => self.reset_mask_form(),
                        EditorTab::Atlases => self.reset_atlas_form(),
                        _ => self.drafts.name.clear(),
                    }
                })
            }
        };
        match result {
            Ok(fs_warn) => {
                if matches!(self.nav.tab, EditorTab::Points | EditorTab::SearchAreas) {
                    if let Some(name) = deleted_name.as_deref() {
                        previews.invalidate_entity(name);
                    }
                }
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.set_err(e.to_string());
                } else {
                    play_ui_delete_sound(settings);
                    let (msg, is_err) = status_with_fs_warn("Deleted.", fs_warn);
                    if is_err {
                        self.set_err(msg);
                    } else {
                        self.set_ok(msg);
                    }
                }
            }
            Err(e) => self.set_err(e.to_string()),
        }
    }

    pub fn persist(
        &mut self,
        db: &mut Database,
        macros: &[Macro],
        catalog: &mut ProgramCatalog,
    ) -> Result<(), sqyre_persist::PersistError> {
        db.save_and_reload_catalog(macros, catalog, crate::host::get().monitors())?;
        self.rebuild_list_cache(CatalogView::new(catalog));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_editor::form_fields::FormDrafts;
    use crate::data_editor::nav::EditorNav;
    use sqyre_persist::{ProgramCatalog, ProgramItem, ProgramMask, ProgramPoint};

    fn catalog_with_program() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.create_program("Game").unwrap();
        cat
    }

    fn editor(tab: EditorTab, program: &str, entity: &str, form_name: &str) -> DataEditor {
        DataEditor {
            nav: EditorNav {
                tab,
                selected_program: (!program.is_empty()).then(|| program.to_string()),
                selected_entity: (!entity.is_empty()).then(|| entity.to_string()),
                ..Default::default()
            },
            drafts: FormDrafts {
                name: form_name.to_string(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn status_warn_appends_message_and_flags_error() {
        let (msg, is_err) = status_with_fs_warn("Saved.", None);
        assert_eq!(msg, "Saved.");
        assert!(!is_err);

        let (msg, is_err) = status_with_fs_warn("Saved.", Some("icons dir locked".into()));
        assert!(msg.starts_with("Saved."), "{msg}");
        assert!(msg.contains("Warning: icons dir locked"), "{msg}");
        assert!(is_err);
    }

    #[test]
    fn new_entity_name_defaults_and_uniquifies() {
        // Blank form name falls back to the kind default.
        assert_eq!(new_entity_name("", "Item", |_| false), "Item");
        // Non-blank form name wins over the default.
        assert_eq!(new_entity_name(" Potion ", "Item", |_| false), "Potion");
        // Collisions append a counter.
        assert_eq!(
            new_entity_name("", "Item", |n| n == "Item" || n == "Item 2"),
            "Item 3"
        );
    }

    #[test]
    fn would_overwrite_program_rename_onto_existing() {
        let mut cat = catalog_with_program();
        cat.create_program("Other").unwrap();

        // Same name — no rename, no overwrite.
        let e = editor(EditorTab::Programs, "Game", "", "Game");
        assert!(e.would_overwrite(&cat).is_none());
        // Rename onto an existing program → confirm.
        let e = editor(EditorTab::Programs, "Game", "", "Other");
        assert_eq!(e.would_overwrite(&cat), Some(("Program", "Other".into())));
        // Rename to a free name → no overwrite.
        let e = editor(EditorTab::Programs, "Game", "", "Free");
        assert!(e.would_overwrite(&cat).is_none());
        // Nothing selected → nothing to overwrite.
        let e = editor(EditorTab::Programs, "", "", "Game");
        assert!(e.would_overwrite(&cat).is_none());
    }

    #[test]
    fn would_overwrite_item_rename_onto_existing() {
        let mut cat = catalog_with_program();
        for name in ["Potion", "Elixir"] {
            cat.upsert_item(
                "Game",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let e = editor(EditorTab::Items, "Game", "Potion", "Elixir");
        assert_eq!(e.would_overwrite(&cat), Some(("Item", "Elixir".into())));
        let e = editor(EditorTab::Items, "Game", "Potion", "Ether");
        assert!(e.would_overwrite(&cat).is_none());
        // Missing program or entity selection → no check.
        let e = editor(EditorTab::Items, "", "Potion", "Elixir");
        assert!(e.would_overwrite(&cat).is_none());
        let e = editor(EditorTab::Items, "Game", "", "Elixir");
        assert!(e.would_overwrite(&cat).is_none());
    }

    fn point_names(cat: &ProgramCatalog) -> Vec<String> {
        cat.get("Game")
            .and_then(|p| p.points_for("1920x1080"))
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[test]
    fn update_point_renames_over_an_existing_point_and_follows_references() {
        let mut cat = catalog_with_program();
        for name in ["Spawn", "Gate"] {
            cat.upsert_point(
                "Game",
                ProgramPoint {
                    name: name.into(),
                    ..ProgramPoint::default()
                },
            )
            .unwrap();
        }
        let mut settings = UserSettings::default();
        let mut overlay_dirty = false;
        let mut e = editor(EditorTab::Points, "Game", "Spawn", "Gate");
        e.drafts.point.x = "7".into();
        e.drafts.point.y = "8".into();
        e.update_point(
            &mut cat,
            &mut [],
            &mut settings,
            &mut overlay_dirty,
            "Gate",
            true,
        )
        .unwrap();
        assert_eq!(point_names(&cat), ["Gate"]);
        let gate = &cat.get("Game").unwrap().points_for("1920x1080").unwrap()["Gate"];
        assert_eq!(gate.x, ScalarValue::Int(7));
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Gate"));
    }

    #[test]
    fn update_mask_inserts_a_new_mask_and_selects_it() {
        let mut cat = catalog_with_program();
        let mut e = editor(EditorTab::Masks, "Game", "", "Ring");
        e.drafts.mask.shape = "circle".into();
        e.update_mask(&mut cat, "Ring", false).unwrap();
        let ring = &cat.get("Game").unwrap().masks["Ring"];
        assert_eq!(ring.shape, sqyre_domain::MaskShape::Circle);
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Ring"));

        // A rename failure leaves the selection on the old name.
        let mut e = editor(EditorTab::Masks, "Game", "Missing", "Other");
        e.drafts.mask.shape = "circle".into();
        assert!(e.update_mask(&mut cat, "Other", false).is_err());
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Missing"));
    }

    #[test]
    fn on_delete_point_clears_overlay_refs_and_selection() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            let mut cat = catalog_with_program();
            cat.upsert_point(
                "Game",
                ProgramPoint {
                    name: "Spawn".into(),
                    ..ProgramPoint::default()
                },
            )
            .unwrap();
            let mut settings = UserSettings::default();
            let mut btn = OverlayButtonConfig::new("b1", "Game");
            btn.point = "Game~Spawn".into();
            settings.overlay.overlay_buttons.push(btn);
            let mut db = Database::default();
            let mut icons = IconCache::new();
            let ctx = egui::Context::default();
            let bridge = sqyre_hotkeys::ScreenClickBridge::default();
            let mut filters = Vec::new();
            let mut env = DataEditorCtx {
                ctx: &ctx,
                db: &mut db,
                macros: &mut [],
                catalog: &mut cat,
                icons: &mut icons,
                screen_click: &bridge,
                settings: &mut settings,
                hotkey_tag_filters: &mut filters,
            };
            let mut e = editor(EditorTab::Points, "Game", "Spawn", "Spawn");
            e.on_delete(&mut env, &mut PreviewTooltipCache::default());
            assert!(e.nav.selected_entity.is_none());
            assert!(e.drafts.name.is_empty());
            assert!(point_names(&cat).is_empty());
            assert!(settings.overlay.overlay_buttons[0].point.is_empty());
        });
    }

    #[test]
    fn would_overwrite_point_checks_active_resolution_bucket() {
        let mut cat = catalog_with_program();
        for name in ["Spawn", "Gate"] {
            cat.upsert_point(
                "Game",
                ProgramPoint {
                    name: name.into(),
                    monitor: 1,
                    x: ScalarValue::Int(1),
                    y: ScalarValue::Int(2),
                },
            )
            .unwrap();
        }

        let e = editor(EditorTab::Points, "Game", "Spawn", "Gate");
        assert_eq!(e.would_overwrite(&cat), Some(("Point", "Gate".into())));
        let e = editor(EditorTab::Points, "Game", "Spawn", "Nowhere");
        assert!(e.would_overwrite(&cat).is_none());
    }

    #[test]
    fn would_overwrite_mask_and_atlas_tabs() {
        let mut cat = catalog_with_program();
        cat.upsert_mask(
            "Game",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_atlas(
            "Game",
            sqyre_persist::ProgramAtlas {
                name: "inv".into(),
                ..Default::default()
            },
        )
        .unwrap();

        let e = editor(EditorTab::Masks, "Game", "other", "circle");
        assert_eq!(e.would_overwrite(&cat), Some(("Mask", "circle".into())));
        let e = editor(EditorTab::Atlases, "Game", "other", "inv");
        assert_eq!(e.would_overwrite(&cat), Some(("Atlas", "inv".into())));
    }

    #[test]
    fn would_overwrite_skips_search_area_and_tool_tabs() {
        let mut cat = catalog_with_program();
        cat.upsert_search_area(
            "Game",
            sqyre_persist::ProgramSearchArea {
                name: "zone".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let e = editor(EditorTab::SearchAreas, "Game", "other", "zone");
        assert_eq!(
            e.would_overwrite(&cat),
            Some(("Search area", "zone".into()))
        );

        // Tools / Overlay tabs never overwrite catalog entities.
        for tab in [
            EditorTab::ScreenCap,
            EditorTab::MatchCheck,
            EditorTab::Overlay,
        ] {
            let e = editor(tab, "Game", "x", "y");
            assert!(e.would_overwrite(&cat).is_none(), "{tab:?}");
        }
    }
}
