//! The Settings page: its sections, the panic key row and permissions.

use sqyre_domain::{Action, ActionKind, FieldKind, FieldMut, FieldRef, FieldSpec, Fields, Visit};
use sqyre_ui::{glyph, ActionIconSpec, Intent, Path, ProblemMark, Segment, ShowCx, View};

use crate::changelog::VersionNotes;
use crate::view::macros::RefPickerView;

/// One Settings section, in nav order (Permissions between Sound
/// and Data, from `page-shell`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    ActionDefaults,
    Appearance,
    Overlay,
    Sound,
    Permissions,
    Data,
}

impl SettingsSection {
    /// The settings the section shows; those with a page of their own
    /// have none and never ask.
    fn group(self, settings: &mut sqyre_persist::Settings) -> &mut dyn sqyre_domain::Visit {
        match self {
            SettingsSection::General => &mut settings.runtime,
            SettingsSection::Appearance => &mut settings.ui,
            SettingsSection::Overlay => &mut settings.overlay,
            SettingsSection::Sound => &mut settings.sound,
            SettingsSection::ActionDefaults
            | SettingsSection::Permissions
            | SettingsSection::Data => &mut settings.data,
        }
    }

    /// The fields its settings show; none for a section that shows no
    /// settings group.
    pub(crate) fn specs(self) -> &'static [FieldSpec] {
        match self {
            SettingsSection::General => <sqyre_persist::RuntimeSettings as Fields>::FIELDS,
            SettingsSection::Appearance => <sqyre_persist::UiSettings as Fields>::FIELDS,
            SettingsSection::Overlay => <sqyre_persist::OverlaySettings as Fields>::FIELDS,
            SettingsSection::Sound => <sqyre_persist::SoundSettings as Fields>::FIELDS,
            SettingsSection::Data => <sqyre_persist::DataSettings as Fields>::FIELDS,
            SettingsSection::ActionDefaults | SettingsSection::Permissions => &[],
        }
    }

    /// Every section, in nav order.
    pub const ALL: &'static [SettingsSection] = &[
        SettingsSection::General,
        SettingsSection::ActionDefaults,
        SettingsSection::Appearance,
        SettingsSection::Overlay,
        SettingsSection::Sound,
        SettingsSection::Permissions,
        SettingsSection::Data,
    ];

    /// The section's nav label.
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "General",
            SettingsSection::ActionDefaults => "Action defaults",
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Overlay => "Overlay",
            SettingsSection::Sound => "Sound",
            SettingsSection::Permissions => "Permissions",
            SettingsSection::Data => "Data",
        }
    }

    /// Everyday words the settings search finds it by.
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            SettingsSection::General => &["general", "application", "behavior"],
            SettingsSection::ActionDefaults => &["new actions", "add action", "blank", "template"],
            SettingsSection::Appearance => {
                &["appearance", "theme", "display", "spacing", "density"]
            }
            SettingsSection::Overlay => &["overlay", "buttons"],
            SettingsSection::Sound => &["sound", "audio", "cue"],
            SettingsSection::Permissions => &[
                "permissions",
                "permission",
                "screen recording",
                "input group",
                "hotkeys",
                "portal",
                "wayland",
                "access",
                "revoke",
            ],
            SettingsSection::Data => &["data", "folder", "backup", "restore", "archive"],
        }
    }

    /// The section's path: its nav row's `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            SettingsSection::General => "settings-general",
            SettingsSection::ActionDefaults => "settings-action-defaults",
            SettingsSection::Appearance => "settings-appearance",
            SettingsSection::Overlay => "settings-overlay",
            SettingsSection::Sound => "settings-sound",
            SettingsSection::Permissions => "settings-permissions",
            SettingsSection::Data => "settings-data",
        })
    }

    /// The section a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<SettingsSection> {
        match name {
            "settings-general" => Some(SettingsSection::General),
            "settings-action-defaults" => Some(SettingsSection::ActionDefaults),
            "settings-appearance" => Some(SettingsSection::Appearance),
            "settings-overlay" => Some(SettingsSection::Overlay),
            "settings-sound" => Some(SettingsSection::Sound),
            "settings-permissions" => Some(SettingsSection::Permissions),
            "settings-data" => Some(SettingsSection::Data),
            _ => None,
        }
    }
}

