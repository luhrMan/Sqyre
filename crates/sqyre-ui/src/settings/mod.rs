//! User Settings window.

use crate::help::chrome as ht;
use crate::host::file_pick::PickPurpose;
use crate::text::Query;
use crate::widgets::status_banner::StatusBanner;
use egui;
use sqyre_persist::{PanicKey, DEFAULT_PANIC_KEY};

use sqyre_persist::{
    backups_dir, create_backup, import_backup, list_backups, open_sqyre_dir, prune_backups,
};
use sqyre_persist::{
    move_dir, set_sqyre_dir_override, sqyre_dir, Database, HotkeyWhileRunning, ImportMode, Library,
    UiFontFamily, UserSettings, DEFAULT_UI_FONT_SIZE, DEFAULT_UI_SCALE,
};

use sqyre_persist::{DEFAULT_BACKUP_INTERVAL_HOURS, DEFAULT_BACKUP_MAX_KEEP};
use std::path::PathBuf;
use std::sync::Arc;

mod appearance;
mod common;
mod data;
mod general;
mod macros;
mod permissions;
mod rows;
mod services;
mod sound;

mod updates;

use common::*;
#[cfg(test)]
pub(crate) use services::NoUpdater;
pub use services::{PermissionsSection, SettingsFeatures, SettingsServices, UpdatePhase, Updater};

fn settings_window_id() -> egui::Id {
    egui::Id::new("User Settings")
}

/// Borrowed workspace data the Settings window edits (backups, restores,
/// data-dir moves, overlay buttons).
pub struct SettingsData<'a> {
    pub db: &'a mut Database,
    pub library: &'a mut sqyre_persist::Library,
}

#[derive(Debug, Clone)]
enum PendingConfirm {
    /// Move current data to `new_dir` (Yes) or start fresh (No).
    MoveData { old_dir: PathBuf, new_dir: PathBuf },
    /// Replace live data with the contents of a backup archive.
    RestoreBackup { path: PathBuf },
}

/// Every section in nav order.
const SECTIONS: &[&SettingSection] = &[
    &general::GENERAL_SECTION,
    &macros::MACROS_SECTION,
    &sound::SOUND_SECTION,
    &permissions::PERMISSIONS_SECTION,
    &data::DATA_SECTION,
    &updates::UPDATES_SECTION,
    &appearance::APPEARANCE_SECTION,
];

/// The Permissions section warns in the nav while a permission is missing.
fn is_permissions(section: &SettingSection) -> bool {
    section.label == permissions::PERMISSIONS_SECTION.label
}

#[derive(Default)]
pub struct SettingsUi {
    settings: UserSettings,
    dirty: bool,
    ui_scale_apply_pending: bool,
    /// Index into [`SECTIONS`].
    active_section: usize,
    /// Filter query for the settings list (case-insensitive fuzzy match).
    search: String,
    pub status_banner: StatusBanner,
    confirm: crate::layout::ConfirmState<PendingConfirm>,
    /// Set when the data directory changed and the shell should reload from disk.
    pub reload_requested: bool,
    /// Set when the user asks to restart after applying an update.
    pub restart_requested: bool,
    /// Single-key capture for the panic/stop key (global hotkeys are native-only).
    panic_record: crate::record::chord::ChordRecordUi,
    /// Features / sections this frame can show (refreshed each paint).
    avail: Avail,
    /// The left top-bar search field has focus (section keys follow it).
    search_focused: bool,
}

/// What the current build and shell offer the Settings page.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Avail {
    features: SettingsFeatures,
    /// The shell supplied a Permissions section.
    permissions: bool,
}

