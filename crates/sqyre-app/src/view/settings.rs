//! The Settings page: its sections, the panic key row and permissions.

use std::iter::once;

use sqyre_domain::{
    Action, ActionKind, FieldKind, FieldMut, FieldRef, FieldSpec, Fields, NewValues, OwnSort, Visit,
};
use sqyre_ports::OptionalPart;
use sqyre_ui::{
    glyph, name_matches, text_matches, ActionIconSpec, ActionTypeRow, FormPart, Intent, Path,
    ProblemMark, RefOption, Room, Segment, ShowCx, SideView, StripPicture, View,
};

use crate::changelog::VersionNotes;
use crate::parts::{label, words, PartPress, COLOUR_EMOJIS_WORDS, TEXT_RECOGNITION_WORDS};
use crate::settings::action_defaults::type_labels;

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
    Downloads,
    Data,
    Logging,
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
            SettingsSection::Logging => &mut settings.logging,
            SettingsSection::ActionDefaults
            | SettingsSection::Permissions
            | SettingsSection::Downloads
            | SettingsSection::Data => &mut settings.data,
        }
    }

    /// The path of the row of `action_type` among the action defaults.
    pub(crate) fn default_path(action_type: sqyre_domain::ActionType) -> Path {
        let row = Segment::Named(action_type.label());
        SettingsSection::ActionDefaults.path().child(row)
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
            SettingsSection::Logging => <sqyre_persist::LoggingSettings as Fields>::FIELDS,
            SettingsSection::ActionDefaults
            | SettingsSection::Permissions
            | SettingsSection::Downloads => &[],
        }
    }

    /// Whether it has any settings to show under Advanced.
    pub(crate) fn has_advanced(self) -> bool {
        self.specs().iter().any(|spec| spec.advanced)
    }

    /// The section's icon, all its row shows in a narrow list.
    fn icon(self) -> ActionIconSpec {
        ActionIconSpec::Glyph(match self {
            SettingsSection::General => glyph::GEAR,
            SettingsSection::ActionDefaults => glyph::SLIDERS_HORIZONTAL,
            SettingsSection::Appearance => glyph::PALETTE,
            SettingsSection::Overlay => glyph::PLAY_CIRCLE,
            SettingsSection::Sound => glyph::SPEAKER_HIGH,
            SettingsSection::Permissions => glyph::SHIELD_CHECK,
            SettingsSection::Downloads => glyph::DOWNLOAD_SIMPLE,
            SettingsSection::Data => glyph::DATABASE,
            SettingsSection::Logging => glyph::LIST_BULLETS,
        })
    }

    /// Every section, in nav order.
    pub const ALL: &'static [SettingsSection] = &[
        SettingsSection::General,
        SettingsSection::ActionDefaults,
        SettingsSection::Appearance,
        SettingsSection::Overlay,
        SettingsSection::Sound,
        SettingsSection::Permissions,
        SettingsSection::Downloads,
        SettingsSection::Data,
        SettingsSection::Logging,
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
            SettingsSection::Downloads => "Optional downloads",
            SettingsSection::Data => "Data",
            SettingsSection::Logging => "Logging",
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
            SettingsSection::Downloads => &["install", "add-ons", "components"],
            SettingsSection::Data => &["data"],
            SettingsSection::Logging => &["logging", "logs", "terminal", "diagnostics"],
        }
    }

    /// The parts it shows beside its settings, each as the everyday words
    /// the settings search finds it by.
    fn parts(self) -> &'static [&'static [&'static str]] {
        match self {
            SettingsSection::General => &[PANIC_KEY_WORDS],
            SettingsSection::Downloads => &[TEXT_RECOGNITION_WORDS, COLOUR_EMOJIS_WORDS],
            SettingsSection::Data => &[DATA_TOOLS_WORDS, UPDATE_WORDS],
            SettingsSection::ActionDefaults
            | SettingsSection::Appearance
            | SettingsSection::Overlay
            | SettingsSection::Sound
            | SettingsSection::Permissions
            | SettingsSection::Logging => &[],
        }
    }

    /// The names of everything a search can find: the sections, their
    /// settings and parts, and the types with a default.
    pub(crate) fn names() -> impl Iterator<Item = &'static str> {
        fn of(spec: &'static FieldSpec) -> Vec<&'static str> {
            let inner = spec.kind.inner().unwrap_or(&[]).iter();
            once(spec.label).chain(inner.flat_map(of)).collect()
        }
        let all = Self::ALL.iter().flat_map(|section| {
            let parts = section.parts().iter();
            let parts = parts.filter_map(|words| words.first().copied());
            let settings = section.specs().iter().flat_map(of);
            once(section.label()).chain(settings).chain(parts)
        });
        all.chain(type_labels())
    }

    /// Whether a search for `query` finds the section, or anything in it.
    pub(crate) fn is_found(self, query: &str) -> bool {
        name_matches(query, self.label())
            || self.keywords().iter().any(|word| name_matches(query, word))
            || self.holds(query)
    }

    /// Whether anything in the section matches `query` itself.
    fn holds(self, query: &str) -> bool {
        self.specs().iter().any(|spec| setting_matches(query, spec))
            || self.parts().iter().any(|words| part_matches(query, words))
            || (self == SettingsSection::ActionDefaults
                && type_labels().any(|label| name_matches(query, label)))
    }

    /// What a search for `query` shows of the section: all of it when its
    /// title matches (`lists.md`) or only its keywords do, else what
    /// matches.
    pub(crate) fn search(self, query: &str) -> SectionSearch<'_> {
        SectionSearch {
            section: self,
            query,
            whole: name_matches(query, self.label()) || !self.holds(query),
        }
    }

    /// The section's name in its path.
    fn path_name(self) -> &'static str {
        match self {
            SettingsSection::General => "settings-general",
            SettingsSection::ActionDefaults => "settings-action-defaults",
            SettingsSection::Appearance => "settings-appearance",
            SettingsSection::Overlay => "settings-overlay",
            SettingsSection::Sound => "settings-sound",
            SettingsSection::Permissions => "settings-permissions",
            SettingsSection::Downloads => "settings-downloads",
            SettingsSection::Data => "settings-data",
            SettingsSection::Logging => "settings-logging",
        }
    }

    /// The section's path: its nav row's `Select` target.
    pub fn path(self) -> Path {
        Path::named(self.path_name())
    }

    /// The section a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<SettingsSection> {
        let mut sections = SettingsSection::ALL.iter().copied();
        sections.find(|section| section.path_name() == name)
    }
}