/// The Settings page: sections left, the selected section's basic
/// settings centre, its advanced settings right (owner,
/// 2026-12-14). Hand-written (not derived) so the same settings
/// group can be borrowed basic-then-advanced in one show.
pub struct SettingsPageView<'a> {
    /// Sections the current search shows.
    pub sections: &'a [SettingsSection],
    pub selected: SettingsSection,
    pub query: &'a mut String,
    pub settings: &'a mut sqyre_persist::Settings,
    /// Panic-key capture state (General section, basic side).
    pub panic_capturing: &'a mut bool,
    pub panic_captured: &'a mut Option<String>,
    pub data_tools: DataToolsView,
    pub update: UpdateView,
    /// The Action defaults section's types, while it is selected.
    pub defaults: Vec<DefaultRow>,
    /// The selected type's default, or the picker of one of its fields.
    pub default_form: Option<DefaultFormView<'a>>,
    /// The Permissions section's content (probe rows, not a
    /// settings group), when it is the selected section.
    pub permissions: Option<PermissionsView<'a>>,
    /// Whether any permission still needs action (the nav warn).
    pub permissions_missing: bool,
}

impl View for SettingsPageView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let selected = self.selected;
        let mut sections_view = SettingsSectionsView {
            sections: self.sections,
            selected,
            query: self.query,
            permissions_missing: self.permissions_missing,
        };
        // The middle goes last: it takes all the room that is left.
        cx.place(
            sqyre_ui::Place::Left,
            Segment::Named("sections"),
            &mut sections_view,
        );
        if selected == SettingsSection::Permissions {
            let mut empty = TextView("Permissions has no advanced settings.");
            cx.place(
                sqyre_ui::Place::Right,
                Segment::Named("advanced"),
                &mut empty,
            );
            if let Some(permissions) = self.permissions.as_mut() {
                cx.place(
                    sqyre_ui::Place::Center,
                    Segment::Named("permissions"),
                    permissions,
                );
            }
            return;
        }
        if selected == SettingsSection::ActionDefaults {
            let mut types = DefaultTypesView {
                rows: &self.defaults,
            };
            if let Some(form) = self.default_form.as_mut() {
                cx.place(sqyre_ui::Place::Right, Segment::Named("form"), form);
            }
            cx.place(
                sqyre_ui::Place::Center,
                Segment::Named("action-defaults"),
                &mut types,
            );
            return;
        }
        let mut advanced = SettingsSectionFormView {
            group: selected.group(self.settings),
            advanced: true,
            panic: None,
            data: None,
        };
        cx.place(
            sqyre_ui::Place::Right,
            Segment::Named("advanced"),
            &mut advanced,
        );
        let panic_setting = self.settings.runtime.panic_key.clone();
        let panic_row = if selected == SettingsSection::General {
            Some(PanicKeyRowView {
                setting: panic_setting,
                capturing: self.panic_capturing,
                captured: self.panic_captured,
            })
        } else {
            None
        };
        let mut basic = SettingsSectionFormView {
            group: selected.group(self.settings),
            advanced: false,
            panic: panic_row,
            data: (selected == SettingsSection::Data).then_some((&self.data_tools, &self.update)),
        };
        cx.place(sqyre_ui::Place::Center, Segment::Named("basic"), &mut basic);
    }
}

/// Left: the settings search and the section nav.
pub struct SettingsSectionsView<'a> {
    pub sections: &'a [SettingsSection],
    pub selected: SettingsSection,
    pub query: &'a mut String,
    /// The Permissions nav row warns while a permission is missing.
    pub permissions_missing: bool,
}

impl View for SettingsSectionsView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.search_row("settings", None, self.query, None, None);
        if self.sections.is_empty() {
            cx.empty_list(self.query, "No settings");
            return;
        }
        let mut any_focused = false;
        for section in self.sections {
            let mark = (*section == SettingsSection::Permissions && self.permissions_missing)
                .then(|| ProblemMark::warning("Sqyre is missing a permission it needs"));
            let outcome = cx.marked_row(mark.as_ref(), |cx| {
                cx.selectable_row_outcome(section.label(), *section == self.selected)
            });
            any_focused |= outcome.focused;
            if outcome.clicked {
                cx.intent(Intent::Select(section.path()));
            }
        }
        if any_focused {
            let current = self.sections.iter().position(|s| *s == self.selected);
            if let Some(next) = cx.step_row(current, self.sections.len()) {
                cx.intent(Intent::Select(self.sections[next].path()));
            }
        }
    }
}

/// One action type in the Action defaults section.
pub struct DefaultRow {
    pub label: &'static str,
    pub selected: bool,
    /// New actions of the type start as something but blank.
    pub changed: bool,
}

/// Centre, Action defaults section: the action types.
pub struct DefaultTypesView<'a> {
    pub rows: &'a [DefaultRow],
}

