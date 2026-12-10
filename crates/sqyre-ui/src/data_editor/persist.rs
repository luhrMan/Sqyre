//! Create / update / delete / persist catalog entities.

use super::entity_form::{entity_form, EntityForm, ValueCtx};
use super::{DataEditor, DataEditorCtx, EditorTab, PendingConfirm};
use crate::icons::cache::IconCache;
use sqyre_domain::{EntityKind, EntityTarget, HotkeyTagFilters};
use sqyre_persist::{
    CatalogView, ChangeReport, EntityOp, FsWarn, ProgramCatalog, Replace, UserSettings,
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
    #[error("select an overlay button first")]
    NoOverlayButton,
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

/// A change that went through, and whether the settings it touched saved.
pub(super) struct Committed {
    pub(super) report: ChangeReport,
    pub(super) settings_ok: bool,
}

impl DataEditor {
    /// Apply `ops` through [`Library::commit`], saving `db.yaml`. The live
    /// hotkey tag filters follow the change; when they change, settings
    /// keep them and hotkeys refresh. `None` once the failure is on the
    /// banner.
    pub(super) fn commit(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        ops: &[EntityOp],
    ) -> Option<Committed> {
        let DataEditorCtx {
            db,
            library,
            settings,
            hotkey_tag_filters,
            ..
        } = env;
        let before = hotkey_tag_filters.clone();
        let committed = library.commit(
            ops,
            &mut [&mut HotkeyTagFilters(hotkey_tag_filters)],
            |lib| db.save_working_copy(lib),
        );
        let report = match committed {
            Ok(report) => report,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return None;
            }
        };
        self.rebuild_list_cache(CatalogView::new(library.catalog()));
        let mut settings_ok = true;
        if **hotkey_tag_filters != before {
            settings
                .runtime
                .hotkey_tag_filters
                .clone_from(hotkey_tag_filters);
            self.jobs.hotkey_refresh = true;
            settings_ok = self.persist_settings(settings);
        }
        Some(Committed {
            report,
            settings_ok,
        })
    }

    /// Say `ok` on the banner, with any file warning, unless saving
    /// settings already put an error there.
    pub(super) fn say_saved(&mut self, ok: &str, committed: Committed) {
        if !committed.settings_ok {
            return;
        }
        let (msg, is_err) = status_with_fs_warn(ok, committed.report.fs_warn);
        if is_err {
            self.status_banner.set_err(msg);
        } else {
            self.status_banner.set_ok(msg);
        }
    }

    pub(crate) fn on_new(&mut self, env: &mut DataEditorCtx<'_>) {
        self.status_banner.clear();
        self.jobs.save_after_record = false;
        self.prefer_focused_program_for_new(CatalogView::new(env.library.catalog()), env.settings);
        let tab = self.nav.tab;
        let (Some(kind), Some(form)) = (tab.kind(), entity_form(tab)) else {
            let hint = match tab {
                EditorTab::ScreenCap => "use Save to write the preview screenshot",
                _ => "it is read-only — select an item to probe",
            };
            self.status_banner
                .set_err(format!("{} makes nothing new: {hint}.", tab.label()));
            return;
        };
        let owner = match kind {
            EntityKind::Program => None,
            _ => {
                let Some(prog) = self.selected_program_or_err() else {
                    return;
                };
                Some(EntityTarget::Program(prog))
            }
        };
        let program = owner.as_ref().map(EntityTarget::name);
        let new = match form.new_entity(self, env, program) {
            Ok(new) => new,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        let ops = [EntityOp::Create {
            kind,
            owner,
            preferred: new.preferred,
            value: new.value,
        }];
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        if let Some(created) = committed.report.created.first() {
            self.select(created);
        }
        self.load_form(CatalogView::new(env.library.catalog()), env.settings);
        play_ui_add_sound(env.settings);
        let msg = format!("Created {}.", kind.spec().noun);
        match form.after_create(self, env, &msg) {
            Some(recording) => {
                self.jobs.save_after_record = true;
                self.status_banner.set_ok(recording);
            }
            None => self.say_saved(&msg, committed),
        }
    }

    /// Select `target` in the list of its tab.
    fn select(&mut self, target: &EntityTarget) {
        match target {
            EntityTarget::Program(name) => self.nav.selected_program = Some(name.clone()),
            other => self.nav.selected_entity = Some(other.name().to_string()),
        }
    }

    /// Update; a rename onto a name its kind already uses asks Overwrite,
    /// Clear or Cancel first.
    pub(crate) fn on_update(&mut self, env: &mut DataEditorCtx<'_>) {
        if let (Some((_, new_name)), Some(selected)) = (
            self.would_overwrite(env.library.catalog()),
            self.selected_target(),
        ) {
            let mut filters = env.hotkey_tag_filters.clone();
            let holder = HotkeyTagFilters(&mut filters);
            let replace =
                crate::layout::ReplaceConfirm::new(env.library, selected, new_name, &[&holder]);
            self.prompts.confirm.open(PendingConfirm::Replace(replace));
            return;
        }
        self.apply_update(env, None);
    }

    /// The selected entity of the active tab.
    pub(super) fn selected_target(&self) -> Option<EntityTarget> {
        let program = self.nav.selected_program.clone()?;
        match self.nav.tab {
            EditorTab::Programs => Some(EntityTarget::Program(program)),
            tab => Some(EntityTarget::of(
                tab.entity_kind()?,
                program,
                self.nav.selected_entity.clone()?,
            )),
        }
    }

    pub(crate) fn would_overwrite(
        &self,
        catalog: &ProgramCatalog,
    ) -> Option<(&'static str, String)> {
        let form = entity_form(self.nav.tab)?;
        let selected = self.selected_target()?;
        let new = form.draft_name(self, catalog);
        if selected.name() == new {
            return None;
        }
        let taken = selected.renamed(&new);
        let exists = match &taken {
            EntityTarget::Program(name) => catalog.get(name).is_some(),
            EntityTarget::Of {
                kind,
                program,
                name,
            } => catalog.has_entity(*kind, program, name),
            EntityTarget::Macro(_) | EntityTarget::Variant { .. } => false,
        };
        exists.then(|| (taken.kind().spec().title, new))
    }

    /// The ops the form's Update makes on the active tab: a rename when the
    /// name changed (replacing an entity holding the new name as `replace`
    /// says), then the form's fields; with nothing selected, a new entity.
    fn update_ops(
        &mut self,
        form: &dyn EntityForm,
        catalog: &ProgramCatalog,
        new_name: &str,
        replace: Option<Replace>,
        ppp: f32,
    ) -> Result<Vec<EntityOp>, UpdateError> {
        let program = self.nav.selected_program.clone();
        let (kind, owner) = match self.nav.tab {
            EditorTab::Programs => (EntityKind::Program, None),
            tab => (
                tab.kind().ok_or(UpdateError::NoProgram)?,
                Some(EntityTarget::Program(
                    program.clone().ok_or(UpdateError::NoProgram)?,
                )),
            ),
        };
        let selected = self.selected_target();
        let value = form.to_value(
            self,
            &ValueCtx {
                catalog,
                program: program.as_deref(),
                new_name,
                ppp,
            },
        )?;
        let Some(selected) = selected else {
            return Ok(vec![EntityOp::Create {
                kind,
                owner,
                preferred: new_name.to_string(),
                value: Some(value),
            }]);
        };
        let mut ops = Vec::new();
        let target = if selected.name() == new_name {
            selected
        } else {
            ops.push(EntityOp::Rename {
                target: selected.clone(),
                new_name: new_name.to_string(),
                replace,
            });
            selected.renamed(new_name)
        };
        ops.push(EntityOp::Update { target, value });
        Ok(ops)
    }

    pub(crate) fn apply_update(&mut self, env: &mut DataEditorCtx<'_>, replace: Option<Replace>) {
        self.status_banner.clear();
        // The tools (Screen Cap, Match Check) save nothing here.
        let (Some(kind), Some(form)) = (self.nav.tab.kind(), entity_form(self.nav.tab)) else {
            return;
        };
        let new_name = form.draft_name(self, env.library.catalog());
        if let Err(e) = validate_name(kind, &new_name) {
            self.status_banner.set_err(format!("Invalid name: {e}"));
            return;
        }
        let ppp = env.ctx.pixels_per_point();
        let ops = match self.update_ops(form, env.library.catalog(), &new_name, replace, ppp) {
            Ok(ops) => ops,
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                return;
            }
        };
        let prev_process_path = self
            .nav
            .selected_program
            .as_deref()
            .and_then(|p| env.library.catalog().get(p))
            .map(|p| p.process_path.clone())
            .unwrap_or_default();
        let Some(committed) = self.commit(env, &ops) else {
            return;
        };
        let saved = committed
            .report
            .created
            .first()
            .cloned()
            .or_else(|| self.selected_target().map(|t| t.renamed(&new_name)));
        if self.nav.tab == EditorTab::Programs {
            persist_running_program_icon(
                env.library.catalog(),
                env.icons,
                &new_name,
                &prev_process_path,
                &self.drafts.program.process_path,
                &self.drafts.program.window_title,
                None,
            );
        }
        if let Some(saved) = &saved {
            self.select(saved);
        }
        self.load_form(CatalogView::new(env.library.catalog()), env.settings);
        self.say_saved("Saved.", committed);
    }

    /// Carry out a confirm the user accepted in [`super::dialogs::EditorPrompts`].
    pub(super) fn apply_confirm(
        &mut self,
        confirmed: PendingConfirm,
        choice: usize,
        env: &mut DataEditorCtx<'_>,
    ) {
        match confirmed {
            PendingConfirm::Delete { .. } => self.on_delete(env),
            PendingConfirm::Replace(_) => {
                self.apply_update(env, Some(crate::layout::replace_of(choice)));
            }
            PendingConfirm::DeleteVariant { variant } => self.delete_icon_variant(env, &variant),
            PendingConfirm::OverwriteVariant { variant, source } => {
                self.overwrite_icon_variant(env, &variant, &source);
            }
            PendingConfirm::DeleteMaskImage => self.remove_mask_image(env),
        }
    }

    pub(crate) fn on_delete(&mut self, env: &mut DataEditorCtx<'_>) {
        self.status_banner.clear();
        let Some(target) = self.selected_target() else {
            return;
        };
        let Some(committed) = self.commit(
            env,
            &[EntityOp::Delete {
                target: target.clone(),
            }],
        ) else {
            return;
        };
        match target {
            EntityTarget::Program(_) => self.nav.selected_program = None,
            _ => self.nav.selected_entity = None,
        }
        if let Some(form) = entity_form(self.nav.tab) {
            form.reset(self);
        }
        play_ui_delete_sound(env.settings);
        self.say_saved("Deleted.", committed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_editor::form_fields::FormDrafts;
    use crate::data_editor::nav::EditorNav;
    use sqyre_domain::Macro;
    use sqyre_domain::ProgramEntityKind;
    use sqyre_domain::ScalarValue;
    use sqyre_persist::OverlayButtonConfig;
    use sqyre_persist::{Database, Library};
    use sqyre_persist::{ProgramCatalog, ProgramItem, ProgramMask, ProgramPoint};

    fn catalog_with_program() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.apply(&[sqyre_persist::EntityOp::create_program("Game")])
            .unwrap();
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
        cat.apply(&[sqyre_persist::EntityOp::create_program("Other")])
            .unwrap();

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
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )])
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
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                ProgramPoint {
                    name: name.into(),
                    ..ProgramPoint::default()
                },
            )])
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
        let mut settings = UserSettings::default();
        with_env(&mut cat, &mut settings, |env| {
            e.apply_update(env, Some(Replace::Overwrite));
        });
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
        let mut settings = UserSettings::default();
        let mut update = |e: &mut DataEditor, cat: &mut ProgramCatalog| {
            with_env(cat, &mut settings, |env| {
                e.apply_update(env, None);
            });
        };
        update(&mut e, &mut cat);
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
        update(&mut e, &mut cat);
        assert!(e.status_banner.status_error, "the failure is reported");
        assert_eq!(e.nav.selected_entity.as_deref(), Some("Missing"));
        assert!(!cat.get("Game").unwrap().masks.contains_key("Other"));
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            OverlayButtonConfig::new("Farm", ""),
        )])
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                ..ProgramPoint::default()
            },
        )])
        .unwrap();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.point = "Game~Spawn".into();
        cat.apply(&[sqyre_persist::EntityOp::create_in("Game", btn)])
            .unwrap();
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
        let e = editor(
            EditorTab::Entity(ProgramEntityKind::Point),
            "Game",
            "Spawn",
            "Spawn",
        );
        let lib = Library::new(vec![farm], Default::default(), cat);
        let lines = e.delete_ref_lines(&lib, &[]);
        assert_eq!(lines.len(), 2, "{lines:?}");
        for holder in ["overlay button “Farm” in Game", "macro “Farm”"] {
            assert!(lines.iter().any(|l| l.starts_with(holder)), "{lines:?}");
        }
        assert_eq!(
            lib.catalog().overlay_button("Game~Farm").unwrap().point,
            "Game~Spawn",
            "the preview changes nothing"
        );
    }

    #[test]
    fn on_delete_point_clears_overlay_refs_and_selection() {
        let mut cat = catalog_with_program();
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                ..ProgramPoint::default()
            },
        )])
        .unwrap();
        let mut settings = UserSettings::default();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.point = "Game~Spawn".into();
        cat.apply(&[sqyre_persist::EntityOp::create_in("Game", btn)])
            .unwrap();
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
            e.on_delete(env);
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )])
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
                0,
                env,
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

    /// An item's first variant is Original; a later one takes its name, a
    /// taken name asks to overwrite, and a rename moves the file and the
    /// Image Search targets that name it.
    #[test]
    fn variants_are_added_and_renamed_through_the_library() {
        let icons = tempfile::tempdir().unwrap();
        let mut cat = catalog_with_program();
        cat.set_images_root(Some(icons.path().to_path_buf()));
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        let src = icons.path().join("src.jpg");
        image::RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3]))
            .save(&src)
            .unwrap();
        let mut macros = [Macro::new("Farm", 0, vec![])];
        macros[0].root = sqyre_domain::root_loop(vec![sqyre_domain::Action::new(
            sqyre_domain::ActionKind::ImageSearch(Box::new(sqyre_domain::ImageSearchData {
                targets: vec!["Game~Potion~Shiny".into()],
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
        let path = |cat: &ProgramCatalog, v: &str| {
            crate::icons::variants::variant_path(CatalogView::new(cat), "Game", "Potion", v)
                .unwrap()
        };
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| {
            e.add_picked_variant(env, src.clone());
            assert!(path(env.library.catalog(), "Original").is_file());
            e.add_icon_variant(env, "Shiny", &src);
            assert!(path(env.library.catalog(), "Shiny").is_file());
            e.add_icon_variant(env, "Shiny", &src);
            assert!(matches!(
                e.prompts.confirm.subject(),
                Some(PendingConfirm::OverwriteVariant { .. })
            ));
            e.rename_icon_variant(env, "Shiny", "Glow");
            assert!(!path(env.library.catalog(), "Shiny").exists());
            assert!(path(env.library.catalog(), "Glow").is_file());
        });
        let mut targets = Vec::new();
        macros[0].root.walk(&mut |a| {
            if let sqyre_domain::ActionKind::ImageSearch(d) = &a.kind {
                targets.clone_from(&d.targets);
            }
        });
        assert_eq!(targets, ["Game~Potion~Glow"]);
        assert!(
            !e.status_banner.status_error,
            "{:?}",
            e.status_banner.status
        );
    }

    /// A mask's image is uploaded from a picked file and removed from its
    /// confirm, each as one change.
    #[test]
    fn a_mask_image_is_uploaded_and_removed_through_the_library() {
        let icons = tempfile::tempdir().unwrap();
        let mut cat = catalog_with_program();
        cat.set_images_root(Some(icons.path().to_path_buf()));
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramMask {
                name: "Ring".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        let src = icons.path().join("src.jpg");
        image::RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3]))
            .save(&src)
            .unwrap();
        let file = cat.mask_image_path("Game", "Ring");
        let mut settings = UserSettings::default();
        let mut e = editor(
            EditorTab::Entity(ProgramEntityKind::Mask),
            "Game",
            "Ring",
            "Ring",
        );
        with_env(&mut cat, &mut settings, |env| {
            e.upload_mask_image(env, src.clone());
            assert!(image::open(&file).is_ok(), "the upload is a PNG");
            e.apply_confirm(PendingConfirm::DeleteMaskImage, 0, env);
        });
        assert!(!file.exists());
        assert!(
            !e.status_banner.status_error,
            "{:?}",
            e.status_banner.status
        );
    }

    /// Update onto a taken item name asks Overwrite, Clear or Cancel; the
    /// prompt lists both Image Search targets Clear clears and marks the
    /// one Overwrite clears too (the variant Elixir lacks).
    #[test]
    fn update_onto_a_taken_name_marks_what_overwrite_clears() {
        let icons = tempfile::tempdir().unwrap();
        let mut cat = catalog_with_program();
        cat.set_images_root(Some(icons.path().to_path_buf()));
        for (item, variants) in [
            ("Potion", &["Original", "Shiny"][..]),
            ("Elixir", &["Original"]),
        ] {
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                "Game",
                sqyre_persist::ProgramItem {
                    name: item.into(),
                    ..Default::default()
                },
            )])
            .unwrap();
            for v in variants {
                let path =
                    crate::icons::variants::variant_path(CatalogView::new(&cat), "Game", item, v)
                        .unwrap();
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, b"png").unwrap();
            }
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
            "Elixir",
            "Potion",
        );
        with_env_macros(&mut cat, &mut settings, &mut macros, |env| e.on_update(env));
        let Some(PendingConfirm::Replace(replace)) = e.prompts.confirm.subject() else {
            panic!("the replace prompt opens");
        };
        let marked = replace
            .lines()
            .iter()
            .filter(|l| l.ends_with(crate::layout::replace_confirm::OVERWRITE_CLEARS))
            .count();
        assert_eq!(
            (replace.lines().len(), marked),
            (2, 1),
            "{:?}",
            replace.lines()
        );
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )])
        .unwrap();
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramAtlas {
                name: "inv".into(),
                ..Default::default()
            },
        )])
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
        cat.apply(&[sqyre_persist::EntityOp::create_in(
            "Game",
            sqyre_persist::ProgramSearchArea {
                name: "zone".into(),
                ..Default::default()
            },
        )])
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