/// The everyday words for each part of a section that is no setting's
/// field, its name first.
const PANIC_KEY_WORDS: &[&str] = &["Panic key", "stop"];
const DATA_TOOLS_WORDS: &[&str] = &[
    "Data folder",
    "reload library",
    "backups folder",
    "back up now",
    "restore from backup",
    "archive",
];
const UPDATE_WORDS: &[&str] = &["Updates", "version", "what's new", "changelog"];

fn part_matches(query: &str, words: &[&str]) -> bool {
    words.iter().any(|word| name_matches(query, word))
}

/// Whether `query` finds a setting: by its name, its help, the title of
/// the group it is in, "advanced" when it is, or a setting inside it.
fn setting_matches(query: &str, spec: &FieldSpec) -> bool {
    let inner = spec.kind.inner().unwrap_or(&[]);
    name_matches(query, spec.label)
        || text_matches(query, spec.help)
        || name_matches(query, spec.section)
        || (spec.advanced && name_matches(query, "advanced"))
        || inner.iter().any(|spec| setting_matches(query, spec))
}

/// What the settings search shows of one section.
#[derive(Clone, Copy, Debug)]
pub struct SectionSearch<'a> {
    section: SettingsSection,
    query: &'a str,
    /// All of the section shows.
    whole: bool,
}