impl View for DefaultTypesView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.section_heading("Action defaults", None, "", |_| {});
        cx.text("New actions of the selected type start with the settings on the right.");
        let path = |row: &DefaultRow| {
            SettingsSection::ActionDefaults
                .path()
                .child(Segment::Named(row.label))
        };
        cx.scroll_vertical(|cx| {
            let mut any_focused = false;
            for row in self.rows {
                let label = if row.changed {
                    format!("{} (changed)", row.label)
                } else {
                    row.label.to_string()
                };
                let outcome = cx.selectable_row_outcome(&label, row.selected);
                any_focused |= outcome.focused;
                if outcome.clicked {
                    cx.intent(Intent::Select(path(row)));
                }
            }
            if any_focused {
                let current = self.rows.iter().position(|row| row.selected);
                if let Some(next) = cx.step_row(current, self.rows.len()) {
                    cx.intent(Intent::Select(path(&self.rows[next])));
                }
            }
        });
    }
}

/// The fields of an action a default holds: all but its name.
#[derive(Debug)]
struct DefaultFields<'a>(&'a mut ActionKind);

fn in_default(spec: &FieldSpec) -> bool {
    spec.key != "name"
}

impl Visit for DefaultFields<'_> {
    fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>)) {
        self.0.visit(&mut |spec, field| {
            if in_default(spec) {
                visitor(spec, field);
            }
        });
    }

    fn visit_mut<'a>(&'a mut self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>)) {
        self.0.visit_mut(&mut |spec, field| {
            if in_default(spec) {
                visitor(spec, field);
            }
        });
    }

    fn ignores(&self, field: &FieldSpec) -> bool {
        self.0.ignores(field)
    }
}

/// Whether an action of this kind has anything a default could hold.
pub fn has_default_fields(kind: &ActionKind) -> bool {
    let mut any = false;
    kind.visit(&mut |spec, _| {
        any |= in_default(spec) && !matches!(spec.kind, FieldKind::Actions);
    });
    any
}

/// Right, Action defaults section: the selected type's default.
pub enum DefaultFormView<'a> {
    Fields {
        action: &'a mut Action,
        /// It is something but blank.
        changed: bool,
    },
    /// The picker of one of its reference fields, in its place.
    RefPicker(RefPickerView),
}

impl<'a> DefaultFormView<'a> {
    pub fn of(action: &'a mut Action, changed: bool) -> Self {
        Self::Fields { action, changed }
    }
}

impl View for DefaultFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let (action, changed) = match self {
            Self::Fields { action, changed } => (action, *changed),
            Self::RefPicker(picker) => return picker.show(cx),
        };
        let reset = cx.child_path(Segment::Field("default-reset"));
        cx.panel_foot(Segment::Field("actions"), |cx| {
            let icon = ActionIconSpec::Glyph(glyph::ERASER);
            if cx.icon_button_enabled(icon, "Reset to blank", changed, "It is blank") {
                cx.intent(Intent::Edited(reset));
            }
        });
        cx.section_heading(action.action_type().label(), None, "", |_| {});
        cx.scroll_vertical(|cx| cx.form(&mut DefaultFields(&mut action.kind)));
    }
}

/// A plain line of text as a view (an empty panel's word).
pub struct TextView(pub &'static str);

impl View for TextView {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.text(self.0);
    }
}

/// One Permissions row as the page paints it: the probe row plus
/// the actions this session offers on it.
pub struct PermissionRowView<'a> {
    pub row: &'a sqyre_probe::PermissionRow,
    /// "Share screen" / "Change shared screen", in a portal session.
    pub share_label: Option<&'static str>,
    /// The Revoke button shows (portal session, revocable row).
    pub show_revoke: bool,
    /// "Change shortcuts" / "Set up shortcuts", when offered.
    pub shortcuts_label: Option<&'static str>,
}

/// Centre, Permissions section: what the probe found, by default
/// not-running until it says otherwise; "Only needed" counts the
/// rows still requiring action (settings-preferences.md).
pub struct PermissionsView<'a> {
    pub rows: Vec<PermissionRowView<'a>>,
    pub only_needed: &'a mut bool,
    pub probing: bool,
    pub error: Option<&'a str>,
}