impl SettingsUi {
    pub fn from_settings(settings: UserSettings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    pub fn open_section_for_tests(&mut self, label: &str) -> bool {
        let Some(index) = SECTIONS.iter().position(|section| section.label == label) else {
            return false;
        };
        self.active_section = index;
        self.search.clear();
        true
    }

    /// Seed the move-data confirm without a folder picker (docs / kittest).
    pub fn seed_move_data_confirm_for_tests(&mut self, old_dir: PathBuf, new_dir: PathBuf) {
        self.confirm
            .open(PendingConfirm::MoveData { old_dir, new_dir });
    }

    /// Seed the restore-backup confirm without a file picker (docs / kittest).
    pub fn seed_restore_backup_confirm_for_tests(&mut self, path: PathBuf) {
        self.confirm.open(PendingConfirm::RestoreBackup { path });
    }

    /// Whether a settings confirm is waiting for Yes/No or Overwrite/Merge.
    pub fn test_settings_confirm_pending(&self) -> bool {
        self.confirm.is_open()
    }

    /// Settings status line, if one is showing (docs / kittest).
    pub fn test_settings_status(&self) -> Option<&str> {
        self.status_banner.status.as_deref()
    }

    pub fn settings(&self) -> &UserSettings {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut UserSettings {
        &mut self.settings
    }

    /// Clamp and save. Callers with a surface report the error there; others
    /// use [`Self::save_or_warn`].
    pub fn save_settings(&mut self) -> Result<(), SaveSettingsError> {
        self.settings.clamp();
        self.settings
            .save_default()
            .map_err(SaveSettingsError::from)
    }

    /// [`Self::save_settings`] from a background path with no surface to
    /// report on: a failure goes to the host log as "save {what}: …".
    pub fn save_or_warn(&mut self, what: &str) {
        if let Err(e) = self.save_settings() {
            crate::host::log::warn(format_args!("save {what}: {e}"));
        }
    }

    /// Apply appearance prefs ([`crate::theme::apply_appearance`]) and, through
    /// the host, the runtime toggles that live in the same settings pass.
    pub fn apply_appearance(ctx: &egui::Context, settings: &UserSettings) {
        crate::host::get().apply_runtime_settings(settings);
        crate::theme::apply_appearance(ctx, &settings.ui);
    }

    /// Browser-style Ctrl+`+`/`=`/`-`/`0`: edits and persists `ui_scale`
    /// (egui's own `zoom_with_keyboard` is off — it would bypass the setting).
    /// `persist` (not `mark_dirty`) so the change lands even with the
    /// Settings window closed.
    pub fn handle_zoom_keys(&mut self, ctx: &egui::Context) {
        use egui::gui_zoom::kb_shortcuts;
        let mut scale = self.settings.ui.ui_scale;
        if !ctx.input_mut(|i| {
            if i.consume_shortcut(&kb_shortcuts::ZOOM_RESET) {
                scale = DEFAULT_UI_SCALE;
            } else {
                let up = i.consume_shortcut(&kb_shortcuts::ZOOM_IN)
                    || i.consume_shortcut(&kb_shortcuts::ZOOM_IN_SECONDARY);
                let down = i.consume_shortcut(&kb_shortcuts::ZOOM_OUT);
                match (up, down) {
                    (true, false) => scale += 0.1,
                    (false, true) => scale -= 0.1,
                    _ => return false,
                }
            }
            true
        }) {
            return;
        }
        let scale = sqyre_persist::bounds::UI_SCALE.clamp((scale * 10.0).round() / 10.0);
        if scale == self.settings.ui.ui_scale {
            return;
        }
        self.settings.ui.ui_scale = scale;
        self.persist();
        Self::apply_appearance(ctx, &self.settings);
    }

    pub fn persist(&mut self) {
        if save_to_banner(&mut self.settings, &mut self.status_banner, "settings") {
            self.dirty = false;
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Another page is showing: drop the open confirm and panic-key recorder.
    pub fn close_page_popups(&mut self, macro_hotkeys: &sqyre_hotkeys::MacroHotkeyBridge) {
        self.confirm.close();
        self.panic_record.cancel(macro_hotkeys);
    }

    /// Floating confirms / panic-key recorder / dirty persist (shell hosts the body).
    /// Runs on every page: a restore-backup confirm can start from the macro page.
    pub fn show_modals(
        &mut self,
        ctx: &egui::Context,
        data: &mut SettingsData<'_>,
        macro_hotkeys: &sqyre_hotkeys::MacroHotkeyBridge,
    ) {
        self.draw_confirm(ctx, data);
        if let Some(key) = self
            .panic_record
            .show(ctx, macro_hotkeys)
            .and_then(|(chord, _)| chord.into_iter().next())
        {
            self.settings.runtime.panic_key = Some(PanicKey::Key(key));
            self.mark_dirty();
        }
        if self.dirty {
            self.persist();
            if !self.ui_scale_apply_pending {
                Self::apply_appearance(ctx, &self.settings);
            }
        }
    }

    /// Indexes of the sections the current search shows.
    fn visible_sections(&self) -> Vec<usize> {
        let q = Query::new(&self.search);
        (0..SECTIONS.len())
            .filter(|&i| SECTIONS[i].visible(q, self.avail))
            .collect()
    }

    /// Move to the first matching section when the search hides the active one.
    /// Returns the visible sections.
    fn retarget_active(&mut self) -> Vec<usize> {
        let visible = self.visible_sections();
        if let Some(&first) = visible.first() {
            if !visible.contains(&self.active_section) {
                self.active_section = first;
            }
        }
        visible
    }

    fn refresh_avail(&mut self, has_permissions: bool) {
        self.avail = Avail {
            features: crate::host::get().settings_features(),
            permissions: has_permissions,
        };
    }

    /// Shell left top bar: the settings search field. [`Self::paint_nav`]
    /// moves to the first matching section when the query hides the active one.
    pub fn paint_search(&mut self, ui: &mut egui::Ui) {
        let out = crate::widgets::search_row(
            ui,
            &mut self.search,
            crate::widgets::SearchFieldOpts {
                hint: "Search settings…",
                focus_id: Some(settings_window_id()),
                clearable: true,
                stable_id: Some(settings_window_id().with("search")),
                ..Default::default()
            },
            None,
        );
        self.search_focused = out.response.has_focus();
    }

    /// Shell left: section list for the current search filter. `permissions`
    /// is the shell's Permissions section, if this build has one.
    pub fn paint_nav(&mut self, ui: &mut egui::Ui, permissions: Option<&dyn PermissionsSection>) {
        self.refresh_avail(permissions.is_some());
        let search = self.search.clone();
        let q = Query::new(&search);
        self.retarget_active();
        let permissions_missing = permissions.is_some_and(|p| p.has_missing());
        let rows: Vec<_> = SECTIONS
            .iter()
            .enumerate()
            .filter(|(_, s)| (s.avail)(self.avail))
            .map(|(index, section)| {
                let warn = permissions_missing && is_permissions(section);
                let row = crate::layout::ListRow::new(index, section.label)
                    .icon(egui_phosphor::regular::CIRCLE)
                    .matched(section.visible(q, self.avail))
                    .badge(warn.then_some(crate::widgets::Severity::Warn));
                if warn {
                    row.hover("A permission is missing.")
                } else {
                    row
                }
            })
            .collect();
        let keys = self.search_focused
            || (crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
                && !crate::layout::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id()));
        crate::layout::section_nav(
            ui,
            egui::Id::new("settings_sections"),
            "settings",
            &rows,
            &mut self.active_section,
            q,
            keys,
        );
    }

    /// Paint `section`'s groups for `q`: each group with a showing row gets
    /// its sub-header and its painter. Any changed value marks Settings dirty.
    fn draw_section<'q>(
        &mut self,
        section: &SettingSection,
        ui: &mut egui::Ui,
        q: Query<'q>,
        data: &mut SettingsData<'_>,
        services: SettingsServices<'_>,
    ) -> SettingsRows<'q> {
        let SettingsServices {
            updater,
            macro_hotkeys,
            mut permissions,
        } = services;
        let mut rows = SettingsRows::new(q, section, self.avail.features);
        for group in section.groups {
            if !rows.enter_group(group) {
                continue;
            }
            if !group.title.is_empty() {
                crate::layout::Section::sub(group.title).header(ui);
            }
            let mut cx = SectionCx {
                ui,
                rows: &mut rows,
                db: data.db,
                library: data.library,
                updater: &mut *updater,
                macro_hotkeys,
                permissions: permissions
                    .as_mut()
                    .map(|p| &mut **p as &mut dyn PermissionsSection),
            };
            (group.paint)(self, &mut cx);
        }
        if rows.is_dirty() {
            self.mark_dirty();
        }
        rows
    }

    /// Shell middle: active section body. Esc clears the search, then leaves.
    pub fn paint_body(
        &mut self,
        ui: &mut egui::Ui,
        data: &mut SettingsData<'_>,
        services: SettingsServices<'_>,
    ) -> crate::layout::PageExit {
        self.refresh_avail(services.permissions.is_some());
        // Esc: clear search first, then close (shell returns to Main).
        let exit = if crate::widgets::escape_clears(ui, &mut self.search) {
            crate::layout::PageExit::Back
        } else {
            crate::layout::PageExit::Stay
        };

        let search = self.search.clone();
        let q = Query::new(&search);
        let visible_sections = self.retarget_active();

        crate::layout::page_body(ui, "user_settings_content", |ui| {
            if visible_sections.is_empty() {
                crate::widgets::list_vacancy(ui, q, 0, "settings");
                return;
            }
            let section = SECTIONS[self.active_section];
            crate::layout::Section::new(section.label).header(ui);
            self.draw_section(section, ui, q, data, services);
        });
        exit
    }
}

#[cfg(test)]
mod tests {
    use super::appearance::*;
    use super::data::*;
    use super::general::*;
    use super::macros::*;
    use super::sound::*;
    use super::*;
    use egui_kittest::kittest::Queryable;
    use sqyre_persist::Database;

