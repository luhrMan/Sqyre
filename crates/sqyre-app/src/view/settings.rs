//! The Settings page: its sections, the panic key row and permissions.

use sqyre_ui::{glyph, ButtonIcon, Intent, Path, Segment, ShowCx, View};

/// One Settings section, in nav order (Permissions between Sound
/// and Data, from `page-shell`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    Overlay,
    Sound,
    Permissions,
    Data,
}

impl SettingsSection {
    /// Every section, in nav order.
    pub const ALL: &'static [SettingsSection] = &[
        SettingsSection::General,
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
        cx.place(
            sqyre_ui::Place::Left,
            Segment::Named("sections"),
            &mut sections_view,
        );
        if selected == SettingsSection::Permissions {
            if let Some(permissions) = self.permissions.as_mut() {
                cx.place(
                    sqyre_ui::Place::Center,
                    Segment::Named("permissions"),
                    permissions,
                );
            }
            let mut empty = TextView("Permissions has no advanced settings.");
            cx.place(
                sqyre_ui::Place::Right,
                Segment::Named("advanced"),
                &mut empty,
            );
            return;
        }
        let panic_setting = self.settings.runtime.panic_key.clone();
        let group: &mut dyn sqyre_domain::Visit = match selected {
            SettingsSection::General => &mut self.settings.runtime,
            SettingsSection::Appearance => &mut self.settings.ui,
            SettingsSection::Overlay => &mut self.settings.overlay,
            SettingsSection::Sound => &mut self.settings.sound,
            SettingsSection::Permissions => &mut self.settings.data,
            SettingsSection::Data => &mut self.settings.data,
        };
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
            group,
            advanced: false,
            panic: panic_row,
            reload: selected == SettingsSection::Data,
        };
        cx.place(sqyre_ui::Place::Center, Segment::Named("basic"), &mut basic);
        let group: &mut dyn sqyre_domain::Visit = match selected {
            SettingsSection::General => &mut self.settings.runtime,
            SettingsSection::Appearance => &mut self.settings.ui,
            SettingsSection::Overlay => &mut self.settings.overlay,
            SettingsSection::Sound => &mut self.settings.sound,
            SettingsSection::Permissions => &mut self.settings.data,
            SettingsSection::Data => &mut self.settings.data,
        };
        let mut advanced = SettingsSectionFormView {
            group,
            advanced: true,
            panic: None,
            reload: false,
        };
        cx.place(
            sqyre_ui::Place::Right,
            Segment::Named("advanced"),
            &mut advanced,
        );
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
            cx.text(&format!("No match for \"{}\"", self.query.trim()));
            return;
        }
        let mut any_focused = false;
        for section in self.sections {
            let label = if *section == SettingsSection::Permissions && self.permissions_missing {
                format!("{} ⚠", section.label())
            } else {
                section.label().to_string()
            };
            let outcome = cx.selectable_row_outcome(&label, *section == self.selected);
            any_focused |= outcome.focused;
            if outcome.clicked {
                cx.intent(Intent::Select(section.path()));
            }
        }
        // ↑/↓ from a focused row (lists.md): step with wrap.
        if any_focused {
            let presses = cx.key_presses();
            let step = if presses.down {
                1
            } else if presses.up {
                -1
            } else {
                0
            };
            if step != 0 {
                let current = self
                    .sections
                    .iter()
                    .position(|section| *section == self.selected)
                    .unwrap_or(0);
                let next = (current as i32 + step).rem_euclid(self.sections.len() as i32) as usize;
                cx.intent(Intent::Select(self.sections[next].path()));
            }
        }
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
        cx.section_heading("Desktop permissions", None, "", |_| {});
        cx.text(
            "Grant these so capture, recording, hotkeys, and macro playback work on your session.",
        );
        cx.horizontal(|cx| {
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::ARROW_CLOCKWISE),
                "Refresh permissions",
                !self.probing,
                "",
            ) {
                let path = cx.child_path(Segment::Field("perm-refresh"));
                cx.intent(Intent::Edited(path));
            }
            if cx.tab_button(
                ButtonIcon::Glyph(glyph::LIST_BULLETS),
                "Only needed",
                *self.only_needed,
            ) {
                *self.only_needed = !*self.only_needed;
            }
        });
        if self.probing {
            cx.horizontal(|cx| {
                cx.spinner();
                cx.text("Probing screen capture, portals, and input access…");
            });
        }
        if let Some(error) = self.error {
            cx.text(error);
        }
        if self.rows.is_empty() {
            if !self.probing {
                cx.text("No permission data yet");
                cx.text("Refresh runs checks for screen capture, portals, and input access.");
            }
            return;
        }
        let only_needed = *self.only_needed;
        cx.scroll_vertical(|cx| {
            for (index, view) in self.rows.iter().enumerate() {
                let row = view.row;
                if only_needed && row.status != sqyre_probe::PermStatus::Needed {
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
                    cx.horizontal(|cx| {
                        cx.text(command);
                        if cx.icon_button(ButtonIcon::Glyph(glyph::COPY), "Copy command") {
                            cx.copy_text(command);
                        }
                    });
                }
                let base = cx.path().child(Segment::Index(index));
                cx.horizontal(|cx| {
                    if let Some(label) = view.share_label {
                        if cx.icon_button(ButtonIcon::Glyph(glyph::PLAY), label) {
                            cx.intent(Intent::Edited(base.child(Segment::Field("perm-share"))));
                        }
                    }
                    if view.show_revoke
                        && cx.icon_button_kind(
                            ButtonIcon::Glyph(glyph::TRASH),
                            "Revoke",
                            sqyre_ui::ButtonKind::Danger,
                            true,
                            "",
                        )
                    {
                        cx.intent(Intent::Edited(base.child(Segment::Field("perm-revoke"))));
                    }
                    if let Some(label) = view.shortcuts_label {
                        if cx.icon_button(ButtonIcon::Glyph(glyph::GEAR), label) {
                            cx.intent(Intent::Edited(base.child(Segment::Field("perm-shortcuts"))));
                        }
                    }
                });
            }
        });
    }
}

/// One side (basic or advanced) of a settings section's form.
pub struct SettingsSectionFormView<'a> {
    pub group: &'a mut dyn sqyre_domain::Visit,
    pub advanced: bool,
    pub panic: Option<PanicKeyRowView<'a>>,
    pub reload: bool,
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
            if self.reload
                && cx.icon_button(ButtonIcon::Glyph(glyph::ARROW_CLOCKWISE), "Reload library")
            {
                let path = cx.child_path(Segment::Field("settings-reload"));
                cx.intent(Intent::Edited(path));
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
                if cx.icon_button_enabled(
                    ButtonIcon::Glyph(glyph::CHECK),
                    "Save",
                    self.captured.is_some(),
                    "",
                ) {
                    let path = cx.child_path(Segment::Field("panic-save"));
                    cx.intent(Intent::Edited(path));
                }
                if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
                    *self.capturing = false;
                    *self.captured = None;
                }
            } else {
                if cx.record_button("Record key", true, "") {
                    *self.capturing = true;
                }
                if self.setting.is_some() && cx.icon_button(ButtonIcon::Glyph(glyph::X), "Turn off")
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