impl View for PermissionsView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.section_heading("Permissions", None, "", |_| {});
        cx.text("Grant these so macros can see the screen, act on it, and be started and stopped.");
        cx.horizontal(|cx| {
            if cx.icon_button_enabled(
                ActionIconSpec::Glyph(glyph::ARROW_CLOCKWISE),
                "Refresh permissions",
                !self.probing,
                "",
            ) {
                let path = cx.child_path(Segment::Field("perm-refresh"));
                cx.intent(Intent::Edited(path));
            }
            if cx.tab_button(
                ActionIconSpec::Glyph(glyph::LIST_BULLETS),
                "Only needed",
                *self.only_needed,
            ) {
                *self.only_needed = !*self.only_needed;
            }
        });
        if self.probing {
            cx.horizontal(|cx| {
                cx.spinner();
                cx.text("Checking permissions…");
            });
        }
        if let Some(error) = self.error {
            cx.text(error);
        }
        if self.rows.is_empty() {
            if !self.probing {
                cx.text("No permission data yet");
                cx.text("Refresh checks what Sqyre may see, control, and listen to.");
            }
            return;
        }
        let only_needed = *self.only_needed;
        let shown = |row: &sqyre_probe::PermissionRow| {
            !only_needed || row.status == sqyre_probe::PermStatus::Needed
        };
        cx.scroll_vertical(|cx| {
            for &section in sqyre_probe::PermissionSection::ALL {
                if !self
                    .rows
                    .iter()
                    .any(|view| view.row.section == section && shown(view.row))
                {
                    continue;
                }
                cx.group_heading(section.title());
                for (index, view) in self.rows.iter().enumerate() {
                    let row = view.row;
                    if row.section != section || !shown(row) {
                        continue;
                    }
                    cx.text(&format!("{} — {}", row.title, row.status.label()));
                    cx.text(&row.summary);
                    if let Some(detail) = &row.detail {
                        cx.text(detail);
                    }
                    for step in &row.setup_steps {
                        cx.text(&format!("• {step}"));
                    }
                    if let Some(command) = &row.copy_command {
                        super::show_command(cx, command);
                    }
                    let base = cx.path().child(Segment::Index(index));
                    cx.horizontal(|cx| {
                        if let Some(label) = view.share_label {
                            if cx.icon_button(ActionIconSpec::Glyph(glyph::PLAY), label) {
                                cx.intent(Intent::Edited(base.child(Segment::Field("perm-share"))));
                            }
                        }
                        if view.show_revoke
                            && cx.icon_button_kind(
                                ActionIconSpec::Glyph(glyph::TRASH),
                                "Revoke",
                                sqyre_ui::ButtonKind::Danger,
                                true,
                                "",
                            )
                        {
                            cx.intent(Intent::Edited(base.child(Segment::Field("perm-revoke"))));
                        }
                        if let Some(fix) = row.fix {
                            if cx.icon_button(ActionIconSpec::Glyph(glyph::GEAR), fix.label()) {
                                cx.intent(Intent::Edited(base.child(Segment::Field(fix.field()))));
                            }
                        }
                        if let Some(label) = view.shortcuts_label {
                            if cx.icon_button(ActionIconSpec::Glyph(glyph::GEAR), label) {
                                cx.intent(Intent::Edited(
                                    base.child(Segment::Field("perm-shortcuts")),
                                ));
                            }
                        }
                    });
                }
            }
        });
    }
}

/// One side (basic or advanced) of a settings section's form.
pub struct SettingsSectionFormView<'a> {
    pub group: &'a mut dyn sqyre_domain::Visit,
    pub advanced: bool,
    pub panic: Option<PanicKeyRowView<'a>>,
    pub data: Option<(&'a DataToolsView, &'a UpdateView)>,
}

impl View for SettingsSectionFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.scroll_vertical(|cx| {
            if self.advanced {
                cx.form_advanced(self.group);
                return;
            }
            cx.form_basic(self.group);
            if let Some(panic) = self.panic.as_mut() {
                panic.show(cx);
            }
            if let Some((data, update)) = self.data {
                data.show(cx);
                update.show(cx);
            }
        });
    }
}

/// A button that sends `field`, off while `blocked` says why.
fn tool_button(
    cx: &mut ShowCx<'_>,
    icon: &'static str,
    label: &str,
    blocked: Option<&str>,
    field: &'static str,
) {
    let why = blocked.unwrap_or("");
    if cx.icon_button_enabled(ActionIconSpec::Glyph(icon), label, blocked.is_none(), why) {
        let path = cx.child_path(Segment::Field(field));
        cx.intent(Intent::Edited(path));
    }
}

/// The Data section's part about updates.
pub struct UpdateView {
    /// The version that is running.
    pub version: &'static str,
    pub status: String,
    pub can_check: bool,
    pub can_install: bool,
    pub can_restart: bool,
    pub running: bool,
    /// What the found release brings, or else the version that is running.
    pub notes: Vec<VersionNotes>,
}