impl SectionSearch<'_> {
    fn shows(&self, spec: &FieldSpec) -> bool {
        self.whole || setting_matches(self.query, spec)
    }

    fn shows_part(&self, words: &[&str]) -> bool {
        self.whole || part_matches(self.query, words)
    }

    fn shows_type(&self, label: &str) -> bool {
        self.whole || name_matches(self.query, label)
    }

    /// Whether it picks out a setting under Advanced.
    fn finds_advanced(&self) -> bool {
        let mut specs = self.section.specs().iter();
        !self.whole && specs.any(|spec| spec.advanced && self.shows(spec))
    }

    /// Whether all it shows is under Advanced.
    fn finds_only_advanced(&self) -> bool {
        let mut specs = self.section.specs().iter();
        self.finds_advanced()
            && !specs.any(|spec| !spec.advanced && self.shows(spec))
            && !self.section.parts().iter().any(|p| self.shows_part(p))
    }
}

/// The Settings page: sections left, the selected section's basic
/// settings centre, its advanced settings right (owner,
/// 2026-12-14). Hand-written (not derived) so the same settings
/// group can be borrowed basic-then-advanced in one show.
pub struct SettingsPageView<'a> {
    /// What there is to find, for the search to suggest.
    pub names: &'a [String],
    /// Sections the current search shows.
    pub sections: &'a [SettingsSection],
    pub selected: SettingsSection,
    pub query: &'a mut String,
    pub sort: &'a mut OwnSort,
    pub settings: &'a mut sqyre_persist::Settings,
    /// Panic-key capture state (General section, basic side).
    pub panic_capturing: &'a mut bool,
    pub panic_captured: &'a mut Option<String>,
    pub data_tools: DataToolsView,
    pub update: UpdateView,
    pub parts: PartsView,
    /// The Action defaults section's types, while it is selected.
    pub defaults: Vec<ActionTypeRow>,
    /// The selected type's default.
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
            names: self.names,
            sections: self.sections,
            selected,
            query: self.query,
            sort: self.sort,
            permissions_missing: self.permissions_missing,
        };
        // The middle goes last: it takes all the room that is left.
        cx.bar(Segment::Named("sections"), &mut sections_view);
        // Nothing matches, as the sections' list says.
        if self.sections.is_empty() {
            return;
        }
        let search = selected.search(self.query);
        if selected == SettingsSection::Permissions {
            let mut empty = TextView("Permissions has no advanced settings.");
            cx.side(Segment::Named("advanced"), &mut empty);
            if let Some(permissions) = self.permissions.as_mut() {
                cx.place(Room::Center, Segment::Named("permissions"), permissions);
            }
            return;
        }
        if selected == SettingsSection::Downloads {
            let mut empty = TextView("Optional downloads has no advanced settings.");
            cx.side(Segment::Named("advanced"), &mut empty);
            let mut parts = ShownParts {
                parts: &self.parts,
                search,
            };
            cx.place(Room::Center, Segment::Named("downloads"), &mut parts);
            return;
        }
        if selected == SettingsSection::ActionDefaults {
            let mut types = DefaultTypesView {
                rows: &self.defaults,
                search,
            };
            if let Some(form) = self.default_form.as_mut() {
                cx.side(Segment::Named("form"), form);
            } else {
                let mut empty = TextView("Select an action type");
                cx.side(Segment::Named("form"), &mut empty);
            }
            cx.place(Room::Center, Segment::Named("action-defaults"), &mut types);
            return;
        }
        let mut advanced = SettingsSectionFormView {
            group: selected.group(self.settings),
            search,
            advanced: true,
            panic: None,
            data: None,
        };
        cx.side(Segment::Named("advanced"), &mut advanced);
        let panic_setting = self.settings.runtime.panic_key.clone();
        let panic_row =
            if selected == SettingsSection::General && search.shows_part(PANIC_KEY_WORDS) {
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
            search,
            advanced: false,
            panic: panic_row,
            data: (selected == SettingsSection::Data).then_some((&self.data_tools, &self.update)),
        };
        cx.place(Room::Center, Segment::Named("basic"), &mut basic);
    }
}