    fn all_avail() -> Avail {
        Avail {
            features: SettingsFeatures::all(),
            permissions: true,
        }
    }

    /// `row` of `section` shows for query `q` with every feature on.
    fn row_shows(q: &str, section: &SettingSection, row: &rows::SettingRow) -> bool {
        SettingsRows::new(Query::new(q), section, SettingsFeatures::all()).visible(row)
    }

    #[test]
    fn empty_query_shows_every_section() {
        for section in SECTIONS {
            assert!(
                section.visible(Query::default(), all_avail()),
                "{}",
                section.label
            );
        }
    }

    #[test]
    fn apply_appearance_keeps_egui_spacing() {
        let ctx = egui::Context::default();
        let settings = UserSettings::default();
        let before = ctx.global_style().as_ref().spacing.item_spacing;
        SettingsUi::apply_appearance(&ctx, &settings);
        let after = ctx.global_style().as_ref().spacing.item_spacing;
        assert_eq!(before, after);
    }

    #[test]
    fn resolve_sqyre_dir_accepts_dot_sqyre_or_parent() {
        let direct = PathBuf::from("/home/me/.sqyre");
        assert_eq!(resolve_sqyre_dir_from_pick(direct.clone()), direct);
        assert_eq!(
            resolve_sqyre_dir_from_pick(PathBuf::from("/home/me")),
            PathBuf::from("/home/me/.sqyre")
        );
    }

