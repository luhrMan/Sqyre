//! User Settings window.

use crate::file_pick::PickPurpose;
use crate::help::chrome as ht;
use crate::widgets::status_banner::StatusBanner;
use egui;
use sqyre_domain::Macro;

use sqyre_persist::{
    backups_dir, create_backup, import_backup, list_backups, open_sqyre_dir, prune_backups,
};
use sqyre_persist::{
    move_dir, set_sqyre_dir_override, sqyre_dir, Database, HotkeyWhileRunning, ImportMode,
    ProgramCatalog, UiFontFamily, UserSettings, DEFAULT_UI_FONT_SIZE, DEFAULT_UI_SCALE,
    MAX_UI_SCALE, MIN_UI_SCALE,
};

use sqyre_persist::{
    DEFAULT_BACKUP_INTERVAL_HOURS, DEFAULT_BACKUP_MAX_KEEP, MAX_BACKUP_INTERVAL_HOURS,
    MAX_BACKUP_MAX_KEEP, MIN_BACKUP_INTERVAL_HOURS, MIN_BACKUP_MAX_KEEP,
};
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
    pub macros: &'a mut Vec<Macro>,
    pub catalog: &'a mut ProgramCatalog,
}

#[derive(Debug, Clone)]
enum PendingConfirm {
    /// Move current data to `new_dir` (Yes) or start fresh (No).
    MoveData { old_dir: PathBuf, new_dir: PathBuf },
    /// Replace live data with the contents of a backup archive.
    RestoreBackup { path: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum SettingsSection {
    #[default]
    General,
    Macros,
    Sound,
    Permissions,
    Data,

    Updates,
    Appearance,
}

impl SettingsSection {
    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Macros => "Macros",
            Self::Sound => "Sound",
            Self::Permissions => "Permissions",
            Self::Data => "Data",

            Self::Updates => "Updates",
            Self::Appearance => "Appearance",
        }
    }

    /// This section's rows and keywords.
    fn spec(self) -> &'static SettingSection {
        match self {
            Self::General => &GENERAL_SECTION,
            Self::Macros => &MACROS_SECTION,
            Self::Sound => &SOUND_SECTION,
            Self::Permissions => &PERMISSIONS_SECTION,
            Self::Data => &DATA_SECTION,
            Self::Updates => &UPDATES_SECTION,
            Self::Appearance => &APPEARANCE_SECTION,
        }
    }

    fn visible(self, q: &str, avail: Avail) -> bool {
        match self {
            Self::Permissions if !avail.permissions => false,
            Self::Appearance => {
                self.spec().matches(q, avail.features)
                    || sqyre_domain::ACTION_COLOR_CATEGORIES
                        .iter()
                        .any(|&(_, label)| action_color_label_matches(q, label))
            }
            _ => self.spec().matches(q, avail.features),
        }
    }

    fn is_permissions(self) -> bool {
        self == Self::Permissions
    }

    fn all() -> impl Iterator<Item = Self> {
        [
            Self::General,
            Self::Macros,
            Self::Sound,
            Self::Permissions,
            Self::Data,
            Self::Updates,
            Self::Appearance,
        ]
        .into_iter()
    }
}

#[derive(Default)]
pub struct SettingsUi {
    pub open: bool,
    settings: UserSettings,
    dirty: bool,
    ui_scale_apply_pending: bool,
    active_section: SettingsSection,
    /// Filter query for the settings list (case-insensitive fuzzy match).
    search: String,
    status_banner: StatusBanner,
    confirm: Option<PendingConfirm>,
    /// Set when the data directory changed and the shell should reload from disk.
    pub reload_requested: bool,
    /// Set when the user asks to restart after applying an update.
    pub restart_requested: bool,
    /// Single-key capture for the panic/stop key (global hotkeys are native-only).
    panic_record: crate::record::key::KeyRecordUi,
    /// Features / sections this frame can show (refreshed each paint).
    avail: Avail,
    /// The left top-bar search field has focus (section keys follow it).
    search_focused: bool,
}