/// Left: the sections' icons, and the list of them by name under the
/// settings search in the submenu of the magnifier.
pub struct SettingsSectionsView<'a> {
    pub names: &'a [String],
    pub sections: &'a [SettingsSection],
    pub selected: SettingsSection,
    pub query: &'a mut String,
    pub sort: &'a mut OwnSort,
    /// The Permissions nav row warns while a permission is missing.
    pub permissions_missing: bool,
}

impl View for SettingsSectionsView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let filters = !self.query.trim().is_empty();
        cx.bar_list("settings", filters, None, |cx| self.show_list(cx));
        cx.scroll_vertical(|cx| self.show_rows(cx));
    }
}

impl SettingsSectionsView<'_> {
    /// The sections under the settings search.
    fn show_list(&mut self, cx: &mut ShowCx<'_>) {
        let names = RefOption::named(self.names);
        cx.search_row("settings", &names, None, self.query, self.sort, None);
        if self.sections.is_empty() {
            cx.empty_list(self.query, "No settings");
            return;
        }
        cx.list_room(self.sections.len(), |cx| {
            if cx.scroll_vertical(|cx| self.show_rows(cx)) {
                cx.intent(Intent::Submenu(None));
            }
        });
    }

    /// The sections' rows, icons alone in the bar. Returns whether one was
    /// clicked.
    fn show_rows(&self, cx: &mut ShowCx<'_>) -> bool {
        let (mut any_focused, mut clicked) = (false, false);
        for section in self.sections {
            let mark =
                (*section == SettingsSection::Permissions && self.permissions_missing).then(|| {
                    ProblemMark::warning(
                        SettingsSection::Permissions.path(),
                        "Sqyre is missing a permission it needs",
                    )
                });
            let outcome = cx.marked_row(mark.as_ref(), |cx| {
                cx.icon_row_outcome(&section.icon(), section.label(), *section == self.selected)
            });
            any_focused |= outcome.focused;
            if outcome.clicked {
                cx.intent(Intent::Select(section.path()));
                clicked = true;
            }
        }
        if any_focused {
            let current = self.sections.iter().position(|s| *s == self.selected);
            if let Some(next) = cx.step_row(current, self.sections.len()) {
                cx.intent(Intent::Select(self.sections[next].path()));
            }
        }
        clicked
    }
}

/// Centre, Action defaults section: the action types.
pub struct DefaultTypesView<'a> {
    pub rows: &'a [ActionTypeRow],
    pub search: SectionSearch<'a>,
}

impl View for DefaultTypesView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.text("New actions of the selected type start with the settings on the right.");
        let rows = self.rows.iter().copied();
        let rows: Vec<ActionTypeRow> = rows
            .filter(|row| self.search.shows_type(row.action_type.label()))
            .collect();
        cx.scroll_vertical(|cx| {
            let (picked, away) = cx.action_type_list(&rows);
            if let Some(action_type) = picked {
                let row = SettingsSection::default_path(action_type);
                cx.intent(Intent::Select(row));
            } else if away {
                cx.intent(Intent::Deselect(SettingsSection::ActionDefaults.path()));
            }
        });
    }
}

/// Which of a value's fields a form of this page shows.
#[derive(Clone, Copy, Debug)]
enum FieldFilter<'a> {
    /// What a default holds of an action: all but its name.
    Default,
    Search(SectionSearch<'a>),
}

impl FieldFilter<'_> {
    fn shows(&self, spec: &FieldSpec) -> bool {
        match self {
            Self::Default => in_default(spec),
            Self::Search(search) => search.shows(spec),
        }
    }
}

/// The fields of a value that `filter` shows.
#[derive(Debug)]
struct ShownFields<'a> {
    fields: &'a mut dyn Visit,
    filter: FieldFilter<'a>,
}

fn in_default(spec: &FieldSpec) -> bool {
    !spec.is_name()
}