    #[test]
    fn volume_matches_sound_not_general() {
        assert!(SOUND_SECTION.visible(Query::new("volume"), all_avail()));
        assert!(!GENERAL_SECTION.visible(Query::new("volume"), all_avail()));
        assert!(row_shows("volume", &SOUND_SECTION, &SETTING_SOUND_VOLUME));
        assert!(!row_shows("volume", &SOUND_SECTION, &SETTING_FINISH_SOUND));
    }

    #[test]
    fn detection_matches_appearance_color_row() {
        assert!(APPEARANCE_SECTION.visible(Query::new("detection"), all_avail()));
        assert!(action_color_label_matches(
            Query::new("detection"),
            "Detection"
        ));
        assert!(!row_shows(
            "detection",
            &APPEARANCE_SECTION,
            &SETTING_FONT_SIZE
        ));
    }

    #[test]
    fn borderless_matches_os_title_bar_setting() {
        assert!(APPEARANCE_SECTION.visible(Query::new("borderless"), all_avail()));
        for q in ["borderless", "title bar"] {
            assert!(row_shows(
                q,
                &APPEARANCE_SECTION,
                &SETTING_WINDOW_DECORATIONS
            ));
        }
    }

    #[test]
    fn a_row_is_found_by_its_label() {
        assert_eq!(SETTING_WHILE_BUDGET.label, "Stop endless loops after:");
        assert!(row_shows(
            "endless loops",
            &MACROS_SECTION,
            &SETTING_WHILE_BUDGET
        ));
    }