/// What the current build and shell offer the Settings page.
#[derive(Debug, Clone, Copy, Default)]
struct Avail {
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
        let Some(section) = SettingsSection::all().find(|section| section.label() == label) else {
            return false;
        };
        self.open = true;
        self.active_section = section;
        self.search.clear();
        true
    }

    /// Seed the move-data confirm without a folder picker (docs / kittest).
    pub fn seed_move_data_confirm_for_tests(&mut self, old_dir: PathBuf, new_dir: PathBuf) {
        self.open = true;
        self.confirm = Some(PendingConfirm::MoveData { old_dir, new_dir });
    }

    /// Seed the restore-backup confirm without a file picker (docs / kittest).
    pub fn seed_restore_backup_confirm_for_tests(&mut self, path: PathBuf) {
        self.open = true;
        self.confirm = Some(PendingConfirm::RestoreBackup { path });
    }

    /// Whether a settings confirm is waiting for Yes/No or Overwrite/Merge.
    pub fn test_settings_confirm_pending(&self) -> bool {
        self.confirm.is_some()
    }

    /// Settings status line, if one is showing (docs / kittest).
    pub fn test_settings_status(&self) -> Option<&str> {
        self.status_banner.status.as_deref()
    }

    /// Open the settings window (re-arms search focus).
    pub fn request_open(&mut self, ctx: &egui::Context) {
        self.open = true;
        crate::widgets::reset_focus_search(ctx, settings_window_id());
    }

    pub fn settings(&self) -> &UserSettings {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut UserSettings {
        &mut self.settings
    }

    pub fn save_settings(&mut self) -> Result<(), SaveSettingsError> {
        self.settings
            .save_default()
            .map_err(SaveSettingsError::from)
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
        let scale = ((scale * 10.0).round() / 10.0).clamp(MIN_UI_SCALE, MAX_UI_SCALE);
        if scale == self.settings.ui.ui_scale {
            return;
        }
        self.settings.ui.ui_scale = scale;
        self.persist();
        Self::apply_appearance(ctx, &self.settings);
    }

    pub fn persist(&mut self) {
        self.settings.clamp();
        if let Err(e) = self.settings.save_default() {
            self.set_err(format!(
                "Failed to save settings: {}",
                crate::widgets::status_banner::user_error_detail(&e)
            ));
            return;
        }
        self.dirty = false;
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn set_ok(&mut self, msg: impl Into<String>) {
        self.status_banner.set_ok(msg);
    }

    fn set_err(&mut self, msg: impl Into<String>) {
        self.status_banner.set_err(msg);
    }

    /// Surface an update-related success message in the settings status line.
    pub fn set_update_status_ok(&mut self, msg: impl Into<String>) {
        self.set_ok(msg);
    }

    /// Floating confirms / panic-key recorder / dirty persist (shell hosts the body).
    pub fn show_modals(
        &mut self,
        ctx: &egui::Context,
        data: &mut SettingsData<'_>,
        macro_hotkeys: &sqyre_hotkeys::MacroHotkeyBridge,
    ) {
        if !self.open {
            return;
        }
        if let Some(confirm) = self.confirm.clone() {
            self.draw_confirm(ctx, confirm, data);
        }
        if let Some(key) = self.panic_record.show(ctx, macro_hotkeys) {
            self.settings.runtime.panic_key = key;
            self.mark_dirty();
        }
        if self.dirty {
            self.persist();
            if !self.ui_scale_apply_pending {
                Self::apply_appearance(ctx, &self.settings);
            }
        }
    }

    fn visible_sections(&self) -> Vec<SettingsSection> {
        let q = self.search.trim().to_ascii_lowercase();
        SettingsSection::all()
            .filter(|s| s.visible(&q, self.avail))
            .collect()
    }

    fn refresh_avail(&mut self, has_permissions: bool) {
        self.avail = Avail {
            features: crate::host::get().settings_features(),
            permissions: has_permissions,
        };
    }

    /// Shell left top bar: the settings search field. Typing jumps to the
    /// first section that still matches when the active one stops matching.
    pub fn paint_search(&mut self, ui: &mut egui::Ui) {
        let out = crate::widgets::search_field(
            ui,
            &mut self.search,
            crate::widgets::SearchFieldOpts {
                hint: "Search settings…",
                focus_id: Some(settings_window_id()),
                clearable: true,
                stable_id: Some(settings_window_id().with("search")),
                trailing: None,
            },
        );
        if out.changed && !self.search.trim().is_empty() {
            let q = self.search.trim().to_ascii_lowercase();
            if !self.active_section.visible(&q, self.avail) {
                if let Some(section) = SettingsSection::all().find(|s| s.visible(&q, self.avail)) {
                    self.active_section = section;
                }
            }
        }
        self.search_focused = out.response.has_focus();
    }

    /// Shell left: section list for the current search filter. `permissions`
    /// is the shell's Permissions section, if this build has one.
    pub fn paint_nav(&mut self, ui: &mut egui::Ui, permissions: Option<&dyn PermissionsSection>) {
        self.refresh_avail(permissions.is_some());
        let q = self.search.trim().to_ascii_lowercase();
        let visible = self.visible_sections();
        if !visible.is_empty() && !visible.contains(&self.active_section) {
            self.active_section = visible[0];
        }
        let permissions_missing = permissions.is_some_and(|p| p.has_missing());
        let rows: Vec<_> = SettingsSection::all()
            .filter(|s| !s.is_permissions() || self.avail.permissions)
            .map(|section| {
                let warn = permissions_missing && section.is_permissions();
                let row = crate::layout::ListRow::new(section, section.label())
                    .icon(egui_phosphor::regular::CIRCLE)
                    .matched(section.visible(&q, self.avail))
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
        let out = crate::layout::ListView::<SettingsSection>::new(
            egui::Id::new("settings_sections"),
            "settings",
        )
        .order(crate::layout::ListOrder::Given)
        .query(&q)
        .selected(Some(self.active_section))
        .keys(keys)
        .show(ui, &rows);
        if let Some(section) = out.selected {
            self.active_section = section;
        }
    }

    /// Paint `section`'s rows for `q`; any changed value marks Settings dirty.
    #[expect(
        clippy::too_many_arguments,
        reason = "one section dispatch per body paint"
    )]
    fn draw_section<'q>(
        &mut self,
        section: SettingsSection,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        q: &'q str,
        data: &mut SettingsData<'_>,
        updater: &mut dyn Updater,
        macro_hotkeys: &sqyre_hotkeys::MacroHotkeyBridge,
        permissions: Option<&mut (dyn PermissionsSection + '_)>,
    ) -> SettingsRows<'q> {
        let mut rows = SettingsRows::new(q, section.spec(), self.avail.features);
        match section {
            SettingsSection::General => self.draw_general(ui, &mut rows),
            SettingsSection::Macros => self.draw_macros(ui, &mut rows, macro_hotkeys),
            SettingsSection::Sound => self.draw_sound(ui, &mut rows),
            SettingsSection::Permissions => {
                if let Some(p) = permissions {
                    Self::draw_permissions(ui, ctx, &mut rows, p);
                }
            }
            SettingsSection::Data => {
                self.draw_data(ui, data.db, data.macros, data.catalog, &mut rows);
            }
            SettingsSection::Updates => self.draw_updates(ui, updater, &mut rows),
            SettingsSection::Appearance => self.draw_appearance(ui, ctx, &mut rows),
        }
        if rows.is_dirty() {
            self.mark_dirty();
        }
        rows
    }

    /// Shell middle: active section body.
    pub fn paint_body(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        data: &mut SettingsData<'_>,
        services: SettingsServices<'_>,
    ) {
        let SettingsServices {
            updater,
            macro_hotkeys,
            permissions,
        } = services;
        self.refresh_avail(permissions.is_some());
        // Esc: clear search first, then close (shell returns to Main).
        if crate::widgets::consume_escape(ui) {
            if !self.search.is_empty() {
                self.search.clear();
            } else {
                self.open = false;
            }
        }

        let footer = if self.status_banner.status.is_some() {
            40.0
        } else {
            0.0
        };
        let rem = ui.available_size();
        let (outer, _) = ui.allocate_exact_size(rem, egui::Sense::hover());
        let body_h = (outer.height() - footer).max(crate::layout::metrics::MIN_SCROLL_BODY_H);
        let body_rect = egui::Rect::from_min_size(outer.min, egui::vec2(outer.width(), body_h));
        let footer_rect =
            egui::Rect::from_min_max(egui::pos2(outer.min.x, outer.min.y + body_h), outer.max);

        let q = self.search.trim().to_ascii_lowercase();
        let visible_sections = self.visible_sections();
        if !visible_sections.is_empty() && !visible_sections.contains(&self.active_section) {
            self.active_section = visible_sections[0];
        }

        let mut body_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        body_ui.set_clip_rect(body_rect.intersect(ui.clip_rect()));
        let content_w = body_ui.max_rect().width();
        crate::layout::show_dialog_scroll_mod(
            &mut body_ui,
            content_w,
            body_h,
            |s| s.id_salt("user_settings_content"),
            |ui| {
                crate::layout::clamp_row_right_to_clip(ui);
                if visible_sections.is_empty() {
                    crate::widgets::list_vacancy(ui, &q, 0, "settings");
                    return;
                }
                let section = self.active_section;
                ui.label(egui::RichText::new(section.label()).strong());
                crate::layout::section_separator(ui);
                self.draw_section(
                    section,
                    ui,
                    ctx,
                    &q,
                    data,
                    updater,
                    macro_hotkeys,
                    permissions,
                );
            },
        );

        if footer > 0.0 {
            let mut footer_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            footer_ui.set_clip_rect(footer_rect.intersect(ui.clip_rect()));
            self.status_banner.paint(&mut footer_ui);
        }

        if !self.open {
            crate::widgets::reset_focus_search(ctx, settings_window_id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use sqyre_persist::{Database, ProgramCatalog};

    fn all_avail() -> Avail {
        Avail {
            features: SettingsFeatures::all(),
            permissions: true,
        }
    }

    /// `row` of `section` shows for query `q` with every feature on.
    fn row_shows(q: &str, section: &SettingSection, row: &rows::SettingRow) -> bool {
        SettingsRows::new(q, section, SettingsFeatures::all()).visible(row)
    }

    #[test]
    fn empty_query_shows_every_section() {
        for section in SettingsSection::all() {
            assert!(section.visible("", all_avail()), "{section:?}");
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
        assert!(SettingsSection::Sound.visible("volume", all_avail()));
        assert!(!SettingsSection::General.visible("volume", all_avail()));
        assert!(row_shows("volume", &SOUND_SECTION, &SETTING_SOUND_VOLUME));
        assert!(!row_shows("volume", &SOUND_SECTION, &SETTING_FINISH_SOUND));
    }

    #[test]
    fn detection_matches_appearance_color_row() {
        assert!(SettingsSection::Appearance.visible("detection", all_avail()));
        assert!(action_color_label_matches("detection", "Detection"));
        assert!(!row_shows(
            "detection",
            &APPEARANCE_SECTION,
            &SETTING_FONT_SIZE
        ));
    }

    #[test]
    fn borderless_matches_os_title_bar_setting() {
        assert!(SettingsSection::Appearance.visible("borderless", all_avail()));
        for q in ["borderless", "title bar"] {
            assert!(row_shows(
                q,
                &APPEARANCE_SECTION,
                &SETTING_WINDOW_DECORATIONS
            ));
        }
    }

    #[test]
    fn section_title_reveals_all_settings_in_section() {
        assert!(row_shows("general", &GENERAL_SECTION, &SETTING_LOG_META));
        assert!(row_shows("macros", &MACROS_SECTION, &SETTING_WHILE_BUDGET));
    }

    #[test]
    fn image_search_matches_macros_not_general() {
        assert!(SettingsSection::Macros.visible("image search", all_avail()));
        assert!(!SettingsSection::General.visible("image search", all_avail()));
    }

    /// A row the build cannot show does not pull its section into search.
    #[test]
    fn gated_row_does_not_match_without_its_feature() {
        let none = Avail {
            features: SettingsFeatures::default(),
            permissions: true,
        };
        assert!(SettingsSection::General.visible("autostart", all_avail()));
        assert!(!SettingsSection::General.visible("autostart", none));
        assert!(!SettingsSection::Macros.visible("mouse position", none));
    }

    /// The backups folder is its own row: searching for it shows it.
    #[test]
    fn backup_folder_search_shows_backup_folder_row() {
        assert!(SettingsSection::Data.visible("destination", all_avail()));
        assert!(row_shows("destination", &DATA_SECTION, &SETTING_BACKUP_DIR));
        assert!(!row_shows("destination", &DATA_SECTION, &DATA_BACKUP));
    }

    struct NoPermissions;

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
            for section in SettingsSection::all() {
                let mut settings = SettingsUi {
                    avail: Avail {
                        features,
                        permissions: true,
                    },
                    ..SettingsUi::default()
                };
                let mut shown = Vec::new();
                let ctx = egui::Context::default();
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    let mut db = Database::default();
                    let mut macros = Vec::new();
                    let mut catalog = ProgramCatalog::default();
                    let mut updater = NoUpdater;
                    let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
                    let ctx = ui.ctx().clone();
                    let rows = settings.draw_section(
                        section,
                        ui,
                        &ctx,
                        "",
                        &mut SettingsData {
                            db: &mut db,
                            macros: &mut macros,
                            catalog: &mut catalog,
                        },
                        &mut updater,
                        &macro_hotkeys,
                        Some(&mut NoPermissions),
                    );
                    shown = rows.shown;
                })
                .drop_without_applying_deltas();
                for row in section.spec().rows().filter(|r| (r.gate)(features)) {
                    assert!(
                        shown.contains(&row.keywords),
                        "{section:?} declares {:?} but never paints it ({features:?})",
                        row.keywords
                    );
                }
                for painted in &shown {
                    assert!(
                        section.spec().rows().any(|r| r.keywords == *painted),
                        "{section:?} paints undeclared row {painted:?}"
                    );
                }
            }
        }
    }

    fn press_key(harness: &mut egui_kittest::Harness<'_, SettingsUi>, key: egui::Key) {
        for pressed in [true, false] {
            harness.event(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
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
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui, settings: &mut SettingsUi| {
                    let mut db = Database::default();
                    let mut macros = Vec::new();
                    let mut catalog = ProgramCatalog::default();

                    let mut updater = NoUpdater;
                    let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
                    let ctx = ui.ctx().clone();
                    ui.horizontal(|ui| {
                        ui.set_width(160.0);
                        ui.vertical(|ui| {
                            settings.paint_search(ui);
                            settings.paint_nav(ui, None);
                        });
                    });
                    settings.paint_body(
                        ui,
                        &ctx,
                        &mut SettingsData {
                            db: &mut db,
                            macros: &mut macros,
                            catalog: &mut catalog,
                        },
                        SettingsServices {
                            updater: &mut updater,
                            macro_hotkeys: &macro_hotkeys,
                            permissions: None,
                        },
                    );
                },
                SettingsUi {
                    open: true,
                    ..SettingsUi::default()
                },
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

        press_key(&mut harness, egui::Key::Backspace);
        harness.run();
        harness.step();
        let field = search_field(&harness);
        assert_eq!(field.value().as_deref(), Some("q"));
        assert!(field.is_focused());

        press_key(&mut harness, egui::Key::Backspace);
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

    #[test]
    fn subsection_title_reveals_its_settings() {
        let mut rows = SettingsRows::new("playback", &MACROS_SECTION, SettingsFeatures::all());
        let mut depth = false;
        let mut variant = false;
        rows.group(&SUBSECTION_PLAYBACK, |rows| {
            depth = rows.visible(&SETTING_RUN_MACRO_DEPTH);
        });
        rows.group(&SUBSECTION_IMAGE_SEARCH, |rows| {
            variant = rows.visible(&SETTING_VARIANT_EXIT_EARLY);
        });
        assert!(depth);
        assert!(!variant);
    }
}

/// `sqyre-persist` failed saving user settings.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct SaveSettingsError(#[from] sqyre_persist::PersistError);