impl Visit for ShownFields<'_> {
    fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>)) {
        self.fields.visit(&mut |spec, field| {
            if self.filter.shows(spec) {
                visitor(spec, field);
            }
        });
    }

    fn visit_mut<'a>(&'a mut self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>)) {
        let filter = self.filter;
        self.fields.visit_mut(&mut |spec, field| {
            if filter.shows(spec) {
                visitor(spec, field);
            }
        });
    }

    fn ignores(&self, field: &FieldSpec) -> bool {
        self.fields.ignores(field)
    }

    /// What new values start with is what is edited here, so it is
    /// compared with Sqyre's own start.
    fn changed(&self, field: &FieldSpec, _: &NewValues) -> bool {
        self.fields.changed(field, NewValues::built_in())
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
pub struct DefaultFormView<'a> {
    pub action: &'a mut Action,
    /// It is something but blank.
    pub changed: bool,
}

impl SideView for DefaultFormView<'_> {
    /// The action type's icon.
    fn strip(&self) -> StripPicture {
        StripPicture::Icon(super::summary::icon_for(self.action))
    }
}

impl View for DefaultFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Self { action, changed } = self;
        let reset = cx.child_path(Segment::Field("default-reset"));
        cx.panel_foot(Segment::Field("actions"), |cx| {
            let icon = ActionIconSpec::Glyph(glyph::ERASER);
            if cx.icon_button_enabled(icon, "Reset to blank", *changed, "It is blank") {
                cx.intent(Intent::Edited(reset));
            }
        });
        cx.section_heading(action.action_type().label(), None, "", |_| {});
        let mut fields = ShownFields {
            fields: &mut action.kind,
            filter: FieldFilter::Default,
        };
        cx.scroll_vertical(|cx| cx.form(&mut fields));
    }
}

/// A plain line of text as a view (an empty panel's word).
pub struct TextView(pub &'static str);

impl SideView for TextView {
    /// The settings it stands in for.
    fn strip(&self) -> StripPicture {
        settings_strip()
    }
}

/// What a Settings form's strip shows.
fn settings_strip() -> StripPicture {
    StripPicture::Icon(super::PageKind::Settings.icon())
}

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
            cx.loading("Checking permissions…");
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
                let rows = self.rows.iter().enumerate();
                let rows = rows.filter(|(_, view)| view.row.section == section && shown(view.row));
                let show = |cx: &mut ShowCx<'_>, index: usize, view: &PermissionRowView<'_>| {
                    let row = view.row;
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
                };
                cx.list(|cx| {
                    for (index, view) in rows {
                        cx.row(|cx| show(cx, index, view));
                    }
                });
            }
        });
    }
}

/// One side (basic or advanced) of a settings section's form.
pub struct SettingsSectionFormView<'a> {
    pub group: &'a mut dyn sqyre_domain::Visit,
    pub search: SectionSearch<'a>,
    pub advanced: bool,
    pub panic: Option<PanicKeyRowView<'a>>,
    pub data: Option<(&'a DataToolsView, &'a UpdateView)>,
}

impl SideView for SettingsSectionFormView<'_> {
    fn strip(&self) -> StripPicture {
        settings_strip()
    }
}

impl View for SettingsSectionFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let search = self.search;
        let mut fields = ShownFields {
            fields: &mut *self.group,
            filter: FieldFilter::Search(search),
        };
        cx.scroll_vertical(|cx| {
            if self.advanced {
                cx.form_advanced(&mut fields);
                return;
            }
            if search.finds_only_advanced() {
                cx.text("What you searched for is in the advanced settings.");
            }
            let panic_key = [PANIC_KEY];
            let beside: &[&str] = if self.panic.is_some() {
                &panic_key
            } else {
                &[]
            };
            let names = cx.shared_names(beside, &fields, FormPart::Basic);
            cx.sharing(names, |cx| {
                cx.form_basic(&mut fields);
                if let Some(panic) = self.panic.as_mut() {
                    panic.show(cx);
                }
            });
            if let Some((data, update)) = self.data {
                if search.shows_part(DATA_TOOLS_WORDS) {
                    data.show(cx);
                }
                if search.shows_part(UPDATE_WORDS) {
                    update.show(cx);
                }
            }
        });
    }
}