    #[test]
    fn section_title_reveals_all_settings_in_section() {
        assert!(row_shows("general", &GENERAL_SECTION, &SETTING_LOG_META));
        assert!(row_shows("macros", &MACROS_SECTION, &SETTING_WHILE_BUDGET));
    }

    #[test]
    fn image_search_matches_macros_not_general() {
        assert!(MACROS_SECTION.visible(Query::new("image search"), all_avail()));
        assert!(!GENERAL_SECTION.visible(Query::new("image search"), all_avail()));
    }

    /// A row the build cannot show does not pull its section into search.
    #[test]
    fn gated_row_does_not_match_without_its_feature() {
        let none = Avail {
            features: SettingsFeatures::default(),
            permissions: true,
        };
        assert!(GENERAL_SECTION.visible(Query::new("autostart"), all_avail()));
        assert!(!GENERAL_SECTION.visible(Query::new("autostart"), none));
        assert!(!MACROS_SECTION.visible(Query::new("mouse position"), none));
    }

    /// The backups folder is its own row: searching for it shows it.
    #[test]
    fn backup_folder_search_shows_backup_folder_row() {
        assert!(DATA_SECTION.visible(Query::new("destination"), all_avail()));
        assert!(row_shows("destination", &DATA_SECTION, &SETTING_BACKUP_DIR));
        assert!(!row_shows("destination", &DATA_SECTION, &DATA_BACKUP));
    }

    struct NoPermissions;

