//! Create / update / delete / persist catalog entities.

use super::{DataEditor, DataEditorCtx, EditorTab, PendingConfirm};
use crate::icons::cache::IconCache;
use crate::preview_tooltip::PreviewTooltipCache;
use sqyre_domain::RefHolder;
use sqyre_domain::{EntityChange, EntityTarget, Macro, ProgramEntityKind};
use sqyre_persist::{
    merge_fs_warning, CatalogView, Database, FsWarn, Library, ProgramAtlas, ProgramCatalog,
    ProgramEntity, ProgramItem, ProgramMask, ProgramPoint, ProgramSearchArea, UserSettings,
};
use sqyre_ports::ProcessIcon;
use sqyre_validate::validate_name;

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
        crate::host::log::warn(format!("save process icon for {program:?}: {e}"));
        return;
    }
    // Prefer the freshly saved file next time live OS lookup misses.
    icons.invalidate_process(path, window_title);
    icons.invalidate_path(&catalog.process_icon_path(program));
}

fn fetch_process_icon(process_path: &str, window_title: &str) -> Option<ProcessIcon> {
    crate::host::windows().process_icon(process_path, window_title)
}

/// Why the Data Editor's Update did not save.
#[derive(Debug, thiserror::Error)]
pub(crate) enum UpdateError {
    #[error("select a program first")]
    NoProgram,
    #[error("grid and stack sizes must be whole numbers")]
    ItemGrid,
    #[error("grid rows and columns must be whole numbers")]
    SearchAreaGrid,
    #[error("mask shape must be rectangle or circle")]
    MaskShape,
    #[error("atlas needs at least one search area or point")]
    EmptyAtlas,
    #[error("{kind} {name:?} not in program {program}")]
    MissingMember {
        kind: sqyre_domain::CoordKind,
        name: String,
        program: String,
    },
    #[error(transparent)]
    Persist(#[from] sqyre_persist::PersistError),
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

/// Apply `change` to every macro and to the catalog's overlay buttons;
/// returns the references it changed.
pub(super) fn follow_change(
    change: &EntityChange,
    catalog: &mut ProgramCatalog,
    macros: &mut [Macro],
) -> Vec<sqyre_domain::RefEdit> {
    let mut edits = Vec::new();
    for m in macros.iter_mut() {
        edits.extend(m.follow(change));
    }
    edits.extend(catalog.follow(change));
    edits
}

fn created_message(kind: ProgramEntityKind) -> String {
    format!("Created {}.", kind.spec().noun)
}

impl DataEditor {
    /// The selected program, or [`UpdateError::NoProgram`].
    fn selected_program_for_update(&self) -> Result<String, UpdateError> {
        self.nav
            .selected_program
            .clone()
            .ok_or(UpdateError::NoProgram)
    }

    pub(crate) fn on_new(&mut self, env: &mut DataEditorCtx<'_>) {
        let DataEditorCtx {
            db,
            library,
            screen_click,
            settings,
            ..
        } = env;
        let (macros, catalog) = library.parts_mut();
        self.status_banner.clear();
        self.jobs.save_after_record = false;
        self.prefer_focused_program_for_new(CatalogView::new(catalog), settings);
        // `None`: nothing was created and the reason is already reported.
        let created = match self.nav.tab {
            EditorTab::Programs => Some({
                let base = match self.drafts.name.trim() {
                    "" => "New Program",
                    name => name,
                };
                let name = sqyre_validate::unique_name(base, |n| catalog.get(n).is_some());
                catalog.create_program(&name).map(|()| {
                    self.nav.selected_program = Some(name.clone());
                    self.drafts.name = name;
                    self.drafts.program.process_path.clear();
                    self.drafts.program.window_title.clear();
                    self.drafts.tags.clear();
                    self.drafts.tag_draft.clear();
                    "Created program.".to_string()
                })
            }),
            EditorTab::Entity(ProgramEntityKind::Item) => {
                self.create_named::<ProgramItem>(catalog, settings)
            }
            EditorTab::Entity(ProgramEntityKind::Point) => {
                self.create_named::<ProgramPoint>(catalog, settings)
            }
            EditorTab::Entity(ProgramEntityKind::SearchArea) => {
                self.create_named::<ProgramSearchArea>(catalog, settings)
            }
            EditorTab::Entity(ProgramEntityKind::Mask) => {
                self.create_named::<ProgramMask>(catalog, settings)
            }
            EditorTab::Entity(ProgramEntityKind::Atlas) => 'atlas: {
                let Some(prog) = self.selected_program_or_err() else {
                    break 'atlas None;
                };
                if self.drafts.atlas.members.is_empty() {
                    self.status_banner
                        .set_err("Add at least one search area or point to the atlas.");
                    break 'atlas None;
                }
                let members = self.drafts.atlas.member_ids();
                let disabled = self.drafts.atlas.disabled_ids();
                Some(
                    self.create_entity(catalog, settings, &prog, |name| ProgramAtlas {
                        name,
                        members,
                        disabled,
                    })
                    .map(|()| created_message(ProgramEntityKind::Atlas)),
                )
            }
            EditorTab::ScreenCap => {
                self.status_banner.set_err(format!(
                    "Use Save on the {} tab to write the preview screenshot.",
                    EditorTab::ScreenCap.label()
                ));
                return;
            }
            EditorTab::MatchCheck => {
                self.status_banner.set_err(format!(
                    "{} is read-only — select an item to probe.",
                    EditorTab::MatchCheck.label()
                ));
                return;
            }
            EditorTab::Entity(ProgramEntityKind::OverlayButton) => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                Some(self.create_overlay_button(catalog, macros, settings, &prog))
            }
        };
        let Some(created) = created else {
            return;
        };
        match created {
            Ok(msg) => {
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.status_banner.set_err(e.to_string());
                } else {
                    play_ui_add_sound(settings);
                    match self.nav.tab {
                        EditorTab::Entity(ProgramEntityKind::Point) if !screen_click.is_armed() => {
                            self.jobs.save_after_record = true;
                            screen_click.arm_point();
                            self.status_banner
                                .set_ok(format!("{msg} Recording… left-click to capture X/Y."));
                        }
                        EditorTab::Entity(ProgramEntityKind::SearchArea)
                            if !screen_click.is_armed() =>
                        {
                            self.jobs.save_after_record = true;
                            screen_click.arm_search_area();
                            self.status_banner
                                .set_ok(format!("{msg} Recording… click two corners."));
                        }
                        _ => self.status_banner.set_ok(msg),
                    }
                }
            }
            Err(e) => self.status_banner.set_err(e.to_string()),
        }
    }

    /// New overlay button in `prog` for the first macro without one there.
    fn create_overlay_button(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &[Macro],
        settings: &UserSettings,
        prog: &str,
    ) -> Result<String, sqyre_persist::PersistError> {
        let taken = catalog
            .get(prog)
            .map(|p| p.overlay_buttons.len())
            .unwrap_or_default();
        let Some(m) = macros
            .iter()
            .find(|m| !catalog.has_entity(ProgramEntityKind::OverlayButton, prog, &m.name))
        else {
            return Err(sqyre_persist::PersistError::Message(format!(
                "Every macro already has an overlay button in {prog}."
            )));
        };
        let mut btn = settings.overlay.new_button(&m.name, prog);
        btn.icon = crate::icons::overlay::DEFAULT_ICON_ID.into();
        (btn.x, btn.y) = super::overlay::default_overlay_xy(catalog, taken);
        catalog.upsert_entity(prog, btn)?;
        self.nav.selected_entity = Some(m.name.clone());
        self.load_form(CatalogView::new(catalog), settings);
        Ok(created_message(ProgramEntityKind::OverlayButton))
    }

    /// New `T` in the selected program. `None` when no program is selected
    /// (already reported).
    fn create_named<T: ProgramEntity>(
        &mut self,
        catalog: &mut ProgramCatalog,
        settings: &UserSettings,
    ) -> Option<Result<String, sqyre_persist::PersistError>> {
        let prog = self.selected_program_or_err()?;
        Some(
            self.create_entity(catalog, settings, &prog, T::named)
                .map(|()| created_message(T::KIND)),
        )
    }

    pub(crate) fn on_update(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        // Check overwrite for renames onto existing keys
        if let Some((kind, name)) = self.would_overwrite(env.library.catalog()) {
            self.prompts
                .confirm
                .open(PendingConfirm::Overwrite { kind, name });
            return;
        }
        self.apply_update(env, false, previews);
    }

    pub(crate) fn would_overwrite(
        &self,
        catalog: &ProgramCatalog,
    ) -> Option<(&'static str, String)> {
        let new = self.drafts.name.trim();
        if self.nav.tab == EditorTab::Programs {
            let old = self.nav.selected_program.as_deref()?;
            return (old != new && catalog.get(new).is_some())
                .then(|| ("Program", new.to_string()));
        }
        let kind = self.nav.tab.entity_kind()?;
        let prog = self.nav.selected_program.as_deref()?;
        let old = self.nav.selected_entity.as_deref()?;
        (old != new && catalog.has_entity(kind, prog, new))
            .then(|| (kind.spec().title, new.to_string()))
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
            library,
            settings,
            icons,
            hotkey_tag_filters,
            ..
        } = env;
        let (macros, catalog) = library.parts_mut();
        self.status_banner.clear();
        if matches!(
            self.nav.tab,
            EditorTab::Entity(ProgramEntityKind::OverlayButton)
        ) {
            self.apply_overlay_update(db, macros, catalog, overlay_ppp);
            return;
        }
        let new_name = self.drafts.name.trim().to_string();
        // Checked before the Overwrite delete below runs. The tools (Screen
        // Cap, Match Check) name nothing here.
        if let Some(Err(e)) = self
            .nav
            .tab
            .kind()
            .map(|kind| validate_name(kind, &new_name))
        {
            self.status_banner.set_err(format!("Invalid name: {e}"));
            return;
        }

        let old_entity = self.nav.selected_entity.clone();
        let mut settings_dirty = false;
        let result: Result<FsWarn, UpdateError> = match self.nav.tab {
            EditorTab::Programs => {
                let saved: Result<FsWarn, sqyre_persist::PersistError> =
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
                                let change = EntityChange::Renamed {
                                    target: EntityTarget::Program(old.clone()),
                                    new_name: new_name.clone(),
                                };
                                sqyre_domain::apply_tag_change(&mut self.drafts.tags, &change);
                                self.drafts.tags.retain(|tag| tag.trim() != new_name);
                                set_program_identity(
                                    catalog,
                                    icons,
                                    &new_name,
                                    self.drafts.program.process_path.clone(),
                                    self.drafts.program.window_title.clone(),
                                    self.drafts.tags.clone(),
                                )?;
                                follow_change(&change, catalog, macros);
                                settings.follow(&change);
                                // Destructuring `&mut DataEditorCtx` reborrows this field once more.
                                let live_filters = &mut **hotkey_tag_filters;
                                sqyre_domain::apply_tag_change(live_filters, &change);
                                if settings.runtime.hotkey_tag_filters != *live_filters {
                                    settings.runtime.hotkey_tag_filters.clone_from(live_filters);
                                }
                                settings_dirty = true;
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
                    };
                saved.map_err(UpdateError::from)
            }
            EditorTab::Entity(kind) => {
                match kind {
                    ProgramEntityKind::Item => {
                        self.update_item(catalog, icons, macros, &new_name, overwrite)
                    }
                    ProgramEntityKind::Point => self.update_point(catalog, macros, overwrite),
                    ProgramEntityKind::SearchArea => {
                        self.update_search_area(catalog, macros, overwrite)
                    }
                    ProgramEntityKind::Mask => self.update_mask(catalog, macros, overwrite),
                    ProgramEntityKind::Atlas => self.update_atlas(catalog, macros, overwrite),
                    // Saved above by `apply_overlay_update`.
                    ProgramEntityKind::OverlayButton => Ok(None),
                }
            }
            EditorTab::ScreenCap | EditorTab::MatchCheck => Ok(None),
        };

        match result {
            Ok(fs_warn) => {
                if matches!(
                    self.nav.tab,
                    EditorTab::Entity(ProgramEntityKind::Point)
                        | EditorTab::Entity(ProgramEntityKind::SearchArea)
                ) {
                    if let Some(old) = old_entity.as_deref() {
                        previews.invalidate_entity(old);
                    }
                    previews.invalidate_entity(&new_name);
                }
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.status_banner.set_err(e.to_string());
                } else {
                    let overlay_ok = !settings_dirty || self.persist_settings(settings);
                    self.load_form(CatalogView::new(catalog), settings);
                    if overlay_ok {
                        let (msg, is_err) = status_with_fs_warn("Saved.", fs_warn);
                        if is_err {
                            self.status_banner.set_err(msg);
                        } else {
                            self.status_banner.set_ok(msg);
                        }
                    }
                }
            }
            Err(e) => self.status_banner.set_err(e.to_string()),
        }
    }

    pub(crate) fn update_item(
        &mut self,
        catalog: &mut ProgramCatalog,
        icons: &mut IconCache,
        macros: &mut [Macro],
        new_name: &str,
        overwrite: bool,
    ) -> Result<FsWarn, UpdateError> {
        let prog = self.selected_program_for_update()?;
        let item = self.drafts.item().ok_or(UpdateError::ItemGrid)?;
        let old = self.nav.selected_entity.clone();
        let fs_warn = self.save_entity(catalog, macros, &prog, overwrite, item)?;
        for name in old.iter().map(String::as_str).chain([new_name]) {
            icons.invalidate_item(CatalogView::new(catalog), &prog, name);
        }
        Ok(fs_warn)
    }

    pub(crate) fn update_point(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        overwrite: bool,
    ) -> Result<FsWarn, UpdateError> {
        let prog = self.selected_program_for_update()?;
        let pt = self.drafts.point();
        Ok(self.save_entity(catalog, macros, &prog, overwrite, pt)?)
    }

    pub(crate) fn update_search_area(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        overwrite: bool,
    ) -> Result<FsWarn, UpdateError> {
        let prog = self.selected_program_for_update()?;
        let sa = self
            .drafts
            .search_area()
            .ok_or(UpdateError::SearchAreaGrid)?;
        Ok(self.save_entity(catalog, macros, &prog, overwrite, sa)?)
    }

    pub(crate) fn update_mask(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        overwrite: bool,
    ) -> Result<FsWarn, UpdateError> {
        let prog = self.selected_program_for_update()?;
        let mask = self.drafts.mask().ok_or(UpdateError::MaskShape)?;
        Ok(self.save_entity(catalog, macros, &prog, overwrite, mask)?)
    }

    pub(crate) fn update_atlas(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        overwrite: bool,
    ) -> Result<FsWarn, UpdateError> {
        let prog = self.selected_program_for_update()?;
        if self.drafts.atlas.members.is_empty() {
            return Err(UpdateError::EmptyAtlas);
        }
        let res = catalog.resolution_key().to_string();
        if let Some(p) = catalog.get(&prog) {
            for member in &self.drafts.atlas.members {
                let present = p
                    .entity_names(member.kind.entity_kind(), &res)
                    .iter()
                    .any(|(key, _)| *key == member.name);
                if !present {
                    return Err(UpdateError::MissingMember {
                        kind: member.kind,
                        name: member.name.clone(),
                        program: prog,
                    });
                }
            }
        }
        let atlas = self.drafts.atlas();
        Ok(self.save_entity(catalog, macros, &prog, overwrite, atlas)?)
    }

    /// Add a new entity to `prog`, named from the form or the kind's default and
    /// made unique, then select it.
    fn create_entity<T: ProgramEntity>(
        &mut self,
        catalog: &mut ProgramCatalog,
        settings: &UserSettings,
        prog: &str,
        build: impl FnOnce(String) -> T,
    ) -> Result<(), sqyre_persist::PersistError> {
        let name = catalog.create_entity(prog, &self.drafts.name, build)?;
        self.nav.selected_entity = Some(name);
        self.load_form(CatalogView::new(catalog), settings);
        Ok(())
    }

    /// Store `entity` in `prog`. When the selected entity is being renamed,
    /// `overwrite` first deletes an entity already holding the new name, then
    /// the rename runs and macros and settings follow it. Leaves the stored
    /// entity selected.
    fn save_entity<T: ProgramEntity>(
        &mut self,
        catalog: &mut ProgramCatalog,
        macros: &mut [Macro],
        prog: &str,
        overwrite: bool,
        entity: T,
    ) -> Result<FsWarn, sqyre_persist::PersistError> {
        let new_name = entity.name().to_string();
        let mut fs_warn = None;
        let renamed_from = self
            .nav
            .selected_entity
            .clone()
            .filter(|old| *old != new_name);
        if let Some(old) = renamed_from {
            if overwrite {
                if let Ok(w) = catalog.delete_entity(T::KIND, prog, &new_name) {
                    merge_fs_warning(&mut fs_warn, w);
                }
            }
            merge_fs_warning(
                &mut fs_warn,
                catalog.rename_entity(T::KIND, prog, &old, &new_name)?,
            );
            let change = EntityChange::Renamed {
                target: EntityTarget::of(T::KIND, prog, old),
                new_name: new_name.clone(),
            };
            follow_change(&change, catalog, macros);
            self.nav.selected_entity = Some(new_name.clone());
        }
        catalog.upsert_entity(prog, entity)?;
        self.nav.selected_entity = Some(new_name);
        Ok(fs_warn)
    }

    /// Carry out a confirm the user accepted in [`super::dialogs::EditorPrompts`].
    pub(super) fn apply_confirm(
        &mut self,
        confirmed: PendingConfirm,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        let catalog = CatalogView::new(env.library.catalog());
        match confirmed {
            PendingConfirm::Delete { .. } => self.on_delete(env, previews),
            PendingConfirm::Overwrite { .. } => self.apply_update(env, true, previews),
            PendingConfirm::DeleteVariant { variant } => self.delete_icon_variant(env, &variant),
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
            library,
            icons,
            settings,
            hotkey_tag_filters,
            ..
        } = env;
        let (macros, catalog) = library.parts_mut();
        self.status_banner.clear();
        let deleted_name = self.nav.selected_entity.clone();
        let result: Result<FsWarn, sqyre_persist::PersistError> = match self.nav.tab {
            EditorTab::Programs => {
                let Some(name) = self.nav.selected_program.clone() else {
                    return;
                };
                catalog.delete_program(&name).inspect(|_| {
                    let change = EntityChange::Deleted(EntityTarget::Program(name.clone()));
                    let live_filters = &mut **hotkey_tag_filters;
                    if !sqyre_domain::apply_tag_change(live_filters, &change).is_empty() {
                        self.jobs.hotkey_refresh = true;
                    }
                    follow_change(&change, catalog, macros);
                    if !settings.follow(&change).is_empty() {
                        let _ = self.persist_settings(settings);
                    }
                    if let Some(id) = self.prompts.overlay_icon_picker_for.as_deref() {
                        if catalog.overlay_button(id).is_none() {
                            self.prompts.overlay_icon_picker_for = None;
                        }
                    }
                    self.nav.selected_program = None;
                    self.drafts.name.clear();
                })
            }
            tab => {
                let Some(kind) = tab.entity_kind() else {
                    return;
                };
                let (Some(prog), Some(name)) = (
                    self.nav.selected_program.clone(),
                    self.nav.selected_entity.clone(),
                ) else {
                    return;
                };
                catalog.delete_entity(kind, &prog, &name).inspect(|_| {
                    if kind == ProgramEntityKind::Item {
                        icons.invalidate_item(CatalogView::new(catalog), &prog, &name);
                    }
                    let change = EntityChange::Deleted(EntityTarget::of(kind, &prog, &name));
                    follow_change(&change, catalog, macros);
                    self.nav.selected_entity = None;
                    match tab {
                        EditorTab::Entity(ProgramEntityKind::OverlayButton) => {
                            self.prompts.overlay_icon_picker_for = None;
                            self.reset_overlay_form();
                        }
                        EditorTab::Entity(ProgramEntityKind::Item) => self.reset_item_form(),
                        EditorTab::Entity(ProgramEntityKind::Mask) => self.reset_mask_form(),
                        EditorTab::Entity(ProgramEntityKind::Atlas) => self.reset_atlas_form(),
                        _ => self.drafts.name.clear(),
                    }
                })
            }
        };
        match result {
            Ok(fs_warn) => {
                if matches!(
                    self.nav.tab,
                    EditorTab::Entity(ProgramEntityKind::Point)
                        | EditorTab::Entity(ProgramEntityKind::SearchArea)
                ) {
                    if let Some(name) = deleted_name.as_deref() {
                        previews.invalidate_entity(name);
                    }
                }
                if let Err(e) = self.persist(db, macros, catalog) {
                    self.status_banner.set_err(e.to_string());
                } else {
                    play_ui_delete_sound(settings);
                    let (msg, is_err) = status_with_fs_warn("Deleted.", fs_warn);
                    if is_err {
                        self.status_banner.set_err(msg);
                    } else {
                        self.status_banner.set_ok(msg);
                    }
                }
            }
            Err(e) => self.status_banner.set_err(e.to_string()),
        }
    }

    /// [`Self::persist`] of the whole library.
    pub(crate) fn persist_library(
        &mut self,
        db: &mut Database,
        library: &mut Library,
    ) -> Result<(), sqyre_persist::PersistError> {
        let (macros, catalog) = library.parts_mut();
        self.persist(db, macros, catalog)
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
    use sqyre_domain::ScalarValue;
    use sqyre_persist::OverlayButtonConfig;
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
            cat.upsert_entity(
                "Game",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Item),
            "Game",
            "Potion",
            "Elixir",
        );
        assert_eq!(e.would_overwrite(&cat), Some(("Item", "Elixir".into())));
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Item),
            "Game",
            "Potion",
            "Ether",
        );
        assert!(e.would_overwrite(&cat).is_none());
        // Missing program or entity selection → no check.
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Item),
            "",
            "Potion",
            "Elixir",
        );
        assert!(e.would_overwrite(&cat).is_none());
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Item),
            "Game",
            "",
            "Elixir",
        );
        assert!(e.would_overwrite(&cat).is_none());
    }

    fn point_names(cat: &ProgramCatalog) -> Vec<String> {
        cat.get("Game")
            .and_then(|p| p.listed::<ProgramPoint>("1920x1080"))
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[test]
    fn update_point_renames_over_an_existing_point_and_follows_references() {
        let mut cat = catalog_with_program();
        for name in ["Spawn", "Gate"] {
            cat.upsert_entity(
                "Game",
                ProgramPoint {
                    name: name.into(),
                    ..ProgramPoint::default()
                },
            )
            .unwrap();
        }
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Gate",
        );
        e.drafts.point.x = "7".into();
        e.drafts.point.y = "8".into();
        e.update_point(&mut cat, &mut [], true).unwrap();
        assert_eq!(point_names(&cat), ["Gate"]);
        let gate = &cat
            .get("Game")
            .unwrap()
            .listed::<ProgramPoint>("1920x1080")
            .unwrap()["Gate"];
        assert_eq!(gate.x, ScalarValue::Int(7));
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Gate"));
    }

    #[test]
    fn update_mask_inserts_a_new_mask_and_selects_it() {
        let mut cat = catalog_with_program();
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Mask),
            "Game",
            "",
            "Ring",
        );
        e.drafts.mask.shape = "circle".into();
        e.update_mask(&mut cat, &mut [], false).unwrap();
        let ring = &cat.get("Game").unwrap().masks["Ring"];
        assert_eq!(ring.shape, sqyre_domain::MaskShape::Circle);
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Ring"));

        // A rename failure leaves the selection on the old name.
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Mask),
            "Game",
            "Missing",
            "Other",
        );
        e.drafts.mask.shape = "circle".into();
        assert!(e.update_mask(&mut cat, &mut [], false).is_err());
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Missing"));
    }

    /// Run `f` with a data-editor env over `cat` and `settings`, saving into a temp dir.
    fn with_env(
        cat: &mut ProgramCatalog,
        settings: &mut UserSettings,
        f: impl FnOnce(&mut DataEditorCtx<'_>),
    ) {
        with_env_macros(cat, settings, &mut [], f);
    }

    /// [`with_env`] with `macros` as the macro library.
    fn with_env_macros(
        cat: &mut ProgramCatalog,
        settings: &mut UserSettings,
        macros: &mut [Macro],
        f: impl FnOnce(&mut DataEditorCtx<'_>),
    ) {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            let mut db = Database::default();
            let mut icons = IconCache::new();
            let ctx = egui::Context::default();
            let bridge = sqyre_hotkeys::ScreenClickBridge::default();
            let mut filters = Vec::new();
            let mut library =
                Library::new(macros.to_vec(), Default::default(), std::mem::take(cat));
            f(&mut DataEditorCtx {
                ctx: &ctx,
                db: &mut db,
                library: &mut library,
                icons: &mut icons,
                screen_click: &bridge,
                settings,
                hotkey_tag_filters: &mut filters,
            });
            // Hand the results back in the caller's macro order.
            for m in macros.iter_mut() {
                if let Some(saved) = library.macros().iter().find(|s| s.name == m.name) {
                    *m = saved.clone();
                }
            }
            *cat = library.catalog().clone();
        });
    }

    #[test]
    fn new_overlay_button_takes_the_first_macro_without_one() {
        let mut cat = catalog_with_program();
        cat.upsert_entity("Game", OverlayButtonConfig::new("Farm", ""))
            .unwrap();
        let mut settings = UserSettings::default();
        let mut macros = [Macro::new("Farm", 0, vec![]), Macro::new("Mine", 0, vec![])];
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::OverlayButton),
            "Game",
            "",
            "",
        );
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| e.on_new(env));
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Mine"));
        assert!(cat.overlay_button("Game~Mine").is_some());

        // Every macro has a button here now: New adds nothing.
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| e.on_new(env));
        assert_eq!(cat.get("Game").unwrap().overlay_buttons.len(), 2);
    }

    #[test]
    fn delete_confirm_lists_what_the_delete_clears() {
        let mut cat = catalog_with_program();
        cat.upsert_entity(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                ..ProgramPoint::default()
            },
        )
        .unwrap();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.point = "Game~Spawn".into();
        cat.upsert_entity("Game", btn).unwrap();
        let mut farm = Macro::new("Farm", 0, vec![]);
        farm.root = sqyre_domain::root_loop(vec![sqyre_domain::Action::new(
            sqyre_domain::ActionKind::Move {
                point: sqyre_domain::CoordinateRef("Game~Spawn".into()),
                smooth: false,
                smooth_low: 0.0,
                smooth_high: 0.0,
                smooth_delay_ms: 0,
            },
        )]);
        let macros = [farm];
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Spawn",
        );
        let lines = e.delete_ref_lines(&cat, &macros, &UserSettings::default());
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].starts_with("overlay button “Farm” in Game"),
            "{lines:?}"
        );
        assert!(lines[1].starts_with("macro “Farm”"), "{lines:?}");
        assert_eq!(
            cat.overlay_button("Game~Farm").unwrap().point,
            "Game~Spawn",
            "the preview changes nothing"
        );
    }

    #[test]
    fn on_delete_point_clears_overlay_refs_and_selection() {
        let mut cat = catalog_with_program();
        cat.upsert_entity(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                ..ProgramPoint::default()
            },
        )
        .unwrap();
        let mut settings = UserSettings::default();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.point = "Game~Spawn".into();
        cat.upsert_entity("Game", btn).unwrap();
        let mut macros = [Macro::new("Farm", 0, vec![])];
        macros[0].root = sqyre_domain::root_loop(vec![sqyre_domain::Action::new(
            sqyre_domain::ActionKind::Move {
                point: sqyre_domain::CoordinateRef("Game~Spawn".into()),
                smooth: false,
                smooth_low: 0.0,
                smooth_high: 0.0,
                smooth_delay_ms: 0,
            },
        )]);
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Spawn",
        );
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| {
            e.on_delete(env, &mut PreviewTooltipCache::default());
        });
        assert!(e.nav.selected_entity.is_none());
        assert!(e.drafts.name.is_empty());
        assert!(point_names(&cat).is_empty());
        assert!(cat.overlay_button("Game~Farm").unwrap().point.is_empty());
        let mut points = Vec::new();
        macros[0].root.walk(&mut |a| {
            if let sqyre_domain::ActionKind::Move { point, .. } = &a.kind {
                points.push(point.as_str().to_string());
            }
        });
        assert_eq!(points, [""], "the deleted point is cleared from macros");
    }

    #[test]
    fn deleting_a_variant_removes_the_image_search_targets_that_name_it() {
        let icons = tempfile::tempdir().unwrap();
        let mut cat = catalog_with_program();
        cat.set_images_root(Some(icons.path().to_path_buf()));
        cat.upsert_entity(
            "Game",
            sqyre_persist::ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )
        .unwrap();
        for variant in ["Original", "Shiny"] {
            let path = crate::icons::variants::variant_path(
                CatalogView::new(&cat),
                "Game",
                "Potion",
                variant,
            )
            .unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"png").unwrap();
        }
        let mut macros = [Macro::new("Farm", 0, vec![])];
        macros[0].root = sqyre_domain::root_loop(vec![sqyre_domain::Action::new(
            sqyre_domain::ActionKind::ImageSearch(Box::new(sqyre_domain::ImageSearchData {
                targets: vec!["Game~Potion~Shiny".into(), "Game~Potion~Original".into()],
                ..Default::default()
            })),
        )]);
        let mut settings = UserSettings::default();
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Item),
            "Game",
            "Potion",
            "Potion",
        );
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| {
            e.apply_confirm(
                PendingConfirm::DeleteVariant {
                    variant: "Shiny".into(),
                },
                env,
                &mut PreviewTooltipCache::default(),
            );
        });
        let mut targets = Vec::new();
        macros[0].root.walk(&mut |a| {
            if let sqyre_domain::ActionKind::ImageSearch(d) = &a.kind {
                targets.clone_from(&d.targets);
            }
        });
        assert_eq!(targets, ["Game~Potion~Original"]);
    }

    #[test]
    fn on_new_mask_takes_the_default_name_and_uniquifies_it() {
        let mut cat = catalog_with_program();
        let mut settings = UserSettings::default();
        let mut e = editor(EditorTab::Entity(ProgramEntityKind::Mask), "Game", "", "");
        with_env(&mut cat, &mut settings, |env| {
            e.on_new(env);
            e.nav.selected_entity = None;
            e.drafts.name.clear();
            e.on_new(env);
        });
        let masks: Vec<_> = cat.get("Game").unwrap().masks.keys().cloned().collect();
        assert_eq!(masks, ["New Mask", "New Mask 2"]);
        assert_eq!(e.nav.selected_entity.as_deref(), Some("New Mask 2"));
    }

    #[test]
    fn would_overwrite_point_checks_active_resolution_bucket() {
        let mut cat = catalog_with_program();
        for name in ["Spawn", "Gate"] {
            cat.upsert_entity(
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

        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Gate",
        );
        assert_eq!(e.would_overwrite(&cat), Some(("Point", "Gate".into())));
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Nowhere",
        );
        assert!(e.would_overwrite(&cat).is_none());
    }

    #[test]
    fn would_overwrite_mask_and_atlas_tabs() {
        let mut cat = catalog_with_program();
        cat.upsert_entity(
            "Game",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
            "Game",
            sqyre_persist::ProgramAtlas {
                name: "inv".into(),
                ..Default::default()
            },
        )
        .unwrap();

        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Mask),
            "Game",
            "other",
            "circle",
        );
        assert_eq!(e.would_overwrite(&cat), Some(("Mask", "circle".into())));
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Atlas),
            "Game",
            "other",
            "inv",
        );
        assert_eq!(e.would_overwrite(&cat), Some(("Atlas", "inv".into())));
    }

    #[test]
    fn would_overwrite_skips_search_area_and_tool_tabs() {
        let mut cat = catalog_with_program();
        cat.upsert_entity(
            "Game",
            sqyre_persist::ProgramSearchArea {
                name: "zone".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::SearchArea),
            "Game",
            "other",
            "zone",
        );
        assert_eq!(
            e.would_overwrite(&cat),
            Some(("Search Area", "zone".into()))
        );

        // Tools / Overlay tabs never overwrite catalog entities.
        for tab in [
            EditorTab::ScreenCap,
            EditorTab::MatchCheck,
            EditorTab::Entity(ProgramEntityKind::OverlayButton),
        ] {
            let e = editor(tab, "Game", "x", "y");
            assert!(e.would_overwrite(&cat).is_none(), "{tab:?}");
        }
    }
}