/// Why a button is off.
const STOP_FIRST: &str = "Stop the run first";
const WAIT_FIRST: &str = "Wait for the one under way";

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

/// One optional part, as Optional downloads shows it.
pub struct PartRow {
    pub part: OptionalPart,
    pub installed: bool,
    /// What is being done to it.
    pub working: Option<&'static str>,
}

/// The Optional downloads section.
pub struct PartsView {
    pub rows: Vec<PartRow>,
    /// A file is being picked or put in place.
    pub adding: bool,
    /// Something is under way, here or for a row.
    pub busy: bool,
    pub running: bool,
}

/// What it shows for a search.
struct ShownParts<'a> {
    parts: &'a PartsView,
    search: SectionSearch<'a>,
}

impl PartRow {
    /// What it is for.
    fn about(&self) -> &'static str {
        match self.part {
            OptionalPart::TextRecognition => "Lets OCR actions read text on the screen. 12 MB.",
            OptionalPart::ColourEmojis => "Draws the emojis in names in their own colours. 5 MB.",
        }
    }
}

impl View for ShownParts<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let parts = self.parts;
        let busy = parts.busy.then_some(WAIT_FIRST);
        let running = parts.running.then_some(STOP_FIRST);
        cx.scroll_vertical(|cx| {
            cx.section_heading(SettingsSection::Downloads.label(), None, "", |_| {});
            for row in &parts.rows {
                if !self.search.shows_part(words(row.part)) {
                    continue;
                }
                cx.group_heading(label(row.part));
                cx.text(row.about());
                match row.working {
                    Some(working) => cx.loading(working),
                    None if row.installed => cx.text("Installed"),
                    None => cx.text("Not installed"),
                }
                let name = label(row.part);
                if row.installed {
                    let (icon, text) = (glyph::TRASH, format!("Remove {name}"));
                    let press = PartPress::Remove(row.part);
                    tool_button(cx, icon, &text, running.or(busy), press.field());
                } else {
                    let (icon, text) = (glyph::DOWNLOAD_SIMPLE, format!("Install {name}"));
                    let press = PartPress::Install(row.part);
                    tool_button(cx, icon, &text, busy, press.field());
                }
            }
            cx.group_heading("Without a network");
            cx.text("Download the files on another computer and add them here, one at a time. The README lists them.");
            if parts.adding {
                cx.loading("Adding a file…");
            }
            let field = PartPress::AddFile.field();
            tool_button(cx, glyph::FOLDER_OPEN, "Add a downloaded file", busy, field);
        });
    }
}

/// The Data section's part about updates.
pub struct UpdateView {
    /// The version that is running.
    pub version: &'static str,
    pub status: String,
    /// Looking for an update, or installing one, is under way.
    pub working: bool,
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
        if self.working {
            cx.loading(&self.status);
        } else {
            cx.text(&self.status);
        }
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
                let running = self.running.then_some(STOP_FIRST);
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
    /// The backup, or the dialog of this section's, that is under way.
    pub busy: Option<&'static str>,
    pub running: bool,
}

impl DataToolsView {
    fn show(&self, cx: &mut ShowCx<'_>) {
        let busy = self.busy.map(|_| WAIT_FIRST);
        let running = self.running.then_some(STOP_FIRST);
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
        match self.busy {
            Some(busy) => cx.loading(busy),
            None => cx.text(&self.last_backup),
        }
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

/// The name of the panic key's field.
const PANIC_KEY: &str = "Panic key";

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
        cx.field_pair(PANIC_KEY, "", |cx| {
            cx.text(match &self.setting {
                None => "N/A",
                Some(sqyre_persist::PanicKey::Key(key)) => key.as_str(),
                Some(sqyre_persist::PanicKey::Unknown(word)) => word,
            });
            if *self.capturing {
                let current = self.captured.as_deref().unwrap_or("");
                if let Some(wire) = cx.key_choice(PANIC_KEY, current, 2) {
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
                cx.space_before_last(1 + usize::from(self.setting.is_some()));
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