impl UpdateView {
    fn show(&self, cx: &mut ShowCx<'_>) {
        cx.text(&format!("Sqyre {}", self.version));
        cx.text(&self.status);
        cx.horizontal(|cx| {
            let icon = glyph::ARROW_CLOCKWISE;
            if self.can_check {
                tool_button(cx, icon, "Look for updates", None, "update-check");
            }
            if self.can_install {
                let icon = glyph::DOWNLOAD_SIMPLE;
                tool_button(cx, icon, "Download and install", None, "update-install");
            }
            if self.can_restart {
                let running = self.running.then_some("Stop the run first");
                tool_button(cx, icon, "Restart Sqyre", running, "update-restart");
            }
        });
        for version in &self.notes {
            cx.section_heading(
                &format!("What's new in {}", version.version),
                None,
                "",
                |_| {},
            );
            for group in &version.groups {
                cx.group_heading(&group.title);
                for note in &group.notes {
                    cx.text(&format!("• {note}"));
                }
            }
        }
    }
}

/// The Data section's own part: where the data is, and its backups.
pub struct DataToolsView {
    pub data_folder: String,
    pub backups_folder: String,
    /// The backups folder is one the user chose.
    pub folder_chosen: bool,
    pub last_backup: String,
    /// A backup, or a dialog of this section's, is under way.
    pub busy: bool,
    pub running: bool,
}

impl DataToolsView {
    fn show(&self, cx: &mut ShowCx<'_>) {
        let busy = self.busy.then_some("Wait for the one under way");
        let running = self.running.then_some("Stop the run first");
        cx.text(&format!("Data folder: {}", self.data_folder));
        cx.horizontal(|cx| {
            tool_button(
                cx,
                glyph::FOLDER_OPEN,
                "Open data folder",
                None,
                "data-folder-open",
            );
            tool_button(
                cx,
                glyph::ARROW_CLOCKWISE,
                "Reload library",
                None,
                "settings-reload",
            );
        });
        cx.text(&format!("Backups folder: {}", self.backups_folder));
        cx.text(&self.last_backup);
        cx.horizontal(|cx| {
            tool_button(cx, glyph::ARCHIVE, "Back up now", busy, "backup-now");
            tool_button(
                cx,
                glyph::UPLOAD_SIMPLE,
                "Restore from backup",
                running.or(busy),
                "backup-restore",
            );
            // Android has no folder a backup could be written to by path.
            #[cfg(not(target_os = "android"))]
            tool_button(
                cx,
                glyph::FOLDER,
                "Choose backups folder",
                busy,
                "backup-folder",
            );
            if self.folder_chosen {
                tool_button(
                    cx,
                    glyph::ERASER,
                    "Use the default backups folder",
                    busy,
                    "backup-folder-default",
                );
            }
        });
    }
}

/// The panic-key row (General, basic): the stored key or why there
/// is none, record by key choice, or turn it off.
pub struct PanicKeyRowView<'a> {
    pub setting: Option<sqyre_persist::PanicKey>,
    pub capturing: &'a mut bool,
    pub captured: &'a mut Option<String>,
}

impl View for PanicKeyRowView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let unknown = match &self.setting {
            Some(sqyre_persist::PanicKey::Unknown(word)) => Some(word),
            _ => None,
        };
        cx.field_pair("Panic key", "", |cx| {
            cx.text(match &self.setting {
                None => "N/A",
                Some(sqyre_persist::PanicKey::Key(key)) => key.as_str(),
                Some(sqyre_persist::PanicKey::Unknown(word)) => word,
            });
            if *self.capturing {
                let current = self.captured.as_deref().unwrap_or("");
                if let Some(wire) = cx.key_choice("Panic key", current) {
                    *self.captured = Some(wire);
                }
                if cx.save_button(
                    ActionIconSpec::Glyph(glyph::CHECK),
                    "Save",
                    self.captured.is_some(),
                    "",
                ) {
                    let path = cx.child_path(Segment::Field("panic-save"));
                    cx.intent(Intent::Edited(path));
                }
                if cx.cancel_button() {
                    *self.capturing = false;
                    *self.captured = None;
                }
            } else {
                if cx.record_button("Record key", true, "") {
                    *self.capturing = true;
                }
                if self.setting.is_some()
                    && cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Turn off")
                {
                    let path = cx.child_path(Segment::Field("panic-off"));
                    cx.intent(Intent::Edited(path));
                }
            }
        });
        if let Some(word) = unknown {
            cx.text(&format!(
                "Unknown key {word:?}: record a key or turn it off"
            ));
        }
        if *self.capturing {
            cx.text("Choose the panic key");
        }
    }
}