    #[test]
    fn reloading_the_data_folder_replaces_the_whole_library() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();
            let mut db = Database::default();
            let mut stale = std::collections::BTreeMap::new();
            stale.insert(
                "Gone".to_string(),
                sqyre_persist::BrokenEntry {
                    key: serde_yaml::Value::String("Gone".into()),
                    yaml: serde_yaml::Value::Null,
                    error: "old".into(),
                },
            );
            let mut library = sqyre_persist::Library::new(
                vec![sqyre_domain::Macro::new("Old", 0, Vec::new())],
                stale,
                Default::default(),
            );
            let mut ui = SettingsUi::default();
            ui.reload_data_from_disk(&mut db, &mut library, "reload", "ok");
            assert!(library.macros().is_empty(), "macros come from disk");
            assert!(library.broken().is_empty(), "broken entries come from disk");
        });
    }

    /// Owned stand-ins for everything the Settings page borrows.
    struct Fixture {
        db: Database,
        library: sqyre_persist::Library,
        updater: NoUpdater,
        macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
        permissions: Option<NoPermissions>,
    }

    impl Fixture {
        fn new(permissions: bool) -> Self {
            Self {
                db: Database::default(),
                library: sqyre_persist::Library::default(),
                updater: NoUpdater,
                macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge::new(),
                permissions: permissions.then_some(NoPermissions),
            }
        }

        /// Search + sections in a narrow left column, then the body — the
        /// shell's layout for the page.
        fn paint_page(&mut self, ui: &mut egui::Ui, settings: &mut SettingsUi) {
            ui.horizontal(|ui| {
                ui.set_width(160.0);
                ui.vertical(|ui| {
                    settings.paint_search(ui);
                    settings.paint_nav(ui, None);
                });
            });
            let (mut data, services) = self.parts();
            let _ = settings.paint_body(ui, &mut data, services);
        }

        /// The borrowed data and services, as the shell passes them.
        fn parts(&mut self) -> (SettingsData<'_>, SettingsServices<'_>) {
            (
                SettingsData {
                    db: &mut self.db,
                    library: &mut self.library,
                },
                SettingsServices {
                    updater: &mut self.updater,
                    macro_hotkeys: &self.macro_hotkeys,
                    permissions: self
                        .permissions
                        .as_mut()
                        .map(|p| p as &mut dyn PermissionsSection),
                },
            )
        }
    }

    impl PermissionsSection for NoPermissions {
        fn paint(&mut self, _ui: &mut egui::Ui, _ctx: &egui::Context) {}

        fn has_missing(&self) -> bool {
            false
        }
    }

    /// Every row a section declares for search is one its body paints, and
    /// the body paints no undeclared row (each feature set this build knows).
    #[test]
    fn every_declared_row_is_painted() {
        let flatpak = SettingsFeatures {
            flatpak: true,
            ..SettingsFeatures::all()
        };
        for features in [
            SettingsFeatures::all(),
            SettingsFeatures::default(),
            flatpak,
        ] {
            for section in SECTIONS {
                let mut settings = SettingsUi {
                    avail: Avail {
                        features,
                        permissions: true,
                    },
                    ..SettingsUi::default()
                };
                let mut shown = Vec::new();
                let mut fixture = Fixture::new(true);
                crate::widgets::test_util::paint(
                    &egui::Context::default(),
                    egui::RawInput::default(),
                    |ui| {
                        let (mut data, services) = fixture.parts();
                        shown = settings
                            .draw_section(section, ui, Query::default(), &mut data, services)
                            .shown;
                    },
                );
                for row in section.rows().filter(|r| (r.gate)(features)) {
                    assert!(
                        shown.contains(&row.keywords),
                        "{} declares {:?} but never paints it ({features:?})",
                        section.label,
                        row.keywords
                    );
                }
                for painted in &shown {
                    assert!(
                        section.rows().any(|r| r.keywords == *painted),
                        "{} paints undeclared row {painted:?}",
                        section.label
                    );
                }
            }
        }
    }

    fn search_field<'a>(
        harness: &'a egui_kittest::Harness<'_, SettingsUi>,
    ) -> egui_kittest::Node<'a> {
        harness.get_by_role(egui::accesskit::Role::TextInput)
    }

    /// The Clear button is inserted ahead of the field when the query crosses
    /// empty. That must not move the field's id, or the first typed or deleted
    /// character drops focus.
    #[test]
    fn search_keeps_focus_when_query_crosses_empty() {
        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(900.0, 700.0),
            {
                let mut fixture = Fixture::new(false);
                move |ui: &mut egui::Ui, settings: &mut SettingsUi| fixture.paint_page(ui, settings)
            },
            SettingsUi::default(),
        );
        harness.run();
        assert!(
            search_field(&harness).is_focused(),
            "search focuses when Settings opens"
        );

        search_field(&harness).type_text("q");
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some("q"));
        assert!(
            field.is_focused(),
            "typing the first character should keep the search field focused"
        );
        assert!(harness.query_by_label("Clear search").is_some());

        search_field(&harness).type_text("z");
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some("qz"));
        assert!(field.is_focused());

        crate::widgets::test_util::press_key(&mut harness, egui::Key::Backspace);
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some("q"));
        assert!(field.is_focused());

        crate::widgets::test_util::press_key(&mut harness, egui::Key::Backspace);
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some(""));
        assert!(
            field.is_focused(),
            "deleting back to an empty query should keep the search field focused"
        );
        assert!(harness.query_by_label("Clear search").is_none());

        search_field(&harness).type_text("a");
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some("a"));
        assert!(field.is_focused());
    }

    /// The Macros page with `panic_key` set, searched down to the panic key row.
    fn panic_key_page(panic_key: Option<PanicKey>) -> egui_kittest::Harness<'static, SettingsUi> {
        let mut settings = SettingsUi {
            search: "panic".into(),
            active_section: SECTIONS
                .iter()
                .position(|s| s.label == MACROS_SECTION.label)
                .unwrap(),
            ..SettingsUi::default()
        };
        settings.settings.runtime.panic_key = panic_key;
        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(900.0, 700.0),
            {
                let mut fixture = Fixture::new(false);
                move |ui: &mut egui::Ui, settings: &mut SettingsUi| fixture.paint_page(ui, settings)
            },
            settings,
        );
        harness.run();
        harness
    }

    /// An unknown name in settings.yaml shows an error on the panic key row,
    /// and leaves the stored text untouched until the user acts.
    #[test]
    fn unknown_panic_key_shows_an_error_on_its_row() {
        let harness = panic_key_page(Some(PanicKey::Unknown("xyz".into())));
        assert!(harness
            .query_by_label("Unknown key \"xyz\": record a key or turn it off")
            .is_some());
        assert_eq!(
            harness.state().settings.runtime.panic_key,
            Some(PanicKey::Unknown("xyz".into()))
        );
    }

    /// A recognised key and an unset key show no error.
    #[test]
    fn known_or_unset_panic_key_shows_no_error() {
        for panic_key in [Some(PanicKey::Key(sqyre_domain::Key::F12)), None] {
            let harness = panic_key_page(panic_key);
            assert!(harness.query_by_label_contains("Unknown key").is_none());
        }
    }

    /// A query that hides the active section moves the nav to the first match.
    #[test]
    fn search_hiding_the_active_section_moves_to_the_first_match() {
        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(300.0, 500.0),
            |ui, settings: &mut SettingsUi| {
                settings.paint_search(ui);
                settings.paint_nav(ui, None);
            },
            SettingsUi::default(),
        );
        harness.run();
        assert_eq!(SECTIONS[harness.state().active_section].label, "General");
        harness.state_mut().search = "volume".into();
        harness.run();
        assert_eq!(SECTIONS[harness.state().active_section].label, "Sound");
    }

    /// "advanced" names every Advanced knob and no ordinary row.
    #[test]
    fn advanced_query_finds_advanced_knobs_only() {
        assert!(row_shows(
            "advanced",
            &MACROS_SECTION,
            &SETTING_CLICK_FLASH_MS
        ));
        assert!(row_shows(
            "advanced",
            &MACROS_SECTION,
            &SETTING_RECORD_THRESHOLDS
        ));
        assert!(!row_shows(
            "advanced",
            &MACROS_SECTION,
            &SETTING_HIGHLIGHT_ACTION
        ));
        assert!(!row_shows(
            "advanced",
            &MACROS_SECTION,
            &SETTING_LOG_IMAGE_EDGE
        ));
        assert!(!GENERAL_SECTION.visible(Query::new("advanced"), all_avail()));
    }

    #[test]
    fn subsection_title_reveals_its_settings() {
        let mut rows = SettingsRows::new(
            Query::new("playback"),
            &MACROS_SECTION,
            SettingsFeatures::all(),
        );
        assert!(rows.enter_group(&SUBSECTION_PLAYBACK));
        assert!(rows.visible(&SETTING_RUN_MACRO_DEPTH));
        assert!(!rows.enter_group(&SUBSECTION_IMAGE_SEARCH));
        assert!(!rows.visible(&SETTING_VARIANT_EXIT_EARLY));
    }
}

/// Clamp and save `settings` from an interactive surface; a failure shows on
/// `banner` as "Failed to save {what}: …". True when saved.
pub(crate) fn save_to_banner(
    settings: &mut UserSettings,
    banner: &mut StatusBanner,
    what: &str,
) -> bool {
    settings.clamp();
    match settings.save_default() {
        Ok(()) => true,
        Err(e) => {
            banner.set_err(format!(
                "Failed to save {what}: {}",
                crate::widgets::status_banner::user_error_detail(&e)
            ));
            false
        }
    }
}

/// `sqyre-persist` failed saving user settings.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct SaveSettingsError(#[from] sqyre_persist::PersistError);
