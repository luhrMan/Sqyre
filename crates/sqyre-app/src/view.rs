//! The Macros page view types (the slice): root, toolbar, status,
//! macro list, action tree with rename, and the selected action's
//! form. View types carry only borrowed state and cached derived
//! data; every mutation goes out as an intent.

use sqyre_domain::{
    kind, Action, ActionKind, Atlas, AtlasTarget, ColorSource, Condition, Count, EntityId,
    EntityKind, FieldRef, FieldSpec, Item, LoopJumpMode, MacroMeta, MatchMode, NameKey,
    OverlayButton, PressInput, PressState, ProgramEntityKind, ProgramMeta, RepeatMode, ScalarValue,
    Show, TreeNodeRef, Visit, WaitTilFoundConfig, EMPTY_NOT_SET,
};
use sqyre_persist::{Draft, UndoState};
use sqyre_theme::Space;
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, ButtonIcon, Command, GroupedListRow, GroupedMenu,
    ImageView, ImageViewState, Intent, MaskEditor, Path, PointEditor, ProcessIconView, RefOption,
    SearchAreaEditor, Segment, ShowCx, SortDir, TreeNode, TreeRow, View, WindowPickerView,
};

/// The root value: toolbar, status line, and the current page.
#[derive(View)]
pub struct SqyreRoot<'a> {
    #[field(place = Toolbar)]
    pub toolbar: ToolbarView<'a>,
    #[field(place = Status)]
    pub status: StatusView<'a>,
    pub page: PageView<'a>,
}

#[derive(View)]
pub enum PageView<'a> {
    Macros(Box<MacroPageView<'a>>),
    Data(Box<DataPageView<'a>>),
    Settings(SettingsPageView<'a>),
}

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
        cx.text("Panic key");
        match &self.setting {
            None => {
                cx.text("N/A");
            }
            Some(sqyre_persist::PanicKey::Key(key)) => {
                cx.text(key.as_str());
            }
            Some(sqyre_persist::PanicKey::Unknown(word)) => {
                cx.text(&format!(
                    "Unknown key {word:?}: record a key or turn it off"
                ));
            }
        }
        if *self.capturing {
            cx.text("Choose the panic key");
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
            cx.horizontal(|cx| {
                if cx.record_button("Record key", true, "") {
                    *self.capturing = true;
                }
                if self.setting.is_some() && cx.icon_button(ButtonIcon::Glyph(glyph::X), "Turn off")
                {
                    let path = cx.child_path(Segment::Field("panic-off"));
                    cx.intent(Intent::Edited(path));
                }
            });
        }
    }
}

/// One primary page. A variant exists only once its page has landed;
/// the toolbar shows a tab for each landed page, in `shell.md`
/// order (Macros, Data Editor, Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Macros,
    Data,
    Settings,
}

impl PageKind {
    /// The pages that have landed, in tab order.
    pub const LANDED: &'static [PageKind] = &[PageKind::Macros, PageKind::Data, PageKind::Settings];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            PageKind::Macros => "Macros",
            PageKind::Data => "Data Editor",
            PageKind::Settings => "Settings",
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ButtonIcon {
        match self {
            PageKind::Macros => ButtonIcon::Glyph(glyph::HOUSE),
            PageKind::Data => ButtonIcon::Glyph(glyph::DATABASE),
            PageKind::Settings => ButtonIcon::Glyph(glyph::GEAR),
        }
    }

    /// The page's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            PageKind::Macros => "page-macros",
            PageKind::Data => "page-data",
            PageKind::Settings => "page-settings",
        })
    }

    /// The landed page a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<PageKind> {
        match name {
            "page-macros" => Some(PageKind::Macros),
            "page-data" => Some(PageKind::Data),
            "page-settings" => Some(PageKind::Settings),
            _ => None,
        }
    }
}

/// Page tabs, Run/Stop and Undo/Redo, from the toolbar.
pub struct ToolbarView<'a> {
    /// Landed pages, in tab order.
    pub pages: &'a [PageKind],
    /// The page showing now.
    pub current: PageKind,
    pub selected_macro: Option<Path>,
    pub running_macro: Option<String>,
    pub can_run: bool,
    pub undo: UndoState,
    /// Whether the left panel shows (its toggle's label and the
    /// saved setting move together, `shell.md`).
    pub left_open: bool,
    /// Whether the right panel shows.
    pub right_open: bool,
}

impl View for ToolbarView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            // The brand shield opens the command palette: the
            // toolbar's first button, top-left (`shell.md`).
            if cx.brand_button(self.running_macro.is_some()) {
                cx.intent(Intent::Open(palette_path()));
            }
            for page in self.pages {
                if cx.tab_button(page.icon(), page.label(), *page == self.current) {
                    cx.intent(Intent::Select(page.path()));
                }
            }
            // Button areas (`layout.md`): navigation, then the
            // run cluster, then panel/undo chrome — spaced
            // clusters, never one undifferentiated row.
            cx.space(Space::Lg);
            if let Some(name) = &self.running_macro {
                let path = self.selected_macro.clone().unwrap_or_else(Path::root);
                if cx.icon_button(ButtonIcon::Glyph(glyph::STOP), "Stop") {
                    cx.intent(Intent::Run(path, Command::StopRun));
                }
                cx.text(&format!("Running {name}"));
            } else {
                let tip = "Select a runnable macro";
                if cx.icon_button_enabled(ButtonIcon::Glyph(glyph::PLAY), "Run", self.can_run, tip)
                {
                    if let Some(path) = &self.selected_macro {
                        cx.intent(Intent::Run(path.clone(), Command::RunMacro));
                    }
                }
            }
            cx.space(Space::Lg);
            let left_label = if self.left_open {
                "Hide left panel"
            } else {
                "Show left panel"
            };
            if cx.icon_button(ButtonIcon::Painted(ActionIconSpec::PanelLeft), left_label) {
                cx.intent(Intent::Edited(
                    Path::root().child(Segment::Field("left-panel-toggle")),
                ));
            }
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::ARROW_COUNTER_CLOCKWISE),
                "Undo",
                self.undo.can_undo,
                "",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::Undo));
            }
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::ARROW_CLOCKWISE),
                "Redo",
                self.undo.can_redo,
                "",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::Redo));
            }
            let right_label = if self.right_open {
                "Hide right panel"
            } else {
                "Show right panel"
            };
            if cx.icon_button(ButtonIcon::Painted(ActionIconSpec::PanelRight), right_label) {
                cx.intent(Intent::Edited(
                    Path::root().child(Segment::Field("right-panel-toggle")),
                ));
            }
        });
    }
}

/// The one status line: problem counts, newest first. A new
/// problem pops its tooltip once (I17); warnings dismiss here,
/// errors stay while their cause holds.
pub struct StatusView<'a> {
    pub errors: usize,
    pub warnings: usize,
    /// The newest problem's message.
    pub first: String,
    pub newest_since: u64,
    pub seen_since: &'a mut u64,
}

impl View for StatusView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if self.errors > 0 {
            let first = self.first.clone();
            cx.show_problem_once(self.newest_since, self.seen_since, &first);
            cx.text(&format!("⚠ {} problem(s): {first}", self.errors));
        } else if self.warnings > 0 {
            let first = self.first.clone();
            cx.show_problem_once(self.newest_since, self.seen_since, &first);
            let warnings = self.warnings;
            cx.horizontal(|cx| {
                cx.text(&format!("{warnings} warning(s)"));
                if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Dismiss warnings") {
                    cx.intent(Intent::Run(Path::root(), Command::DismissWarnings));
                }
            });
        }
    }
}

/// What the macro page's middle shows (`shell.md`): one of the
/// centre views, switched at the left panel's foot. A kind exists
/// only once its view has landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroCenterKind {
    Tree,
    Variables,
    AiBuilder,
    YamlBuilder,
}

impl MacroCenterKind {
    /// Landed centre views, in tab order.
    pub const LANDED: &'static [MacroCenterKind] = &[
        MacroCenterKind::Tree,
        MacroCenterKind::Variables,
        MacroCenterKind::AiBuilder,
        MacroCenterKind::YamlBuilder,
    ];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            MacroCenterKind::Tree => "Macro tree",
            MacroCenterKind::Variables => "Variables",
            MacroCenterKind::AiBuilder => "AI Macro Builder",
            MacroCenterKind::YamlBuilder => "YAML Macro Builder",
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ButtonIcon {
        match self {
            MacroCenterKind::Tree => ButtonIcon::Glyph(glyph::TREE_STRUCTURE),
            MacroCenterKind::Variables => ButtonIcon::Glyph(glyph::BRACKETS_SQUARE),
            MacroCenterKind::AiBuilder => ButtonIcon::Glyph(glyph::SPARKLE),
            MacroCenterKind::YamlBuilder => ButtonIcon::Glyph(glyph::BRACKETS_CURLY),
        }
    }

    /// The view's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            MacroCenterKind::Tree => "macro-view-tree",
            MacroCenterKind::Variables => "macro-view-variables",
            MacroCenterKind::AiBuilder => "macro-view-ai",
            MacroCenterKind::YamlBuilder => "macro-view-yaml",
        })
    }

    /// The landed centre view a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<MacroCenterKind> {
        match name {
            "macro-view-tree" => Some(MacroCenterKind::Tree),
            "macro-view-variables" => Some(MacroCenterKind::Variables),
            "macro-view-ai" => Some(MacroCenterKind::AiBuilder),
            "macro-view-yaml" => Some(MacroCenterKind::YamlBuilder),
            _ => None,
        }
    }
}

/// The path a variable is commanded at.
pub fn variable_path(id: EntityId<kind::Variable>) -> Path {
    Path::root().child(Segment::Variable(id))
}

/// The Macros page: list left, tree centre, the selected thing's
/// form right. Field order is reading order only; the derive shows
/// placed fields in panel-safe order (centre last).
#[derive(View)]
pub struct MacroPageView<'a> {
    #[field(place = Left)]
    pub list: MacroListView<'a>,
    #[field(place = Center)]
    pub center: MacroCenterView<'a>,
    #[field(place = Right)]
    pub form: RightFormView<'a>,
}

/// Right: the selected action's form, or — in
/// the Variables view — the selected declared variable's form.
#[derive(View)]
pub enum RightFormView<'a> {
    Action(ActionFormView<'a>),
    Variable(VariableFormView<'a>),
    /// A reference field's picker, its selected part (`shell.md`):
    /// shown in place of the form while it is open; picking or
    /// closing it shows the form again.
    RefPicker(RefPickerView),
}

/// One reference field's picker, in the right panel: its options
/// as rows (name order, the current value selected), its field
/// label as the group title. Picking reports the choice by index
/// under the field's path and closes back to the form; the app
/// writes the wire text into the draft when it applies that.
pub struct RefPickerView {
    pub label: &'static str,
    pub current: String,
    pub options: Vec<RefOption>,
    pub path: Path,
}

impl View for RefPickerView {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let path = self.path.clone();
        cx.panel_foot(Segment::Field("actions"), |cx| {
            if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Close picker") {
                cx.intent(Intent::Close(path));
            }
        });
        cx.group_heading(self.label);
        let current = &self.current;
        let mut picked: Option<usize> = None;
        let options = &self.options;
        // Scrolls the current option into view (lists.md); its
        // arrow step is not applied — a pick here is a click or
        // Enter on a row, never an arrow (that would pick and
        // close the picker mid-browse).
        let _step = cx.virtual_rows(
            options.len(),
            options.iter().position(|option| option.wire == *current),
            |cx, index| {
                let option = &options[index];
                let outcome = cx.selectable_row_with_icon_outcome(
                    &option.label,
                    option.wire == *current,
                    option.saved_icon.as_deref(),
                );
                if outcome.clicked {
                    picked = Some(index);
                }
                outcome.focused
            },
        );
        if let Some(index) = picked {
            let path = self.path.child(Segment::Index(index));
            cx.intent(Intent::Edited(path));
            cx.intent(Intent::Close(self.path.clone()));
        }
    }
}

/// One display row of the macro list, grouped by tag path
/// (`lists.md`): a group header, a loaded macro, or a macro that
/// does not load (in the trailing Untagged group). Every row of a
/// group is listed, collapsed or not — the tree view hides a
/// closed group's subtree — and leaves carry their depth, so the
/// nesting shows on the rows themselves.
#[derive(Clone, Debug, PartialEq)]
pub enum MacroListRow {
    Group {
        /// Joined lower-cased segment keys: the group's identity.
        key: String,
        /// The segment's display spelling (the one that sorts first).
        label: String,
        depth: usize,
        /// Macros in this group, subgroups included.
        count: usize,
        collapsed: bool,
        /// Saved icons of the programs whose name-or-tag path is
        /// this group, leading its header (`lists.md`).
        icons: Vec<std::sync::Arc<[u8]>>,
    },
    Macro {
        id: EntityId<kind::Macro>,
        name: String,
        runnable: bool,
        problem: bool,
        depth: usize,
    },
    Broken {
        name: String,
        depth: usize,
    },
}

/// One macro-list node's identity for the grouped tree view: a
/// tag-path group by its joined key, a loaded macro by id, a
/// macro that does not load by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MacroListNode {
    Group(String),
    Macro(EntityId<kind::Macro>),
    Broken(String),
}

pub struct MacroListView<'a> {
    /// Display rows, filtered, grouped and sorted by the app.
    pub macros: &'a [MacroListRow],
    pub selected: Option<EntityId<kind::Macro>>,
    /// The broken macro selected by name, if any.
    pub selected_broken: Option<&'a str>,
    pub query: &'a mut String,
    pub sort: &'a mut sqyre_ui::SortDir,
    /// Groups collapsed for this session, by joined segment keys.
    pub collapsed: &'a mut std::collections::HashSet<String>,
    /// The centre view showing now (the left panel foot's tabs).
    pub macro_view: MacroCenterKind,
}

impl View for MacroListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // The view-switch tabs are this panel's pinned foot
        // (`layout.md`): reserved before the list scrolls.
        self.show_view_tabs(cx);
        // The grouped list's expand/collapse-all toggle
        // (lists.md): shown only when a group row stands, labelled
        // by whether any group is closed in the rows as derived.
        let any_collapsed = self.macros.iter().any(|row| {
            matches!(
                row,
                MacroListRow::Group {
                    collapsed: true,
                    ..
                }
            )
        });
        let has_groups = self
            .macros
            .iter()
            .any(|row| matches!(row, MacroListRow::Group { .. }));
        let outcome = cx.search_row(
            "macros",
            Some(Command::New),
            self.query,
            Some(self.sort),
            has_groups.then_some(any_collapsed),
        );
        if outcome.expand_clicked {
            if any_collapsed {
                self.collapsed.clear();
            } else {
                self.collapsed.clear();
                self.collapsed
                    .extend(self.macros.iter().filter_map(|row| match row {
                        MacroListRow::Group { key, .. } => Some(key.clone()),
                        MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
                    }));
            }
            let path = cx.child_path(Segment::Field("groups"));
            cx.intent(Intent::Edited(path));
        }
        let macros = self.macros;
        let selected = self.selected;
        let selected_broken = self.selected_broken;
        if macros.is_empty() {
            if self.query.trim().is_empty() {
                cx.text("No macros yet");
            } else {
                cx.text(&format!("No match for \"{}\"", self.query.trim()));
            }
            return;
        }
        // The grouped tree view (`lists.md`, the one tree view):
        // tag groups are its dirs, macros its leaves, each leaf at
        // its group's depth. An unrunnable macro carries the
        // problem mark beside a macro with a problem (I17).
        let grouped: Vec<GroupedListRow<MacroListNode>> = macros
            .iter()
            .map(|row| match row {
                MacroListRow::Group {
                    key,
                    label,
                    depth,
                    count,
                    collapsed,
                    icons,
                } => GroupedListRow {
                    id: MacroListNode::Group(key.clone()),
                    depth: *depth,
                    label: format!("{label} ({count})"),
                    group: true,
                    open: !collapsed,
                    problem: false,
                    menu: None,
                    icons: icons.clone(),
                },
                MacroListRow::Macro {
                    id,
                    name,
                    runnable,
                    problem,
                    depth,
                } => GroupedListRow {
                    id: MacroListNode::Macro(*id),
                    depth: *depth,
                    label: name.clone(),
                    group: false,
                    open: true,
                    problem: *problem || !*runnable,
                    menu: Some(GroupedMenu {
                        path: Path::macro_(*id),
                        kind: EntityKind::Macro,
                    }),
                    icons: Vec::new(),
                },
                MacroListRow::Broken { name, depth } => GroupedListRow {
                    id: MacroListNode::Broken(name.clone()),
                    depth: *depth,
                    label: name.clone(),
                    group: false,
                    open: true,
                    problem: true,
                    menu: None,
                    icons: Vec::new(),
                },
            })
            .collect();
        let selected_node = match (selected, selected_broken) {
            (Some(id), _) => Some(MacroListNode::Macro(id)),
            (None, Some(name)) => Some(MacroListNode::Broken(name.to_string())),
            (None, None) => None,
        };
        let outcome = cx.grouped_rows(&grouped, selected_node);
        // A group toggled (its closer, or a click on the header):
        // the session collapse flips and the rows it derives from
        // are recomputed (the `group` edit).
        let mut toggled_any = false;
        for node in &outcome.toggled {
            if let MacroListNode::Group(key) = node {
                if !self.collapsed.remove(key) {
                    self.collapsed.insert(key.clone());
                }
                toggled_any = true;
            }
        }
        if toggled_any {
            let path = cx.child_path(Segment::Field("group"));
            cx.intent(Intent::Edited(path));
        }
        if let Some(node) = outcome.selected {
            match node {
                MacroListNode::Macro(id) => {
                    cx.intent(Intent::Select(Path::macro_(id)));
                }
                MacroListNode::Broken(name) => {
                    let index = macros.iter().position(
                        |row| matches!(row, MacroListRow::Broken { name: n, .. } if *n == name),
                    );
                    if let Some(index) = index {
                        let path = cx.child_path(Segment::Index(index));
                        cx.intent(Intent::Select(path));
                    }
                }
                MacroListNode::Group(_) => {}
            }
        }
    }
}

impl MacroListView<'_> {
    /// The centre-view tabs at the left panel's pinned foot
    /// (`shell.md`): icon buttons in landed order, the showing
    /// one selected, always visible (`layout.md`).
    fn show_view_tabs(&mut self, cx: &mut ShowCx<'_>) {
        cx.panel_foot(Segment::Field("foot"), |cx| {
            cx.horizontal(|cx| {
                for kind in MacroCenterKind::LANDED {
                    if cx.tab_button(kind.icon(), kind.label(), *kind == self.macro_view) {
                        cx.intent(Intent::Select(kind.path()));
                    }
                }
            });
        });
    }
}

/// The path a broken macro is commanded at (its only command is Delete).
pub fn broken_path() -> Path {
    Path::root().child(Segment::Field("broken"))
}

/// Centre: the selected macro's name row, then its
/// action tree — or, for a macro that does not load, why not and
/// its one command.
pub struct MacroCenterView<'a> {
    pub rows: &'a [TreeRow],
    pub selected_action: Option<EntityId<kind::Action>>,
    pub macro_path: Path,
    pub rename_text: &'a mut String,
    /// Whether Rename may run (the app's enablement table).
    pub rename_enabled: bool,
    /// A delete awaiting confirmation: its path and prompt message.
    pub confirm_delete: Option<(Path, String)>,
    /// A selected macro that does not load: its name and load error.
    pub broken: Option<(String, String)>,
    /// Whether deleting the broken macro may run.
    pub broken_delete_enabled: bool,
    /// The open popup of the bottom toolbar, if any.
    pub popup: &'a mut Option<TreePopup>,
    /// The macro's settings, which those popups edit.
    pub meta: Option<&'a mut Draft<MacroMeta>>,
    pub meta_dirty: bool,
    /// Which centre view shows now.
    pub view: MacroCenterKind,
    /// The Variables view's centre content.
    pub variables: VariablesCenterView<'a>,
    /// The YAML Builder's centre content.
    pub yaml: YamlBuilderView<'a>,
    /// The AI Builder's centre content.
    pub ai: AiBuilderView<'a>,
    /// While recording: how many events were captured so far.
    pub recording_events: Option<usize>,
}

/// Centre, AI Macro Builder view: describe the macro, generate a
/// prompt to paste into any AI tool, then paste its YAML back and
/// import it. Generate/Import arrive as `Edited` at their fields.
pub struct AiBuilderView<'a> {
    pub draft: &'a mut String,
    pub prompt: &'a str,
    pub import: &'a mut String,
}

impl View for AiBuilderView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.text("Describe the macro");
        if cx.multiline_at_completion("Describe the macro", self.draft, 6) {
            let path = cx.child_path(Segment::Field("ai-draft"));
            cx.intent(Intent::Edited(path));
        }
        if cx.icon_button_enabled(
            ButtonIcon::Glyph(glyph::SPARKLE),
            "Generate prompt",
            !self.draft.trim().is_empty(),
            "",
        ) {
            let path = cx.child_path(Segment::Field("ai-generate"));
            cx.intent(Intent::Edited(path));
        }
        cx.text("Generated prompt");
        cx.multiline_view("Generated prompt", self.prompt, 10);
        cx.text("Import AI response");
        cx.text("Paste the YAML macro returned by the AI.");
        if cx.multiline_edit("Import AI response", self.import, 8) {
            let path = cx.child_path(Segment::Field("ai-import-text"));
            cx.intent(Intent::Edited(path));
        }
        if cx.icon_button_kind(
            ButtonIcon::Glyph(glyph::PLUS),
            "Import",
            sqyre_ui::ButtonKind::Create,
            !self.import.trim().is_empty(),
            "",
        ) {
            let path = cx.child_path(Segment::Field("ai-import"));
            cx.intent(Intent::Edited(path));
        }
    }
}

/// Centre, YAML Builder view: the selected macro's YAML as a
/// document (or a blank one to import), Apply/Import through the
/// same Save command the strips emit.
pub struct YamlBuilderView<'a> {
    pub text: &'a mut String,
    /// Where Save is commanded (the macro, the broken macro, root).
    pub apply_path: Path,
    pub apply_label: &'static str,
    pub can_apply: bool,
}

impl View for YamlBuilderView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.text("Macro YAML");
        if cx.multiline_at_completion("Macro YAML", self.text, 12) {
            let path = cx.child_path(Segment::Field("yaml"));
            cx.intent(Intent::Edited(path));
        }
        if cx.icon_button_enabled(
            ButtonIcon::Glyph(glyph::CHECK),
            self.apply_label,
            self.can_apply,
            "Nothing changed, or the library is read-only",
        ) {
            cx.intent(Intent::Run(self.apply_path.clone(), Command::Save));
        }
    }
}

/// One declared variable in the Variables view.
#[derive(Clone, Debug)]
pub struct VariableRow {
    pub id: EntityId<kind::Variable>,
    pub name: String,
    /// Its declared type's label ("Auto", "Text" or "Number").
    pub kind_label: String,
    /// Its starting value cannot be used (Number check).
    pub problem: bool,
}

/// Centre, Variables view: declared variables (selectable), then
/// the runtime values a run publishes, then the built-ins — each
/// its own list, in that order (`shell.md` Variables).
pub struct VariablesCenterView<'a> {
    pub declared: &'a [VariableRow],
    pub selected: Option<EntityId<kind::Variable>>,
    /// Live `(name, value)` pairs from the running macro.
    pub runtime: &'a [(String, String)],
    /// Built-ins as `name — description` rows.
    pub builtins: &'a [(String, &'a str)],
}

impl View for VariablesCenterView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.text("Declared");
        if self.declared.is_empty() {
            cx.text("No declared variables");
        }
        for row in self.declared {
            let label = if row.problem {
                format!("{}: {} ⚠", row.name, row.kind_label)
            } else {
                format!("{}: {}", row.name, row.kind_label)
            };
            if cx.selectable_row(&label, Some(row.id) == self.selected) {
                cx.intent(Intent::Select(variable_path(row.id)));
            }
        }
        cx.text("Runtime");
        if self.runtime.is_empty() {
            cx.text("No runtime variables");
        }
        for (name, value) in self.runtime {
            cx.text(&format!("{name} = {value}"));
        }
        cx.text("Built-ins");
        for (name, description) in self.builtins {
            cx.text(&format!("{name} — {description}"));
        }
    }
}

/// Right, Variables view: the selected declared variable's form
/// over its draft, with the Save/Revert strip naming what it saves.
pub struct VariableFormView<'a> {
    pub draft: Option<&'a mut Draft<sqyre_domain::VariableDecl>>,
    pub variable_id: Option<EntityId<kind::Variable>>,
    pub dirty: bool,
}

impl View for VariableFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Some(draft) = self.draft.as_deref_mut() else {
            cx.text("Select a variable");
            return;
        };
        let Some(id) = self.variable_id else {
            cx.text("Select a variable");
            return;
        };
        let path = variable_path(id);
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "variable", dirty);
        });
        cx.scroll_vertical(|cx| cx.form(&mut draft.value));
    }
}

/// The popups on the action tree's bottom toolbar (`shell.md`), at
/// most one open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreePopup {
    AddAction,
    Delays,
    Hotkey,
    Tags,
}

impl TreePopup {
    /// The macro settings popups, in toolbar order, each with the
    /// section of the macro's settings it edits.
    const SETTINGS: [(TreePopup, &'static str); 3] = [
        (TreePopup::Delays, "Delays"),
        (TreePopup::Hotkey, "Trigger"),
        (TreePopup::Tags, "Grouping"),
    ];

    /// The button's name.
    fn label(self) -> &'static str {
        match self {
            TreePopup::AddAction => "Add action",
            TreePopup::Delays => "Delays",
            TreePopup::Hotkey => "Hotkey",
            TreePopup::Tags => "Tags",
        }
    }

    fn icon(self) -> ButtonIcon {
        ButtonIcon::Glyph(match self {
            TreePopup::AddAction => glyph::PLUS,
            TreePopup::Delays => glyph::TIMER,
            TreePopup::Hotkey => glyph::COMMAND,
            TreePopup::Tags => glyph::TAG,
        })
    }

    fn kind(self) -> sqyre_ui::ButtonKind {
        match self {
            TreePopup::AddAction => sqyre_ui::ButtonKind::Create,
            TreePopup::Delays | TreePopup::Hotkey | TreePopup::Tags => {
                sqyre_ui::ButtonKind::Neutral
            }
        }
    }

    /// The button at `path` and, while it is the `open` one, its popup.
    fn show(
        self,
        cx: &mut ShowCx<'_>,
        path: &Path,
        open: &mut Option<TreePopup>,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let was = *open == Some(self);
        let mut now = was;
        cx.popup_button(
            path,
            self.icon(),
            self.label(),
            self.kind(),
            &mut now,
            contents,
        );
        if now != was {
            *open = now.then_some(self);
        }
    }
}

/// The path the macro's settings are edited at: below it, the section
/// a popup shows, then its fields.
pub fn macro_settings_path() -> Path {
    Path::named("macro-settings")
}

impl View for MacroCenterView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if let Some(events) = self.recording_events {
            let message = format!("Recording… {events} events captured");
            if cx.recorder_prompt(&message) {
                let path = cx.child_path(Segment::Field("record-stop"));
                cx.intent(Intent::Edited(path));
            }
            return;
        }
        if self.view == MacroCenterKind::YamlBuilder {
            cx.scroll_vertical(|cx| self.yaml.show(cx));
            return;
        }
        if self.view == MacroCenterKind::AiBuilder {
            cx.scroll_vertical(|cx| self.ai.show(cx));
            return;
        }
        if let Some((name, error)) = &self.broken {
            cx.text(&format!("{name} does not load"));
            cx.text(error);
            if cx.icon_button_kind(
                ButtonIcon::Glyph(glyph::TRASH),
                "Delete",
                sqyre_ui::ButtonKind::Danger,
                self.broken_delete_enabled,
                "A macro is running, or the library is read-only",
            ) {
                cx.intent(Intent::Run(broken_path(), Command::Delete));
            }
            if let Some((path, message)) = &self.confirm_delete {
                cx.confirm_prompt(
                    path,
                    message,
                    "Delete",
                    ButtonIcon::Glyph(glyph::TRASH),
                    sqyre_ui::ButtonKind::Danger,
                );
            }
            return;
        }
        let macro_path = self.macro_path.clone();
        cx.horizontal(|cx| {
            cx.text("Name:");
            if cx.text_edit("Macro name", &mut *self.rename_text, 2) {
                cx.intent(Intent::Edited(macro_path.clone()));
            }
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::PENCIL),
                "Rename",
                self.rename_enabled,
                "A macro is running, or the library is read-only",
            ) {
                cx.intent(Intent::Run(macro_path.clone(), Command::Rename));
            }
        });
        if let Some((path, message)) = &self.confirm_delete {
            cx.confirm_prompt(
                path,
                message,
                "Delete",
                ButtonIcon::Glyph(glyph::TRASH),
                sqyre_ui::ButtonKind::Danger,
            );
        }
        if self.view == MacroCenterKind::Variables {
            cx.scroll_vertical(|cx| self.variables.show(cx));
            return;
        }
        // The tree's own button area (`layout.md`): pinned at
        // the centre's foot, shown before the tree's scroll
        // area fills the panel, so Add/Record are always
        // visible. Its popups open over the tree.
        if !macro_path.is_root() {
            let popup = &mut *self.popup;
            let meta = &mut self.meta;
            let dirty = self.meta_dirty;
            let base = match self.selected_action {
                Some(id) => Path::action(id),
                None => macro_path.clone(),
            };
            cx.panel_foot(Segment::Field("tree-actions"), |cx| {
                cx.horizontal(|cx| {
                    let mut picked = false;
                    let add = cx.child_path(Segment::Field("add-action"));
                    TreePopup::AddAction.show(cx, &add, popup, |cx| {
                        cx.horizontal_wrapped(|cx| {
                            for meta in sqyre_domain::action_type_table() {
                                let icon =
                                    ButtonIcon::Painted(ActionIconSpec::for_type(meta.action_type));
                                if cx.icon_button(icon, meta.label) {
                                    let path = base.child(Segment::Named(meta.label));
                                    cx.intent(Intent::Run(path, Command::New));
                                    picked = true;
                                }
                            }
                        });
                    });
                    if picked {
                        *popup = None;
                    }
                    if cx.record_button("Record", true, "") {
                        let path = cx.child_path(Segment::Field("record-start"));
                        cx.intent(Intent::Edited(path));
                    }
                    cx.space(Space::Lg);
                    if let Some(draft) = meta {
                        for (setting, section) in TreePopup::SETTINGS {
                            let id = macro_settings_path().child(Segment::Named(section));
                            setting.show(cx, &id, popup, |cx| {
                                cx.form_section(&mut draft.value, section);
                                cx.update_strip(&macro_path, "macro", dirty);
                            });
                        }
                    }
                });
            });
        }
        let rows = self.rows;
        let selected = self.selected_action;
        let outcome = cx.tree_view(rows, selected);
        if let Some(id) = outcome.selected {
            // The selected one too: its form may stand behind the
            // macro's settings (`shell.md`).
            cx.intent(Intent::Select(Path::action(id)));
        }
        if let Some(moved) = outcome.moved {
            cx.intent(Intent::MoveAction(moved));
        }
        if let Some(moved) = outcome.kbd_move {
            // The keyboard twin of a drag: the same Move command the
            // dispatch gates and applies everywhere else.
            let direction = match moved.slot {
                sqyre_domain::InsertSlot::Before(_) => "move-up",
                _ => "move-down",
            };
            let path = Path::action(moved.source).child(Segment::Field(direction));
            cx.intent(Intent::Run(path, Command::Move));
        }
        if let Some(pick) = outcome.menu {
            match pick {
                sqyre_ui::TreeMenuPick::Edit(id) => {
                    cx.intent(Intent::Select(Path::action(id)));
                }
                sqyre_ui::TreeMenuPick::AddElse(id) => {
                    let path = Path::action(id).child(Segment::Field("add-else"));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::TreeMenuPick::ToggleDisabled(id) => {
                    let path = Path::action(id).child(Segment::Field("toggle-disabled"));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::TreeMenuPick::HideElse(id) => {
                    let path = Path::action(id).child(Segment::Field("hide-else"));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::TreeMenuPick::Delete(id) => {
                    cx.intent(Intent::Run(Path::action(id), Command::Delete));
                }
            }
        }
    }
}

/// Right: the selected action's form over its draft, with the
/// Save/Revert strip naming what it saves.
pub struct ActionFormView<'a> {
    pub draft: Option<&'a mut Draft<Action>>,
    pub action_id: Option<EntityId<kind::Action>>,
    pub dirty: bool,
}

impl View for ActionFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Some(draft) = self.draft.as_deref_mut() else {
            cx.text("Select an action");
            return;
        };
        let Some(id) = self.action_id else {
            cx.text("Select an action");
            return;
        };
        let path = Path::action(id);
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.horizontal(|cx| {
                cx.update_strip(&path, "action", dirty);
                if cx.icon_button(ButtonIcon::Glyph(glyph::LIST_BULLETS), "Logs") {
                    cx.intent(Intent::Open(path.child(Segment::Named("logs"))));
                }
            });
        });
        cx.scroll_vertical(|cx| cx.action_form(&mut draft.value));
    }
}

/// The command palette's path: its `Open`/`Close` and its picks
/// (`Index` into the shown rows) and search (`Field("search")`).
pub fn palette_path() -> Path {
    Path::named("palette")
}

/// The hotkey chooser's path; a pick is its `Index` into the
/// chooser rows.
pub fn chooser_path() -> Path {
    Path::named("chooser")
}

/// The key recorder prompt's path; its Save/Cancel are its
/// `key-record-save` / `key-record-cancel` fields.
pub fn key_recorder_path() -> Path {
    Path::named("key-recorder")
}

/// The run Prompt's path (its Confirm/Close).
pub fn run_prompt_path() -> Path {
    Path::named("run-prompt")
}

/// The rename-onto-a-taken-name prompt's path; its answers are
/// its `replace-overwrite` / `replace-clear` fields.
pub fn replace_path() -> Path {
    Path::named("replace")
}

/// A chooser row as derived: a chord-group header, or a macro
/// offered under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChooserRow {
    Header(String),
    Macro(String),
}

/// One option a run Prompt question offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptOptionRow {
    pub label: String,
    /// The answer text this option writes (`Program~Name`).
    pub wire: String,
    /// A search area's grid, for its cell pick.
    pub grid: Option<(i32, i32)>,
}

/// One run Prompt question as painted: its label, its variable,
/// its kind's picker over `options`.
pub struct PromptDisplayQuestion {
    pub label: String,
    pub variable: String,
    pub kind: sqyre_domain::PromptQuestionKind,
    pub options: Vec<PromptOptionRow>,
}

/// The rename-onto-a-taken-name prompt (entities.md): its
/// question, the references Clear clears (marked where
/// Overwrite clears them too, capped at twelve lines), and its
/// Overwrite / Clear / Cancel answers.
pub struct ReplacePromptView {
    pub message: String,
    pub lines: Vec<String>,
}

/// The run Prompt surface (waiting-actions.md): one section per
/// question, each painting its kind's picker over the catalog
/// options the app derived at ask time; Confirm only once every
/// question has a non-empty answer.
pub struct RunPromptView<'a> {
    pub message: String,
    pub questions: &'a [PromptDisplayQuestion],
    pub answers: &'a mut Vec<String>,
    pub cells: &'a mut Vec<sqyre_domain::CellSelection>,
    /// This prompt replaced the last while the surface stayed
    /// open: its first text answer takes the focus again
    /// (surfaces.md).
    pub fresh: bool,
}

impl RunPromptView<'_> {
    fn show_body(&mut self, cx: &mut ShowCx<'_>) {
        use sqyre_domain::PromptQuestionKind;
        let title = if self.message.trim().is_empty() {
            "Prompt".to_string()
        } else {
            self.message.clone()
        };
        cx.text(&title);
        let first_text = self
            .questions
            .iter()
            .position(|question| question.kind == PromptQuestionKind::Text);
        for (index, question) in self.questions.iter().enumerate() {
            let label = if question.label.trim().is_empty() {
                format!("Question {}", index + 1)
            } else {
                question.label.clone()
            };
            cx.scroll_vertical(|cx| {
                cx.text(&label);
                cx.text(&format!("→ {{{}}}", question.variable));
                let answer = &mut self.answers[index];
                match question.kind {
                    PromptQuestionKind::Text => {
                        let name = format!("Answer for {label}");
                        cx.focused_text_edit(
                            &name,
                            answer,
                            self.fresh && first_text == Some(index),
                        );
                    }
                    PromptQuestionKind::Point | PromptQuestionKind::Atlas => {
                        for option in &question.options {
                            if cx.selectable_row(&option.label, *answer == option.wire) {
                                *answer = option.wire.clone();
                                self.cells[index] = sqyre_domain::CellSelection::default();
                            }
                        }
                    }
                    PromptQuestionKind::SearchArea => {
                        let mut picked: Option<&PromptOptionRow> = None;
                        for option in &question.options {
                            let base = answer
                                .split_once('@')
                                .map_or(answer.as_str(), |(base, _)| base);
                            if cx.selectable_row(&option.label, base == option.wire) {
                                picked = Some(option);
                            }
                        }
                        if let Some(option) = picked {
                            *answer = option.wire.clone();
                            self.cells[index] = sqyre_domain::CellSelection::default();
                        }
                        let base_wire = answer
                            .split_once('@')
                            .map_or(answer.as_str(), |(base, _)| base)
                            .to_string();
                        if let Some(option) = question.options.iter().find(|o| o.wire == base_wire)
                        {
                            if let Some((rows, cols)) = option.grid {
                                for r in 1..=rows {
                                    for c in 1..=cols {
                                        let cell_label = format!("Cell {r},{c}");
                                        let selected = self.cells[index].contains(r, c);
                                        if cx.selectable_row(&cell_label, selected) {
                                            if selected {
                                                self.cells[index].remove(r, c);
                                            } else {
                                                self.cells[index].insert(r, c);
                                            }
                                            *answer = if self.cells[index].is_empty() {
                                                option.wire.clone()
                                            } else {
                                                format!(
                                                    "{}@{}",
                                                    option.wire,
                                                    self.cells[index].encode_suffix()
                                                )
                                            };
                                        }
                                    }
                                }
                            }
                        }
                    }
                    PromptQuestionKind::Item => {
                        for option in &question.options {
                            let selected = answer.lines().any(|line| line == option.wire);
                            if cx.selectable_row(&option.label, selected) {
                                let joined = {
                                    let mut lines: Vec<&str> = answer
                                        .lines()
                                        .filter(|line| *line != option.wire)
                                        .collect();
                                    if !selected {
                                        lines.push(&option.wire);
                                    }
                                    lines.join("\n")
                                };
                                *answer = joined;
                            }
                        }
                    }
                }
            });
        }
        let ready = self.answers.len() == self.questions.len()
            && self.answers.iter().all(|answer| !answer.trim().is_empty());
        // Enter confirms once every answer stands, while no
        // widget in the prompt holds the keyboard (surfaces.md).
        if ready && cx.take_enter() {
            cx.intent(Intent::Confirm(run_prompt_path()));
        }
        cx.horizontal(|cx| {
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::CHECK),
                "Confirm",
                ready,
                "Answer every question first",
            ) {
                cx.intent(Intent::Confirm(run_prompt_path()));
            }
            if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
                cx.intent(Intent::Close(run_prompt_path()));
            }
        });
    }
}

/// One derived display row of an action's log (action-logs.md):
/// one list in log order, attempts as sections.
#[derive(Clone, Debug)]
pub enum LogDisplayRow {
    Section {
        index: usize,
        label: String,
        /// Entries in the section.
        count: usize,
        collapsed: bool,
    },
    Text(String),
    Image {
        entry: usize,
        ordinal: usize,
        image: sqyre_ports::LogImage,
        marks: Vec<sqyre_ports::DesktopRect>,
        /// The hovered or pinned find on this image, stroked on
        /// top of the marks in the zoom view (`action-logs.md`).
        hot: Option<sqyre_ports::DesktopRect>,
    },
    Item {
        entry: usize,
        ordinal: usize,
        card: sqyre_ports::ItemCard,
        /// The hovered or pinned find on this card, as `Image::hot`.
        hot: Option<sqyre_ports::DesktopRect>,
    },
    Detail(String),
    FindsLine(String),
    Find {
        entry: usize,
        find: usize,
        label: String,
        pinned: bool,
        /// The find's context image for its hover tooltip, when it
        /// has one (its own image, or its item card's thumbnail).
        image: Option<sqyre_ports::LogImage>,
        /// The find's rect in that image's pixels, stroked on top
        /// in the tooltip.
        hot: Option<sqyre_ports::DesktopRect>,
        /// Where the find lies on the desktop, for the tooltip's
        /// words.
        screen: sqyre_ports::DesktopRect,
    },
}

/// Flatten log `entries` into display rows: the entries before
/// the first attempt under "Start", each Section its own group;
/// `query` filters entries by any of their lines.
pub fn build_log_rows(
    entries: &[sqyre_ports::LogEntry],
    query: &str,
    collapsed: &std::collections::HashSet<usize>,
    pinned: Option<(usize, usize)>,
    hot_find: Option<(usize, usize)>,
) -> Vec<LogDisplayRow> {
    use sqyre_ports::LogEntry;
    let matches = |entry: &LogEntry| {
        query.trim().is_empty() || entry.lines().iter().any(|line| name_matches(query, line))
    };
    // The hot find's own image (shared buffer) and rect, for the
    // zoom view's on-top stroke (`action-logs.md`).
    let hot_image = hot_find.and_then(|(entry_idx, find_idx)| {
        let find = entries.get(entry_idx)?.finds().get(find_idx)?;
        match &find.context {
            Some(sqyre_ports::FindContext::Image { image, rect }) => {
                Some((image.rgba.clone(), *rect))
            }
            _ => None,
        }
    });
    // Section sizes per entry, in log order.
    let mut counts: Vec<usize> = Vec::new();
    let mut current = 0usize;
    for entry in entries {
        if matches!(entry, LogEntry::Section(_)) {
            current = counts.len();
            counts.push(0);
        } else {
            if counts.is_empty() {
                counts.push(0);
            }
            counts[current] += 1;
        }
    }
    let mut rows = Vec::new();
    let mut section = 0usize;
    let mut ordinal = 0usize;
    let mut started = false;
    for (index, entry) in entries.iter().enumerate() {
        if let LogEntry::Section(label) = entry {
            if started {
                section += 1;
            }
            started = true;
            rows.push(LogDisplayRow::Section {
                index: section,
                label: label.clone(),
                count: counts.get(section).copied().unwrap_or(0),
                collapsed: collapsed.contains(&section),
            });
            continue;
        }
        if !started {
            started = true;
            rows.push(LogDisplayRow::Section {
                index: 0,
                label: "Start".to_string(),
                count: counts.first().copied().unwrap_or(0),
                collapsed: collapsed.contains(&0),
            });
        }
        if !matches(entry) {
            continue;
        }
        match entry {
            LogEntry::Text(text) => rows.push(LogDisplayRow::Text(text.clone())),
            LogEntry::Image(image) => {
                let marks = image
                    .annotations
                    .iter()
                    .map(|annotation| annotation.rect)
                    .collect();
                rows.push(LogDisplayRow::Image {
                    entry: index,
                    ordinal,
                    image: image.clone(),
                    marks,
                    hot: hot_image.as_ref().and_then(|(rgba, rect)| {
                        std::sync::Arc::ptr_eq(rgba, &image.rgba).then_some(*rect)
                    }),
                });
                ordinal += 1;
            }
            LogEntry::Item(card) => {
                rows.push(LogDisplayRow::Item {
                    entry: index,
                    ordinal,
                    card: card.clone(),
                    hot: hot_find
                        .filter(|(entry_idx, _)| *entry_idx == index)
                        .and_then(|(_, find_idx)| card.finds.get(find_idx))
                        .and_then(|find| find_context(find, Some(card)).1),
                });
                ordinal += 1;
                for detail in &card.details {
                    rows.push(LogDisplayRow::Detail(detail.clone()));
                }
                for (find_index, find) in card.finds.iter().enumerate() {
                    let (image, hot) = find_context(find, Some(card));
                    rows.push(LogDisplayRow::Find {
                        entry: index,
                        find: find_index,
                        label: find_label(find),
                        pinned: pinned == Some((index, find_index)),
                        image,
                        hot,
                        screen: find.screen,
                    });
                }
            }
            LogEntry::Finds { text, finds } => {
                rows.push(LogDisplayRow::FindsLine(text.clone()));
                for (find_index, find) in finds.iter().enumerate() {
                    let (image, hot) = find_context(find, None);
                    rows.push(LogDisplayRow::Find {
                        entry: index,
                        find: find_index,
                        label: find_label(find),
                        pinned: pinned == Some((index, find_index)),
                        image,
                        hot,
                        screen: find.screen,
                    });
                }
            }
            LogEntry::Section(_) => {}
        }
    }
    rows
}

/// A find's hover-tooltip context: its own image, or its item
/// card's thumbnail for a step find, with the find's rect in that
/// image's pixels.
fn find_context(
    find: &sqyre_ports::LogFind,
    card: Option<&sqyre_ports::ItemCard>,
) -> (
    Option<sqyre_ports::LogImage>,
    Option<sqyre_ports::DesktopRect>,
) {
    use sqyre_ports::FindContext;
    match &find.context {
        Some(FindContext::Image { image, rect }) => (Some((**image).clone()), Some(*rect)),
        Some(FindContext::Step { rect, .. }) => {
            (card.map(|card| card.thumbnail.clone()), card.map(|_| *rect))
        }
        None => (None, None),
    }
}

fn find_label(find: &sqyre_ports::LogFind) -> String {
    let s = find.screen;
    let at = format!("({},{})-({},{})", s.x, s.y, s.right(), s.bottom());
    match &find.detail {
        Some(detail) => format!("{} — {detail} screen {at}", find.label),
        None => format!("{} screen {at}", find.label),
    }
}

/// The Logs window (Window surface): one action's log, following
/// its entries while shown. Sections collapse by their header
/// button; an image expands to its zoom view on click; a find
/// row pins (its desktop outline is the overlay's to paint).
pub struct LogsWindowView<'a> {
    pub path: Path,
    pub title: String,
    pub rows: &'a [LogDisplayRow],
    pub query: &'a mut String,
    pub expanded_image: Option<usize>,
    pub zoom_states: &'a mut Vec<ImageViewState>,
    /// The find row under the pointer, for its desktop outline
    /// (`action-logs.md`); written here as rows paint.
    pub hovered: &'a mut Option<(usize, usize)>,
}

impl View for LogsWindowView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            cx.search_row("logs", None, self.query, None, None);
            if cx.icon_button_kind(
                ButtonIcon::Glyph(glyph::ERASER),
                "Clear log",
                sqyre_ui::ButtonKind::Danger,
                true,
                "",
            ) {
                let path = self.path.child(Segment::Field("log-clear"));
                cx.intent(Intent::Edited(path));
            }
        });
        if self.rows.is_empty() {
            cx.text("No logs yet");
            return;
        }
        let expanded = self.expanded_image;
        let mut hidden = false;
        let mut any_hovered = false;
        cx.scroll_vertical(|cx| {
            for row in self.rows {
                match row {
                    LogDisplayRow::Section {
                        index,
                        label,
                        count,
                        collapsed: is_collapsed,
                    } => {
                        hidden = *is_collapsed;
                        let icon = if *is_collapsed {
                            ButtonIcon::Glyph(glyph::CARET_RIGHT)
                        } else {
                            ButtonIcon::Glyph(glyph::CARET_DOWN)
                        };
                        let header_clicked = cx.horizontal(|cx| {
                            let clicked = cx.icon_button(icon, &format!("{label} ({count})"));
                            cx.painted_text(&format!("{label} ({count})"));
                            clicked
                        });
                        if header_clicked {
                            let path = self
                                .path
                                .child(Segment::Field("log-section"))
                                .child(Segment::Index(*index));
                            cx.intent(Intent::Edited(path));
                        }
                    }
                    _ if hidden => {}
                    LogDisplayRow::Text(text) | LogDisplayRow::Detail(text) => {
                        cx.text(text);
                    }
                    LogDisplayRow::FindsLine(text) => {
                        cx.text(text);
                    }
                    LogDisplayRow::Image {
                        ordinal,
                        image,
                        marks,
                        hot,
                        ..
                    } => {
                        cx.text(&image.label);
                        if let Some(state) = self.zoom_states.get_mut(*ordinal) {
                            if cx.log_image(
                                image,
                                state,
                                expanded == Some(*ordinal),
                                marks,
                                hot.as_ref(),
                            ) {
                                let path = self
                                    .path
                                    .child(Segment::Field("log-image"))
                                    .child(Segment::Index(*ordinal));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                    LogDisplayRow::Item {
                        ordinal, card, hot, ..
                    } => {
                        cx.text(&format!("{} — {}", card.title, card.summary));
                        let marks = card
                            .thumbnail
                            .annotations
                            .iter()
                            .map(|annotation| annotation.rect)
                            .collect::<Vec<_>>();
                        if let Some(state) = self.zoom_states.get_mut(*ordinal) {
                            if cx.log_image(
                                &card.thumbnail,
                                state,
                                expanded == Some(*ordinal),
                                &marks,
                                hot.as_ref(),
                            ) {
                                let path = self
                                    .path
                                    .child(Segment::Field("log-image"))
                                    .child(Segment::Index(*ordinal));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                    LogDisplayRow::Find {
                        entry,
                        find,
                        label,
                        pinned,
                        image,
                        hot,
                        screen,
                    } => {
                        let rest: Vec<sqyre_ports::DesktopRect> = image
                            .as_ref()
                            .map(|image| {
                                image
                                    .annotations
                                    .iter()
                                    .map(|annotation| annotation.rect)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let screen_text = format!(
                            "screen ({},{})–({},{}) · {}×{}",
                            screen.x,
                            screen.y,
                            screen.right(),
                            screen.bottom(),
                            (screen.right() - screen.x).max(0),
                            (screen.bottom() - screen.y).max(0),
                        );
                        let outcome = cx.log_find_row(
                            label,
                            *pinned,
                            image.as_ref(),
                            &rest,
                            hot.as_ref(),
                            &screen_text,
                        );
                        if outcome.hovered {
                            any_hovered = true;
                            *self.hovered = Some((*entry, *find));
                        }
                        if outcome.clicked {
                            let path = self
                                .path
                                .child(Segment::Field("log-find"))
                                .child(Segment::Index(*entry))
                                .child(Segment::Index(*find));
                            cx.intent(Intent::Edited(path));
                        }
                    }
                }
            }
        });
        if !any_hovered {
            *self.hovered = None;
        }
    }
}

/// The key recorder's prompt contents (`recording-input.md`):
/// the chord last pressed in words (empty until a key goes
/// down), and whether Save is enabled.
pub struct KeyRecordView {
    pub chord_text: String,
    pub can_save: bool,
}

/// Everything that opens over a page (page-shell): the palette,
/// the hotkey chooser, the Logs window and the run Prompt, plus
/// the shell's own shortcuts (Ctrl/Cmd+K, undo/redo, Add Action,
/// Delete on the selection — surfaces.md's gate: never while a
/// text field holds focus or a blocking surface is open).
pub struct ShellOverlaysView<'a> {
    pub palette_open: bool,
    pub palette_open_now: bool,
    pub palette_query: &'a mut String,
    pub palette_rows: &'a [sqyre_ui::PaletteRowView],
    pub palette_selected: &'a mut usize,
    pub chooser_rows: Option<&'a [ChooserRow]>,
    /// The key recorder's prompt (`recording-input.md`), while open.
    pub key_record: Option<KeyRecordView>,
    /// The Logs window's open state (its close button writes it).
    pub logs_open: &'a mut bool,
    pub logs: Option<LogsWindowView<'a>>,
    /// The rename-onto-a-taken-name prompt, while it waits.
    pub replace: Option<ReplacePromptView>,
    pub prompt: Option<RunPromptView<'a>>,
    /// A recorder prompt or a delete confirm owns the keys.
    pub suspended: bool,
    /// A popup of the action tree's toolbar is open: it owns the
    /// keys the shortcuts would take.
    pub popup_open: bool,
    pub selected_path: Option<Path>,
    pub page: PageKind,
}

impl View for ShellOverlaysView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let presses = cx.key_presses();
        let prompt_open = self.prompt.is_some();
        let blocked = self.suspended || prompt_open || self.chooser_rows.is_some();
        // Ctrl/Cmd+K toggles the palette, unless a blocking
        // surface owns the keys (a recorder, a confirm, a run
        // Prompt, the chooser): shell.md, surfaces.md.
        if presses.palette && !blocked {
            if self.palette_open {
                cx.intent(Intent::Close(palette_path()));
            } else {
                cx.intent(Intent::Open(palette_path()));
            }
        }
        // Esc cancels the replace prompt (surfaces.md): its
        // own step of the cascade, above the page-leaving one.
        if presses.escape && self.replace.is_some() {
            cx.intent(Intent::Close(replace_path()));
        }
        if self.palette_open && !blocked {
            let outcome = cx.palette(
                &palette_path(),
                self.palette_query,
                self.palette_rows,
                self.palette_selected,
                self.palette_open_now,
            );
            match outcome {
                sqyre_ui::PaletteOutcome::Picked(index) => {
                    let path = palette_path().child(Segment::Index(index));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::PaletteOutcome::QueryChanged | sqyre_ui::PaletteOutcome::EscapeClear => {
                    let path = palette_path().child(Segment::Field("search"));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::PaletteOutcome::EscapeClose | sqyre_ui::PaletteOutcome::Closed => {
                    cx.intent(Intent::Close(palette_path()));
                }
                sqyre_ui::PaletteOutcome::Moved | sqyre_ui::PaletteOutcome::Open => {}
            }
        } else if !blocked && !self.popup_open && !cx.text_focused() {
            if presses.undo {
                cx.intent(Intent::Run(Path::root(), Command::Undo));
            } else if presses.redo {
                cx.intent(Intent::Run(Path::root(), Command::Redo));
            } else if presses.add_action {
                cx.intent(Intent::Open(Path::named("add-action")));
            } else if presses.delete {
                if let Some(path) = &self.selected_path {
                    cx.intent(Intent::Run(path.clone(), Command::Delete));
                }
            }
        }
        // Esc with nothing open returns to the macro page
        // (surfaces.md), the last step of its cascade (a list
        // search field holding the keyboard clears its typed
        // query on the earlier step, in the widget).
        if presses.escape
            && !self.palette_open
            && !blocked
            && self.logs.is_none()
            && !cx.text_focused()
            && self.page != PageKind::Macros
        {
            cx.intent(Intent::Select(PageKind::Macros.path()));
        }
        if let Some(rows) = self.chooser_rows {
            cx.prompt_dialog(&chooser_path(), |cx| {
                cx.text("Choose a macro");
                for (index, row) in rows.iter().enumerate() {
                    match row {
                        ChooserRow::Header(label) => {
                            cx.text(label);
                        }
                        ChooserRow::Macro(name) => {
                            // A macro's name is the choice's
                            // content, not a button's words: the
                            // row itself is the pick.
                            if cx.selectable_row(name, false) {
                                let path = chooser_path().child(Segment::Index(index));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                }
                if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
                    cx.intent(Intent::Close(chooser_path()));
                }
            });
        }
        if let Some(record) = &self.key_record {
            cx.prompt_dialog(&key_recorder_path(), |cx| {
                if record.chord_text.is_empty() {
                    cx.text("Press keys…");
                } else {
                    cx.text(&record.chord_text);
                }
                if cx.icon_button_enabled(
                    ButtonIcon::Glyph(glyph::CHECK),
                    "Save",
                    record.can_save,
                    "",
                ) {
                    let path = cx.child_path(Segment::Field("key-record-save"));
                    cx.intent(Intent::Edited(path));
                }
                if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
                    let path = cx.child_path(Segment::Field("key-record-cancel"));
                    cx.intent(Intent::Edited(path));
                }
            });
        }
        if let Some(replace) = &self.replace {
            let message = replace.message.clone();
            let lines = replace.lines.clone();
            cx.prompt_dialog(&replace_path(), |cx| {
                cx.text(&message);
                if !lines.is_empty() {
                    cx.text("It also changes:");
                    for line in lines.iter().take(12) {
                        cx.text(&format!("• {line}"));
                    }
                    if lines.len() > 12 {
                        cx.text(&format!("…and {} more", lines.len() - 12));
                    }
                }
                // Enter chooses Overwrite (surfaces.md, entities.md).
                if cx.take_enter() {
                    cx.intent(Intent::Edited(
                        replace_path().child(Segment::Field("replace-overwrite")),
                    ));
                }
                cx.horizontal(|cx| {
                    if cx.icon_button_kind(
                        ButtonIcon::Glyph(glyph::WARNING),
                        "Overwrite",
                        sqyre_ui::ButtonKind::Danger,
                        true,
                        "",
                    ) {
                        cx.intent(Intent::Edited(
                            replace_path().child(Segment::Field("replace-overwrite")),
                        ));
                    }
                    if cx.icon_button_kind(
                        ButtonIcon::Glyph(glyph::ERASER),
                        "Clear",
                        sqyre_ui::ButtonKind::Danger,
                        true,
                        "",
                    ) {
                        cx.intent(Intent::Edited(
                            replace_path().child(Segment::Field("replace-clear")),
                        ));
                    }
                    if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
                        cx.intent(Intent::Close(replace_path()));
                    }
                });
            });
        }
        if let Some(logs) = self.logs.as_mut() {
            let path = logs.path.clone();
            let title = logs.title.clone();
            cx.window_surface(&path, &title, self.logs_open, logs);
        }
        if let Some(prompt) = self.prompt.as_mut() {
            let path = run_prompt_path();
            cx.prompt_dialog(&path, |cx| prompt.show_body(cx));
        }
    }
}

/// The root the shell shows: the derived root (toolbar, status,
/// page) first, then the page-shell overlays over it.
pub struct ShellRootView<'a> {
    pub root: SqyreRoot<'a>,
    pub overlays: ShellOverlaysView<'a>,
}

impl View for ShellRootView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.root.show(cx);
        self.overlays.show(cx);
    }
}

/// Flatten a macro's action tree into walk rows (pre-order), with
/// Else folders where visible and disabled inherited for display.
pub fn build_tree_rows(root: &Action) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    push_action(&mut rows, root, 0, TreeNodeRef::Action(root.id), false);
    rows
}

fn push_action(
    rows: &mut Vec<TreeRow>,
    action: &Action,
    depth: usize,
    containing_list: TreeNodeRef,
    ancestor_disabled: bool,
) {
    let disabled = action.flags.disabled || ancestor_disabled;
    let (pills, tip) = summary_params(action);
    rows.push(TreeRow {
        node: TreeNode::Action(action.id),
        label: action.display_name(),
        icon: icon_for(action),
        category: Some(action.action_type().category()),
        containing_list,
        depth,
        disabled,
        is_dir: action.is_branch() || action.else_folder_visible(),
        problem: false,
        has_else: action.has_else(),
        else_visible: action.else_folder_visible(),
        pills,
        tip,
        targets_tip: Vec::new().into(),
        program_icon: None,
    });
    if action.is_branch() {
        for child in action.children() {
            push_action(
                rows,
                child,
                depth + 1,
                TreeNodeRef::Action(action.id),
                disabled,
            );
        }
    }
    if action.else_folder_visible() {
        let kids = action.else_children().unwrap_or(&[]);
        rows.push(TreeRow {
            node: TreeNode::Else(action.id),
            label: format!("Else ({})", kids.len()),
            icon: ActionIconSpec::Glyph(""),
            category: None,
            containing_list: TreeNodeRef::Action(action.id),
            depth: depth + 1,
            disabled,
            is_dir: true,
            problem: false,
            has_else: false,
            else_visible: false,
            pills: Vec::new(),
            tip: Vec::new(),
            targets_tip: Vec::new().into(),
            program_icon: None,
        });
        for child in kids {
            push_action(
                rows,
                child,
                depth + 2,
                TreeNodeRef::ElseFolder {
                    parent_id: action.id,
                },
                disabled,
            );
        }
    }
}

/// The first program `action` references in form order, by name
/// key: a program reference, a point or search-area reference,
/// or an item target. A Focus Window names a process, not a
/// program — the app matches its binding to a program itself.
pub(crate) fn first_referenced_program(action: &Action) -> Option<NameKey> {
    fn walk(value: FieldRef<'_>, found: &mut Option<NameKey>) {
        if found.is_some() {
            return;
        }
        match value {
            FieldRef::Ref(name, EntityKind::Program) => {
                let key = NameKey::of(name);
                if !key.is_empty() {
                    *found = Some(key);
                }
            }
            FieldRef::Point(point) => {
                *found = point.program().map(|program| program.key().clone());
            }
            FieldRef::Area(area) => {
                *found = area.program().map(|program| program.key().clone());
            }
            FieldRef::ItemRefs(targets) => {
                for target in targets {
                    if let Some(program) = target.program() {
                        *found = Some(program.key().clone());
                        break;
                    }
                }
            }
            FieldRef::Rows(rows) => {
                for index in 0..rows.len() {
                    rows.row(index).visit(&mut |_, value| walk(value, found));
                    if found.is_some() {
                        break;
                    }
                }
            }
            FieldRef::Keyed(rows) => {
                for index in 0..rows.len() {
                    rows.row(index).visit(&mut |_, value| walk(value, found));
                    if found.is_some() {
                        break;
                    }
                }
            }
            FieldRef::Nested(inner) => {
                inner.visit(&mut |_, value| walk(value, found));
            }
            FieldRef::Toggle(Some(inner)) => {
                inner.visit(&mut |_, value| walk(value, found));
            }
            _ => {}
        }
    }
    let mut found = None;
    action.kind.visit(&mut |_, value| walk(value, &mut found));
    found
}

/// One shown field for a tree row's pills and tooltip
/// (`fields.md` pills and tips): its form label, its value as
/// shown outside the editor, and whether it also earns a pill.
struct SummaryParam {
    label: &'static str,
    value: String,
    inline: bool,
}

/// The pills and tooltip lines one action row carries, derived at
/// commit from its fields in form order (I15: the walk reads them,
/// never computes them). Pills are the tree-shown fields' values
/// (a set variable's pill is prefixed by its binding's label);
/// the tooltip lists every shown field as `Label: value`. An
/// empty field the thing needs shows "Not set"; other empty
/// fields are left out. Two summaries stand for several fields:
/// a detection's wait is one Wait mode line, and a condition's
/// clauses are one line joined by "&" or "|" (`action-tree.md`).
fn summary_params(action: &Action) -> (Vec<String>, Vec<(String, String)>) {
    let mut params: Vec<SummaryParam> = Vec::new();
    action.kind.visit(&mut |spec, value| {
        if spec.show == Show::Never || action.kind.ignores(spec) {
            return;
        }
        if let Some(param) = composite_summary(action, spec) {
            params.push(param);
            return;
        }
        field_summary_params(spec, value, &mut params);
    });
    let is_image_search = matches!(action.kind, ActionKind::ImageSearch(_));
    let bindings: std::collections::HashMap<String, &'static str> = action
        .variable_bindings()
        .into_iter()
        .filter(|binding| binding.role == sqyre_domain::BindingRole::Value)
        .map(|binding| (binding.name.as_str().to_string(), binding.pill_label()))
        .collect();
    let pills = params
        .iter()
        .filter(|param| param.inline)
        .filter(|param| {
            // Image Search's Items/Tags are not pills; its tooltip
            // still counts them below.
            !is_image_search
                || !(param.label.eq_ignore_ascii_case("Items")
                    || param.label.eq_ignore_ascii_case("Tags"))
        })
        .map(|param| match bindings.get(param.value.as_str()) {
            Some(prefix) => format!("{prefix}: {}", param.value),
            None => param.value.clone(),
        })
        .collect();
    let tip = params
        .into_iter()
        .map(|param| (param.label.to_string(), param.value))
        .collect();
    (pills, tip)
}

/// The composite summary standing in for `spec`, which anchors it:
/// a detection's wait mode line, or a condition's clauses join.
fn composite_summary(action: &Action, spec: &'static FieldSpec) -> Option<SummaryParam> {
    if spec.key == "repeatmode" {
        let detection = action.kind.detection()?;
        return Some(SummaryParam {
            label: spec.label,
            value: wait_mode_line(&detection.wait),
            inline: false,
        });
    }
    if spec.key == "clauses" {
        let condition: &Condition = match &action.kind {
            ActionKind::Conditional(conditional) => &conditional.condition,
            ActionKind::Loop(loop_) => loop_.condition.as_ref()?,
            _ => return None,
        };
        return Some(SummaryParam {
            label: spec.label,
            value: condition_line(condition),
            inline: false,
        });
    }
    None
}

/// A detection's wait as one line (`action-tree.md`): its mode,
/// with its seconds when it has a limit.
fn wait_mode_line(wait: &WaitTilFoundConfig) -> String {
    let seconds = wait.wait_til_found_seconds.0.map(format_float);
    match (wait.repeat_mode, seconds) {
        (RepeatMode::Once, _) => "instant".to_string(),
        (RepeatMode::WaitUntilFound, Some(seconds)) => {
            format!("{seconds} seconds or until found")
        }
        (RepeatMode::WaitUntilFound, None) => "wait until found".to_string(),
        (RepeatMode::WaitWhileFound, Some(seconds)) => {
            format!("{seconds} seconds or while found")
        }
        (RepeatMode::WaitWhileFound, None) => "wait while found".to_string(),
        (RepeatMode::RepeatUntilFound, Some(seconds)) => {
            format!("repeat until found ({seconds}s)")
        }
        (RepeatMode::RepeatUntilFound, None) => "repeat until found".to_string(),
        (RepeatMode::RepeatWhileFound, Some(seconds)) => {
            format!("repeat while found ({seconds}s)")
        }
        (RepeatMode::RepeatWhileFound, None) => "repeat while found".to_string(),
    }
}

/// A condition's clauses as one line, joined by "&" (all) or "|"
/// (any) (`action-tree.md`).
fn condition_line(condition: &Condition) -> String {
    let separator = match condition.match_mode {
        MatchMode::Any => " | ",
        MatchMode::All => " & ",
    };
    condition
        .clauses
        .iter()
        .map(|clause| {
            if clause.operator.is_unary() {
                format!("{} {}", clause.left.as_display(), clause.operator)
            } else {
                format!(
                    "{} {} {}",
                    clause.left.as_display(),
                    clause.operator,
                    clause.right.as_display()
                )
            }
        })
        .collect::<Vec<_>>()
        .join(separator)
}

/// Params for one shown field: rows show their shown fields (or
/// their count when none show, or "Not set" when empty and
/// needed); any other field shows one value.
fn field_summary_params(
    spec: &'static FieldSpec,
    value: FieldRef<'_>,
    params: &mut Vec<SummaryParam>,
) {
    match value {
        FieldRef::Output(..) => {}
        FieldRef::Rows(rows) => {
            if !any_row_shown((0..rows.len()).map(|i| rows.row(i))) {
                push_summary_param(spec, rows.len().to_string(), false, params);
                return;
            }
            for i in 0..rows.len() {
                rows.row(i).visit(&mut |row_spec, row_value| {
                    if row_spec.show != Show::Never {
                        field_summary_params(row_spec, row_value, params);
                    }
                });
            }
            if rows.is_empty() && spec.needed {
                push_summary_param(spec, EMPTY_NOT_SET.to_string(), false, params);
            }
        }
        FieldRef::Keyed(rows) => {
            if !any_row_shown((0..rows.len()).map(|i| rows.row(i))) {
                push_summary_param(spec, rows.len().to_string(), false, params);
                return;
            }
            for i in 0..rows.len() {
                rows.row(i).visit(&mut |row_spec, row_value| {
                    if row_spec.show != Show::Never {
                        field_summary_params(row_spec, row_value, params);
                    }
                });
            }
            if rows.is_empty() && spec.needed {
                push_summary_param(spec, EMPTY_NOT_SET.to_string(), false, params);
            }
        }
        FieldRef::Nested(inner) => {
            inner.visit(&mut |inner_spec, inner_value| {
                if inner_spec.show != Show::Never && !inner.ignores(inner_spec) {
                    field_summary_params(inner_spec, inner_value, params);
                }
            });
        }
        FieldRef::Toggle(Some(inner)) => {
            inner.visit(&mut |inner_spec, inner_value| {
                if inner_spec.show != Show::Never && !inner.ignores(inner_spec) {
                    field_summary_params(inner_spec, inner_value, params);
                }
            });
        }
        other => {
            let text = with_unit(spec, other, field_summary_text(spec, other));
            let text = if text.trim().is_empty() && spec.needed {
                EMPTY_NOT_SET.to_string()
            } else {
                text
            };
            if text.trim().is_empty() {
                return;
            }
            // An unset point, search area or cell range shows its
            // pill inline even when a set one is tooltip-only.
            let unset_coord = matches!(
                other,
                FieldRef::Point(sqyre_domain::CoordRef::Unset)
                    | FieldRef::Area(sqyre_domain::CoordRef::Unset)
            );
            push_summary_param(spec, text, unset_coord, params);
        }
    }
}

fn any_row_shown<'a>(rows: impl Iterator<Item = &'a dyn Visit>) -> bool {
    rows.into_iter().any(|row| {
        let mut shown = false;
        row.visit(&mut |spec, _| {
            if spec.show != Show::Never {
                shown = true;
            }
        });
        shown
    })
}

fn push_summary_param(
    spec: &'static FieldSpec,
    value: String,
    inline: bool,
    params: &mut Vec<SummaryParam>,
) {
    params.push(SummaryParam {
        label: spec.label,
        value,
        inline: inline || spec.show == Show::Tree,
    });
}

/// A number with its spec's unit: `250 ms`, `12%`. Text (a variable
/// or an expression) and empty values stay as they are.
fn with_unit(spec: &FieldSpec, value: FieldRef<'_>, text: String) -> String {
    if text.trim().is_empty() {
        return text;
    }
    let number = matches!(
        value,
        FieldRef::Number(_)
            | FieldRef::Bounded(..)
            | FieldRef::Positive(_)
            | FieldRef::OptionalPositive(_)
    ) || matches!(
        value,
        FieldRef::NumberExpr(ScalarValue::Int(_) | ScalarValue::Float(_))
            | FieldRef::Value(ScalarValue::Int(_) | ScalarValue::Float(_))
    );
    match (number, spec.unit) {
        (true, Some("%")) => format!("{text}%"),
        (true, Some(unit)) => format!("{text} {unit}"),
        _ => text,
    }
}

fn format_float(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// One field's value as shown outside its editor; empty when
/// unset (or a false bool).
fn field_summary_text(spec: &FieldSpec, value: FieldRef<'_>) -> String {
    match value {
        FieldRef::Text(text) | FieldRef::Name(text) | FieldRef::Ref(text, _) => text.to_string(),
        FieldRef::Output(text, _) => text.to_string(),
        FieldRef::Bool(true) | FieldRef::OptionalBool(Some(true)) => spec.label.to_string(),
        FieldRef::Bool(false)
        | FieldRef::OptionalBool(Some(false))
        | FieldRef::OptionalBool(None) => String::new(),
        FieldRef::Number(number) => number.get().map_or_else(String::new, format_float),
        FieldRef::Bounded(number, _) => number.get().map_or_else(String::new, format_float),
        FieldRef::Positive(number) => number.to_string(),
        FieldRef::OptionalPositive(number) => {
            number.map_or_else(String::new, |number| number.to_string())
        }
        FieldRef::Value(scalar) | FieldRef::NumberExpr(scalar) => scalar.as_display(),
        FieldRef::Point(coord) => coord.display_label(),
        FieldRef::Area(coord) => coord.display_label(),
        FieldRef::Color(ColorSource::Unset) => String::new(),
        FieldRef::Color(ColorSource::Rgb(rgb)) => rgb.to_string(),
        FieldRef::Color(ColorSource::Var(name)) => format!("{{{}}}", name.as_str()),
        FieldRef::Color(ColorSource::Malformed(text)) => text.clone(),
        FieldRef::Count(None) => String::new(),
        FieldRef::Count(Some(Count::Times(times))) => times.to_string(),
        FieldRef::Count(Some(Count::Expr(text))) => text.clone(),
        FieldRef::Count(Some(Count::Malformed(text))) => text.clone(),
        FieldRef::ItemRefs(items) => count_text(items.len()),
        FieldRef::Tags(tags) => count_text(tags.len()),
        FieldRef::TagFilters(filters) => count_text(filters.len()),
        FieldRef::Enum(choices) => choices.label().to_string(),
        FieldRef::Key(key) => key.as_str().to_string(),
        FieldRef::OptionalKey(Some(key)) => key.as_str().to_string(),
        FieldRef::OptionalKey(None) => String::new(),
        FieldRef::Keys(keys) => sqyre_domain::join_keys(keys, "+"),
        FieldRef::FixedColor(Some(color)) => color.to_string(),
        FieldRef::FixedColor(None) => String::new(),
        FieldRef::OneOf(_) => String::new(),
        FieldRef::Rows(rows) => rows.len().to_string(),
        FieldRef::Keyed(rows) => rows.len().to_string(),
        FieldRef::Nested(_) | FieldRef::Toggle(_) | FieldRef::Action(_) => String::new(),
        FieldRef::Actions(actions) => actions.len().to_string(),
    }
}

fn count_text(count: usize) -> String {
    if count == 0 {
        String::new()
    } else {
        count.to_string()
    }
}

/// The icon one action row paints.
pub fn icon_for(action: &Action) -> ActionIconSpec {
    match &action.kind {
        ActionKind::Press(press) => match press.input {
            PressInput::Key(key) => ActionIconSpec::Key {
                label: key_label(key),
                pressed: !matches!(press.state, PressState::Up),
            },
            PressInput::Button(button) => ActionIconSpec::Mouse(button),
        },
        ActionKind::LoopJump(jump) => ActionIconSpec::Glyph(match jump.mode {
            LoopJumpMode::Break => "⏹",
            LoopJumpMode::Continue => "⏭",
        }),
        _ => ActionIconSpec::for_type(action.action_type()),
    }
}

fn key_label(key: sqyre_domain::Key) -> String {
    use sqyre_domain::Key;
    let named = match key {
        Key::Ctrl | Key::RCtrl => "Ctrl",
        Key::Shift | Key::RShift => "Shift",
        Key::Alt | Key::RAlt => "Alt",
        Key::Cmd | Key::RCmd => "Super",
        Key::PageDown => "PgDn",
        Key::PageUp => "PgUp",
        Key::Backspace => "Bksp",
        Key::Delete => "Del",
        Key::Esc => "Esc",
        Key::Enter => "Enter",
        Key::Space => "Spc",
        Key::Tab => "Tab",
        Key::Insert => "Ins",
        Key::CapsLock => "Caps",
        Key::Minus => "-",
        Key::Equal => "=",
        Key::Up => "↑",
        Key::Down => "↓",
        Key::Left => "←",
        Key::Right => "→",
        _ => {
            let name = key.as_str();
            let mut chars = name.chars();
            return match chars.next() {
                Some(first) => first.to_uppercase().chain(chars.take(3)).collect(),
                None => "?".to_string(),
            };
        }
    };
    named.to_string()
}

/// One Data Editor tab (`shell.md`): Programs, then one tab per
/// program-entity kind. A tab exists in the tab bar only once its
/// page has landed — all seven land with the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTab {
    Programs,
    Items,
    Points,
    SearchAreas,
    Masks,
    Atlases,
    OverlayButtons,
}

impl DataTab {
    /// Every tab, in tab-bar order.
    pub const ALL: &'static [DataTab] = &[
        DataTab::Programs,
        DataTab::Items,
        DataTab::Points,
        DataTab::SearchAreas,
        DataTab::Masks,
        DataTab::Atlases,
        DataTab::OverlayButtons,
    ];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            DataTab::Programs => EntityKind::Program.spec().title_plural,
            DataTab::Items => ProgramEntityKind::Item.spec().title_plural,
            DataTab::Points => ProgramEntityKind::Point.spec().title_plural,
            DataTab::SearchAreas => ProgramEntityKind::SearchArea.spec().title_plural,
            DataTab::Masks => ProgramEntityKind::Mask.spec().title_plural,
            DataTab::Atlases => ProgramEntityKind::Atlas.spec().title_plural,
            DataTab::OverlayButtons => ProgramEntityKind::OverlayButton.spec().title_plural,
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ButtonIcon {
        match self {
            DataTab::Programs => ButtonIcon::Glyph(glyph::APP_WINDOW),
            DataTab::Items => ButtonIcon::Glyph(glyph::STACK),
            DataTab::Points => ButtonIcon::Glyph(glyph::MAP_PIN),
            DataTab::SearchAreas => ButtonIcon::Glyph(glyph::SQUARES_FOUR),
            DataTab::Masks => ButtonIcon::Glyph(glyph::CIRCLE),
            DataTab::Atlases => ButtonIcon::Glyph(glyph::MAP_TRIFOLD),
            DataTab::OverlayButtons => ButtonIcon::Glyph(glyph::PLAY_CIRCLE),
        }
    }

    /// The tab's path: its `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            DataTab::Programs => "data-tab-programs",
            DataTab::Items => "data-tab-items",
            DataTab::Points => "data-tab-points",
            DataTab::SearchAreas => "data-tab-search-areas",
            DataTab::Masks => "data-tab-masks",
            DataTab::Atlases => "data-tab-atlases",
            DataTab::OverlayButtons => "data-tab-overlay-buttons",
        })
    }

    /// The landed tab a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<DataTab> {
        match name {
            "data-tab-programs" => Some(DataTab::Programs),
            "data-tab-items" => Some(DataTab::Items),
            "data-tab-points" => Some(DataTab::Points),
            "data-tab-search-areas" => Some(DataTab::SearchAreas),
            "data-tab-masks" => Some(DataTab::Masks),
            "data-tab-atlases" => Some(DataTab::Atlases),
            "data-tab-overlay-buttons" => Some(DataTab::OverlayButtons),
            _ => None,
        }
    }

    /// The entity kind this tab lists and edits; `None` on Programs,
    /// whose centre is the program's own form.
    pub fn entity_kind(self) -> Option<ProgramEntityKind> {
        match self {
            DataTab::Programs => None,
            DataTab::Items => Some(ProgramEntityKind::Item),
            DataTab::Points => Some(ProgramEntityKind::Point),
            DataTab::SearchAreas => Some(ProgramEntityKind::SearchArea),
            DataTab::Masks => Some(ProgramEntityKind::Mask),
            DataTab::Atlases => Some(ProgramEntityKind::Atlas),
            DataTab::OverlayButtons => Some(ProgramEntityKind::OverlayButton),
        }
    }

    /// This tab's slot in the app's per-list query/sort state.
    pub fn entity_index(self) -> Option<usize> {
        match self {
            DataTab::Programs => None,
            DataTab::Items => Some(0),
            DataTab::Points => Some(1),
            DataTab::SearchAreas => Some(2),
            DataTab::Masks => Some(3),
            DataTab::Atlases => Some(4),
            DataTab::OverlayButtons => Some(5),
        }
    }

    /// The search row's list name ("Search {list}", "New {list}").
    pub fn list_name(self) -> &'static str {
        match self {
            DataTab::Programs => EntityKind::Program.spec().plural,
            DataTab::Items => ProgramEntityKind::Item.spec().plural,
            DataTab::Points => ProgramEntityKind::Point.spec().plural,
            DataTab::SearchAreas => ProgramEntityKind::SearchArea.spec().plural,
            DataTab::Masks => ProgramEntityKind::Mask.spec().plural,
            DataTab::Atlases => ProgramEntityKind::Atlas.spec().plural,
            DataTab::OverlayButtons => ProgramEntityKind::OverlayButton.spec().plural,
        }
    }

    /// The empty-list sentence's noun phrase ("No items yet").
    pub fn empty_text(self) -> &'static str {
        match self {
            DataTab::Programs => "No programs yet",
            DataTab::Items => "No items yet",
            DataTab::Points => "No points yet",
            DataTab::SearchAreas => "No search areas yet",
            DataTab::Masks => "No masks yet",
            DataTab::Atlases => "No atlases yet",
            DataTab::OverlayButtons => "No overlay buttons yet",
        }
    }
}

/// The path a program is commanded at.
pub fn program_path(id: EntityId<kind::Program>) -> Path {
    Path::root().child(Segment::Program(id))
}

/// The running-program row's path: where its problems are
/// reported (a failed folder reveal, a failed window list) and
/// what its Clear and folder actions are commanded at.
pub fn running_program_path(id: EntityId<kind::Program>) -> Path {
    program_path(id).child(Segment::Field("running-program"))
}

/// The window picker's path: its `Open`/`Close` and its picks
/// (`window-pick` with a library-window `Index`) and search
/// (`window-search`).
pub fn window_picker_path(id: EntityId<kind::Program>) -> Path {
    program_path(id).child(Segment::Field("window-picker"))
}

/// The path the broken-program centre is commanded at (its only
/// command is Delete).
pub fn broken_program_path() -> Path {
    Path::root().child(Segment::Field("broken-program"))
}

/// A selected program entity, by kind and identity. A point or
/// search area's identity is its entry in one resolution bucket —
/// the bucket the Data Editor lists and edits (`shell.md`): rename,
/// duplicate and delete still act at every resolution in persist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSelection {
    Item(EntityId<kind::Item>),
    Point(EntityId<kind::Point>),
    SearchArea(EntityId<kind::SearchArea>),
    Mask(EntityId<kind::Mask>),
    Atlas(EntityId<kind::Atlas>),
    OverlayButton(EntityId<kind::OverlayButton>),
}

impl DataSelection {
    /// The tab that lists it.
    pub fn tab(self) -> DataTab {
        match self {
            DataSelection::Item(_) => DataTab::Items,
            DataSelection::Point(_) => DataTab::Points,
            DataSelection::SearchArea(_) => DataTab::SearchAreas,
            DataSelection::Mask(_) => DataTab::Masks,
            DataSelection::Atlas(_) => DataTab::Atlases,
            DataSelection::OverlayButton(_) => DataTab::OverlayButtons,
        }
    }

    /// Its path inside `program`.
    pub fn path(self, program: EntityId<kind::Program>) -> Path {
        let segment = match self {
            DataSelection::Item(id) => Segment::Item(id),
            DataSelection::Point(id) => Segment::Point(id),
            DataSelection::SearchArea(id) => Segment::SearchArea(id),
            DataSelection::Mask(id) => Segment::Mask(id),
            DataSelection::Atlas(id) => Segment::Atlas(id),
            DataSelection::OverlayButton(id) => Segment::OverlayButton(id),
        };
        program_path(program).child(segment)
    }
}

/// One display row of the program list: a loaded program, or one
/// that does not load (after the loaded ones, in name order).
#[derive(Clone, Debug, PartialEq)]
pub enum ProgramListRow {
    Loaded {
        id: EntityId<kind::Program>,
        name: String,
        problem: bool,
    },
    Broken {
        name: String,
    },
}

/// One row of a tab's entity list: its identity path (the row menu's
/// and the form's target), its label, and its problem mark.
#[derive(Clone, Debug)]
pub struct DataEntityRow {
    pub path: Path,
    pub label: String,
    pub problem: bool,
}

/// The Data Editor page: program list left (editor tabs at its
/// foot), the selected program's entities — or, on the Programs
/// tab, its own form — centre, the selected entity's form right
/// (`shell.md` Data Editor).
#[derive(View)]
pub struct DataPageView<'a> {
    #[field(place = Left)]
    pub list: ProgramListView<'a>,
    #[field(place = Center)]
    pub center: DataCenterView<'a>,
    #[field(place = Right)]
    pub form: DataFormView<'a>,
}

/// Left: the program search row and rows, with the editor tabs at
/// the panel's foot (`shell.md`, like the macro page's centre tabs).
pub struct ProgramListView<'a> {
    pub programs: &'a [ProgramListRow],
    pub selected: Option<EntityId<kind::Program>>,
    /// The broken program selected by name, if any.
    pub selected_broken: Option<&'a str>,
    pub query: &'a mut String,
    pub sort: &'a mut SortDir,
    /// The editor tab showing now (the left panel foot's tabs).
    pub tab: DataTab,
}

impl View for ProgramListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // The editor tabs are this panel's pinned foot
        // (`layout.md`): reserved before the list scrolls.
        self.show_tabs(cx);
        cx.search_row(
            "programs",
            Some(Command::New),
            self.query,
            Some(self.sort),
            None,
        );
        let programs = self.programs;
        let selected = self.selected;
        let selected_broken = self.selected_broken;
        if programs.is_empty() {
            if self.query.trim().is_empty() {
                cx.text("No programs yet");
            } else {
                cx.text(&format!("No match for \"{}\"", self.query.trim()));
            }
            return;
        }
        let total = programs.len();
        let selected_index = programs.iter().position(|row| match row {
            ProgramListRow::Loaded { id, .. } => Some(*id) == selected,
            ProgramListRow::Broken { name } => selected_broken == Some(name.as_str()),
        });
        let step = cx.virtual_rows(total, selected_index, |cx, index| match &programs[index] {
            ProgramListRow::Loaded { id, name, problem } => {
                let label = if *problem {
                    format!("{name} ⚠")
                } else {
                    name.clone()
                };
                let path = program_path(*id);
                // The program's saved icon leads its row when it
                // has one (`lists.md`).
                let icon = cx.program_icon(&NameKey::of(name));
                let outcome = cx.menu_row_with_icon(
                    &path,
                    &label,
                    Some(*id) == selected,
                    EntityKind::Program,
                    icon.as_deref(),
                );
                if outcome.clicked {
                    cx.intent(Intent::Select(path));
                }
                outcome.focused
            }
            ProgramListRow::Broken { name } => {
                let label = format!("{name} ⚠");
                let is_selected = selected_broken == Some(name.as_str());
                let outcome = cx.selectable_row_outcome(&label, is_selected);
                if outcome.clicked {
                    let path = cx.child_path(Segment::Index(index));
                    cx.intent(Intent::Select(path));
                }
                outcome.focused
            }
        });
        // ↑/↓ from a focused row (lists.md): step with wrap.
        if step != 0 {
            let next = match selected_index {
                Some(current) => (current as i32 + step).rem_euclid(programs.len() as i32) as usize,
                None if step > 0 => 0,
                None => programs.len() - 1,
            };
            match &programs[next] {
                ProgramListRow::Loaded { id, .. } => {
                    cx.intent(Intent::Select(program_path(*id)));
                }
                ProgramListRow::Broken { .. } => {
                    let path = cx.child_path(Segment::Index(next));
                    cx.intent(Intent::Select(path));
                }
            }
        }
    }
}

impl ProgramListView<'_> {
    /// The editor tabs at the left panel's pinned foot
    /// (`shell.md`): icon buttons in tab order, the showing one
    /// selected, always visible (`layout.md`).
    fn show_tabs(&mut self, cx: &mut ShowCx<'_>) {
        cx.panel_foot(Segment::Field("foot"), |cx| {
            cx.horizontal(|cx| {
                for tab in DataTab::ALL {
                    if cx.tab_button(tab.icon(), tab.label(), *tab == self.tab) {
                        cx.intent(Intent::Select(tab.path()));
                    }
                }
            });
        });
    }
}

/// Centre: on the Programs tab the selected program's own form
/// (or why a broken one does not load); on an entity tab the
/// selected program's entities of that kind.
pub struct DataCenterView<'a> {
    pub tab: DataTab,
    /// Entity rows for the active tab (empty on Programs).
    pub rows: &'a [DataEntityRow],
    /// Every item's icon variants, for the Items tab's grid.
    pub item_icons: &'a crate::catalog::ItemIcons,
    pub selected_path: Option<Path>,
    /// The centre list's search row state (entity tabs only).
    pub query: &'a mut String,
    pub sort: Option<&'a mut SortDir>,
    /// Whether a loaded program is selected.
    pub program_selected: bool,
    /// The Programs tab's form over the program meta draft.
    pub program_form: Option<ProgramFormView<'a>>,
    /// A selected program that does not load: name and load error.
    pub broken: Option<(String, String)>,
    /// Whether deleting the broken program may run.
    pub broken_delete_enabled: bool,
    /// A delete of a program or entity awaiting confirmation.
    pub confirm_delete: Option<(Path, String)>,
}

impl View for DataCenterView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if let Some((name, error)) = &self.broken {
            cx.text(&format!("{name} does not load"));
            cx.text(error);
            if cx.icon_button_kind(
                ButtonIcon::Glyph(glyph::TRASH),
                "Delete",
                sqyre_ui::ButtonKind::Danger,
                self.broken_delete_enabled,
                "A macro is running, or the library is read-only",
            ) {
                cx.intent(Intent::Run(broken_program_path(), Command::Delete));
            }
            if let Some((path, message)) = &self.confirm_delete {
                if *path == broken_program_path() {
                    cx.confirm_prompt(
                        path,
                        message,
                        "Delete",
                        ButtonIcon::Glyph(glyph::TRASH),
                        sqyre_ui::ButtonKind::Danger,
                    );
                }
            }
            return;
        }
        if self.tab == DataTab::Programs {
            match self.program_form.as_mut() {
                Some(form) => form.show(cx),
                None => {
                    cx.text("Select a program");
                }
            }
            if let Some((path, message)) = &self.confirm_delete {
                if matches!(path.segments().last(), Some(Segment::Program(_))) {
                    cx.confirm_prompt(
                        path,
                        message,
                        "Delete",
                        ButtonIcon::Glyph(glyph::TRASH),
                        sqyre_ui::ButtonKind::Danger,
                    );
                }
            }
            return;
        }
        cx.search_row(
            self.tab.list_name(),
            Some(Command::New),
            self.query,
            self.sort.as_deref_mut(),
            None,
        );
        if !self.program_selected {
            cx.text("Select a program");
            return;
        }
        if self.rows.is_empty() {
            if self.query.trim().is_empty() {
                cx.text(self.tab.empty_text());
            } else {
                cx.text(&format!("No match for \"{}\"", self.query.trim()));
            }
            return;
        }
        let kind = EntityKind::Of(self.tab.entity_kind().expect("entity tab"));
        let rows = self.rows;
        let selected = self.selected_path.clone();
        let total = rows.len();
        let selected_index = rows
            .iter()
            .position(|row| selected.as_ref() == Some(&row.path));
        if self.tab == DataTab::Items {
            let picked = cx.item_grid(total, selected_index, |index| {
                let row = &rows[index];
                let variants = match row.path.segments().last() {
                    Some(Segment::Item(id)) => self.item_icons.get(id).cloned(),
                    _ => None,
                };
                let cell = sqyre_ui::TargetCell {
                    name: row.label.clone(),
                    tint: sqyre_ui::TargetTint::None,
                    variants: variants.unwrap_or_default(),
                };
                (&row.path, cell)
            });
            if let Some(index) = picked {
                cx.intent(Intent::Select(rows[index].path.clone()));
            }
            self.show_confirm_delete(cx);
            return;
        }
        let step = cx.virtual_rows(total, selected_index, |cx, index| {
            let row = &rows[index];
            let label = if row.problem {
                format!("{} ⚠", row.label)
            } else {
                row.label.clone()
            };
            let outcome = cx.menu_row(
                &row.path,
                &label,
                selected.as_ref() == Some(&row.path),
                kind,
            );
            if outcome.clicked {
                cx.intent(Intent::Select(row.path.clone()));
            }
            outcome.focused
        });
        // ↑/↓ from a focused row (lists.md): step with wrap.
        if step != 0 {
            let next = match selected_index {
                Some(current) => (current as i32 + step).rem_euclid(rows.len() as i32) as usize,
                None if step > 0 => 0,
                None => rows.len() - 1,
            };
            cx.intent(Intent::Select(rows[next].path.clone()));
        }
        self.show_confirm_delete(cx);
    }
}

impl DataCenterView<'_> {
    /// An entity's delete prompt, under its list.
    fn show_confirm_delete(&self, cx: &mut ShowCx<'_>) {
        if let Some((path, message)) = &self.confirm_delete {
            if path
                .segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Program(_)))
            {
                cx.confirm_prompt(
                    path,
                    message,
                    "Delete",
                    ButtonIcon::Glyph(glyph::TRASH),
                    sqyre_ui::ButtonKind::Danger,
                );
            }
        }
    }
}

/// The name row every named entity's form leads with: the name as
/// text, and Rename beside it — the one place a rename is typed,
/// mirrored from the macro page's centre. Renaming is an op, not a
/// field edit (the name is the entity's key, not a field).
pub struct NameRowView<'a> {
    pub text: &'a mut String,
    /// Where Rename is commanded (the entity's path).
    pub path: Path,
    /// Whether Rename may run (the app's enablement table).
    pub rename_enabled: bool,
}

impl<'a> NameRowView<'a> {
    pub fn new(text: &'a mut String, path: Path, rename_enabled: bool) -> Self {
        Self {
            text,
            path,
            rename_enabled,
        }
    }
}

impl View for NameRowView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            cx.text("Name:");
            if cx.text_edit("Name", &mut *self.text, 1) {
                let path = cx.child_path(Segment::Field("entity-name"));
                cx.intent(Intent::Edited(path));
            }
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::PENCIL),
                "Rename",
                self.rename_enabled,
                "A macro is running, or the library is read-only",
            ) {
                cx.intent(Intent::Run(self.path.clone(), Command::Rename));
            }
        });
    }
}

/// Centre on the Programs tab: the selected program's name row,
/// its running-program row and tags over its meta draft, with the
/// Save/Revert strip. The binding itself is the row's picker and
/// eraser, never typed fields (`data-editor-forms.md`).
pub struct ProgramFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: Option<&'a mut Draft<ProgramMeta>>,
    pub dirty: bool,
    /// The row's leading icon: the loaded process icon when one
    /// stands for the draft binding, else the window glyph.
    pub icon: Option<ProcessIconView<'a>>,
    /// The window picker, while it stands open over the row.
    pub picker: Option<WindowPickerView<'a>>,
}

impl View for ProgramFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if self.draft.is_some() {
            cx.panel_foot(Segment::Field("actions"), |cx| {
                cx.update_strip(&self.name.path, "program", self.dirty);
            });
        }
        self.name.show(cx);
        match self.draft.as_deref_mut() {
            Some(draft) => {
                let row_path = self.name.path.child(Segment::Field("running-program"));
                let picker_path = self.name.path.child(Segment::Field("window-picker"));
                let outcome = cx.running_program_row(
                    &row_path,
                    &draft.value.process_path,
                    &draft.value.window_title,
                    self.icon,
                    self.picker.as_mut(),
                );
                if outcome.pick_clicked {
                    cx.intent(Intent::Open(picker_path.clone()));
                }
                if outcome.clear_clicked {
                    cx.intent(Intent::Edited(
                        row_path.child(Segment::Field("running-clear")),
                    ));
                }
                if outcome.reveal_clicked {
                    cx.intent(Intent::Edited(
                        row_path.child(Segment::Field("running-reveal")),
                    ));
                }
                if outcome.query_changed {
                    cx.intent(Intent::Edited(
                        picker_path.child(Segment::Field("window-search")),
                    ));
                }
                if let Some(window) = outcome.picked {
                    let path = picker_path
                        .child(Segment::Field("window-pick"))
                        .child(Segment::Index(window));
                    cx.intent(Intent::Edited(path));
                }
                if outcome.picker_closed {
                    cx.intent(Intent::Close(picker_path));
                }
                if cx.tags_edit("Tags", &mut draft.value.tags) {
                    cx.intent(Intent::Edited(cx.child_path(Segment::Field("tags"))));
                }
            }
            None => {
                cx.text("Select a program");
            }
        }
    }
}

/// Right: the selected entity's form — or nothing, on the Programs
/// tab and when no entity is selected.
pub struct DataFormView<'a> {
    pub body: DataFormBody<'a>,
}

pub enum DataFormBody<'a> {
    /// Nothing to edit; the hint says why.
    None(&'static str),
    Item(Box<ItemFormView<'a>>),
    Point(Box<PointFormView<'a>>),
    SearchArea(Box<SearchAreaFormView<'a>>),
    Mask(Box<MaskFormView<'a>>),
    Atlas(Box<AtlasFormView<'a>>),
    OverlayButton(Box<OverlayButtonFormView<'a>>),
}

impl View for DataFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        match &mut self.body {
            DataFormBody::None(hint) => {
                cx.text(hint);
            }
            DataFormBody::Item(view) => view.show(cx),
            DataFormBody::Point(view) => view.show(cx),
            DataFormBody::SearchArea(view) => view.show(cx),
            DataFormBody::Mask(view) => view.show(cx),
            DataFormBody::Atlas(view) => view.show(cx),
            DataFormBody::OverlayButton(view) => view.show(cx),
        }
    }
}

/// One icon variant row of the item form.
#[derive(Clone, Debug)]
pub struct VariantRow {
    pub id: EntityId<kind::Variant>,
    pub name: String,
    pub path: Path,
}

/// Right, Items tab: the item's name row and form over its draft,
/// its icon variants (rows with their own menus; a rename edits
/// inline), the selected variant's image, and the Update strip.
pub struct ItemFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: Option<&'a mut Draft<Item>>,
    pub dirty: bool,
    pub variants: &'a [VariantRow],
    pub selected_variant: Option<EntityId<kind::Variant>>,
    /// The variant being renamed inline, if any, and its name text.
    /// (The row menu's Rename only enters this state — the app
    /// dispatches it — and this button commits it.)
    pub renaming: &'a mut Option<EntityId<kind::Variant>>,
    pub rename_text: &'a mut String,
    /// Whether renaming the variant may run.
    pub variant_rename_enabled: bool,
    /// Whether picking a new variant's image may run.
    pub pick_enabled: bool,
    /// The selected variant's image bytes, when its file reads.
    pub image_bytes: Option<std::sync::Arc<[u8]>>,
    pub item_path: Path,
    pub zoom: &'a mut ImageViewState,
    /// A variant delete awaiting confirmation: its path and prompt.
    pub confirm_delete: Option<(Path, String)>,
}

impl View for ItemFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        let Some(draft) = self.draft.as_deref_mut() else {
            cx.text("Select an item");
            return;
        };
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&self.item_path.clone(), "item", self.dirty);
        });
        cx.scroll_vertical(|cx| {
            cx.form(&mut draft.value);
            if let Some(bytes) = &self.image_bytes {
                let mut image = ImageView {
                    bytes,
                    alt: "Item image",
                    state: self.zoom,
                };
                image.show(cx);
            }
            cx.text("Icon variants");
            if self.variants.is_empty() {
                cx.text("No icon variants");
            }
            for row in self.variants {
                if *self.renaming == Some(row.id) {
                    cx.horizontal(|cx| {
                        if cx.text_edit("Variant name", &mut *self.rename_text, 2) {
                            let path = cx.child_path(Segment::Field("variant-name"));
                            cx.intent(Intent::Edited(path));
                        }
                        if cx.icon_button_enabled(
                            ButtonIcon::Glyph(glyph::PENCIL),
                            "Rename",
                            self.variant_rename_enabled,
                            "A macro is running, or the library is read-only",
                        ) {
                            cx.intent(Intent::Run(row.path.clone(), Command::Rename));
                        }
                        if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel rename") {
                            *self.renaming = None;
                        }
                    });
                } else {
                    let outcome = cx.menu_row(
                        &row.path,
                        &row.name,
                        Some(row.id) == self.selected_variant,
                        EntityKind::Variant,
                    );
                    if outcome.clicked {
                        cx.intent(Intent::Select(row.path.clone()));
                    }
                }
            }
            if cx.icon_button_kind(
                ButtonIcon::Glyph(glyph::PLUS),
                "Pick variant image",
                sqyre_ui::ButtonKind::Create,
                self.pick_enabled,
                "A macro is running, or the library is read-only",
            ) {
                let path = cx.child_path(Segment::Field("variant-pick"));
                cx.intent(Intent::Edited(path));
            }
            if let Some((path, message)) = &self.confirm_delete {
                if matches!(path.segments().last(), Some(Segment::Variant(_))) {
                    cx.confirm_prompt(
                        path,
                        message,
                        "Delete",
                        ButtonIcon::Glyph(glyph::TRASH),
                        sqyre_ui::ButtonKind::Danger,
                    );
                }
            }
        });
    }
}

/// Right, Points tab: the point's name row, its monitor canvas and
/// numeric fields, and the Update strip.
pub struct PointFormView<'a> {
    pub name: NameRowView<'a>,
    pub editor: Option<PointEditor<'a>>,
    pub path: Path,
    pub dirty: bool,
}

impl View for PointFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        let path = self.path.clone();
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "point", dirty);
        });
        cx.scroll_vertical(|cx| match self.editor.as_mut() {
            Some(editor) => editor.show(cx),
            None => {
                cx.text("Select a point");
            }
        });
    }
}

/// Right, Search Areas tab: the area's name row, its monitor
/// canvas and numeric fields, and the Update strip.
pub struct SearchAreaFormView<'a> {
    pub name: NameRowView<'a>,
    pub editor: Option<SearchAreaEditor<'a>>,
    pub path: Path,
    pub dirty: bool,
}

impl View for SearchAreaFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        let path = self.path.clone();
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "search area", dirty);
        });
        cx.scroll_vertical(|cx| match self.editor.as_mut() {
            Some(editor) => editor.show(cx),
            None => {
                cx.text("Select a search area");
            }
        });
    }
}

/// Right, Masks tab: the mask's name row, its image actions
/// (pick one, or remove the one it has), its editor (shape fields
/// or, while it has an image, only Inverse — plus the live preview
/// scrim), and the Update strip.
pub struct MaskFormView<'a> {
    pub name: NameRowView<'a>,
    pub editor: Option<MaskEditor<'a>>,
    pub path: Path,
    pub dirty: bool,
    /// Whether the mask has an image on disk (its Remove stands
    /// only then).
    pub has_image: bool,
    /// Whether picking or removing the image may run.
    pub image_actions_enabled: bool,
    /// A mask-image removal awaiting confirmation: its path and prompt.
    pub confirm_remove: Option<(Path, String)>,
}

impl View for MaskFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        let path = self.path.clone();
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "mask", dirty);
        });
        cx.scroll_vertical(|cx| {
            match self.editor.as_mut() {
                Some(editor) => {
                    cx.horizontal(|cx| {
                        if cx.icon_button_enabled(
                            ButtonIcon::Glyph(glyph::IMAGE),
                            "Pick mask image",
                            self.image_actions_enabled,
                            "A macro is running, or the library is read-only",
                        ) {
                            let path = cx.child_path(Segment::Field("mask-pick"));
                            cx.intent(Intent::Edited(path));
                        }
                        if self.has_image
                            && cx.icon_button_kind(
                                ButtonIcon::Glyph(glyph::ERASER),
                                "Remove mask image",
                                sqyre_ui::ButtonKind::Danger,
                                self.image_actions_enabled,
                                "A macro is running, or the library is read-only",
                            )
                        {
                            let path = cx.child_path(Segment::Field("mask-image-remove"));
                            cx.intent(Intent::Edited(path));
                        }
                    });
                    editor.show(cx);
                }
                None => {
                    cx.text("Select a mask");
                }
            }
            if let Some((path, message)) = &self.confirm_remove {
                cx.confirm_prompt(
                    path,
                    message,
                    "Remove",
                    ButtonIcon::Glyph(glyph::ERASER),
                    sqyre_ui::ButtonKind::Danger,
                );
            }
        });
    }
}

/// One atlas member the add list offers: the point or search area
/// in the active bucket not already a member, and where Edit goes.
#[derive(Clone, Debug)]
pub struct AtlasCandidateRow {
    pub label: String,
    pub target: AtlasTarget,
    pub entity_path: Path,
}

/// Right, Atlases tab: the atlas's name row, its members (toggle,
/// edit, remove — editing the collection only; what it refers to
/// stays in the catalog, data-editor-forms.md), the add list of
/// the active bucket's non-members, and the Update strip.
pub struct AtlasFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: Option<&'a mut Draft<Atlas>>,
    pub dirty: bool,
    /// Each member's entity path (its Edit target), parallel to the
    /// draft's members; `None` when it resolves to nothing here.
    pub member_paths: &'a [Option<Path>],
    pub candidates: &'a [AtlasCandidateRow],
    pub path: Path,
}

impl View for AtlasFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        let Some(draft) = self.draft.as_deref_mut() else {
            cx.text("Select an atlas");
            return;
        };
        let path = self.path.clone();
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "atlas", dirty);
        });
        cx.scroll_vertical(|cx| {
            cx.text("Members");
            if draft.value.members.is_empty() {
                cx.text("No members");
            }
            let mut remove_at = None;
            for (index, member) in draft.value.members.iter_mut().enumerate() {
                let state = if member.enabled { "" } else { " (off)" };
                let label = format!("{}{state}", member.target);
                let edit_path = self.member_paths.get(index).cloned().flatten();
                cx.horizontal(|cx| {
                    cx.text(&label);
                    let toggle = if member.enabled { "Disable" } else { "Enable" };
                    if cx.icon_button(ButtonIcon::Glyph(glyph::CHECK), toggle) {
                        member.enabled = !member.enabled;
                        let path = cx.child_path(Segment::Field("atlas-toggle"));
                        cx.intent(Intent::Edited(path));
                    }
                    if let Some(path) = &edit_path {
                        if cx
                            .icon_button(ButtonIcon::Glyph(glyph::PENCIL), &format!("Edit {label}"))
                        {
                            cx.intent(Intent::Select(path.clone()));
                        }
                    }
                    if cx.icon_button_kind(
                        ButtonIcon::Glyph(glyph::TRASH),
                        &format!("Remove {label}"),
                        sqyre_ui::ButtonKind::Danger,
                        true,
                        "",
                    ) {
                        remove_at = Some(index);
                    }
                });
            }
            if let Some(index) = remove_at {
                draft.value.members.remove(index);
                let path = cx.child_path(Segment::Field("atlas-remove"));
                cx.intent(Intent::Edited(path));
            }
            cx.text("Add from this program");
            if self.candidates.is_empty() {
                cx.text("Every point and search area here is already a member");
            }
            let mut added: Option<AtlasTarget> = None;
            for candidate in self.candidates {
                cx.horizontal(|cx| {
                    cx.text(&candidate.label);
                    if cx.icon_button_kind(
                        ButtonIcon::Glyph(glyph::PLUS),
                        &format!("Add {}", candidate.label),
                        sqyre_ui::ButtonKind::Create,
                        true,
                        "",
                    ) {
                        added = Some(candidate.target.clone());
                    }
                    if cx.icon_button(
                        ButtonIcon::Glyph(glyph::PENCIL),
                        &format!("Edit {}", candidate.label),
                    ) {
                        cx.intent(Intent::Select(candidate.entity_path.clone()));
                    }
                });
            }
            if let Some(target) = added {
                draft.value.members.push(sqyre_domain::AtlasMember {
                    target,
                    enabled: true,
                });
                let path = cx.child_path(Segment::Field("atlas-add"));
                cx.intent(Intent::Edited(path));
            }
        });
    }
}

/// Right, Overlay Buttons tab: the macro the button starts (the
/// name it is known by — choosing another macro renames the
/// button), its fields, and the Update strip.
pub struct OverlayButtonFormView<'a> {
    pub draft: Option<&'a mut Draft<OverlayButton>>,
    pub dirty: bool,
    pub path: Path,
    /// The button's current macro, as spelled.
    pub current_macro: &'a str,
    /// The macro picked this frame, for the app to rename to.
    pub macro_pick: &'a mut Option<String>,
}

impl View for OverlayButtonFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Some(draft) = self.draft.as_deref_mut() else {
            cx.text("Select an overlay button");
            return;
        };
        let path = self.path.clone();
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.update_strip(&path, "overlay button", dirty);
        });
        cx.scroll_vertical(|cx| {
            if let Some(wire) = cx.ref_choice("Macro", self.current_macro, EntityKind::Macro) {
                *self.macro_pick = Some(wire);
                let path = cx.child_path(Segment::Field("overlay-macro"));
                cx.intent(Intent::Edited(path));
            }
            cx.form(&mut draft.value);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{ActionKind, ImageSearch, MouseButton};

    #[test]
    fn tree_rows_include_else_folder_when_visible() {
        let mut action = Action::new(ActionKind::ImageSearch(Box::default()));
        action.flags.else_enabled = Some(true);
        let rows = build_tree_rows(&action);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].node, TreeNode::Else(action.id));
        assert_eq!(rows[1].depth, 1);
    }

    /// A condition's clauses are one tip line joined by "&" (all) or
    /// "|" (any) (action-tree.md), and an empty field the thing needs
    /// tips "Not set" (fields.md).
    #[test]
    fn summaries_join_clauses_and_name_empty_needed_fields() {
        use sqyre_domain::test_support::blank_with;
        use sqyre_domain::{
            ActionType, Condition, ConditionClause, ConditionOperator, MatchMode, ScalarValue,
        };
        let clause = |left: &str, right: &str| ConditionClause {
            left: ScalarValue::String(left.into()),
            operator: ConditionOperator::Equals,
            right: ScalarValue::String(right.into()),
        };
        let with_condition = |match_mode: MatchMode| {
            blank_with(ActionType::Conditional, |k| {
                if let ActionKind::Conditional(c) = k {
                    c.condition = Condition {
                        match_mode,
                        clauses: vec![clause("a", "1"), clause("b", "2")],
                    };
                }
            })
        };
        let (_, tip) = summary_params(&with_condition(MatchMode::All));
        assert!(
            tip.iter().any(|(_, v)| v == "a == 1 & b == 2"),
            "all clauses join with &: {tip:?}"
        );
        let (_, tip) = summary_params(&with_condition(MatchMode::Any));
        assert!(
            tip.iter().any(|(_, v)| v == "a == 1 | b == 2"),
            "any clauses join with |: {tip:?}"
        );

        let wait = blank_with(ActionType::Wait, |k| {
            if let ActionKind::Wait(w) = k {
                w.mode = sqyre_domain::WaitMode::ContinueKey;
            }
        });
        let (_, tip) = summary_params(&wait);
        assert!(
            tip.iter().any(|(_, v)| v == "Not set"),
            "an empty needed field tips Not set: {tip:?}"
        );
    }

    #[test]
    fn press_icons_follow_input_and_state() {
        let press = Action::new(ActionKind::Press(sqyre_domain::Press::new(
            PressInput::Button(MouseButton::Right),
            PressState::Down,
        )));
        assert_eq!(icon_for(&press), ActionIconSpec::Mouse(MouseButton::Right));
        let _ = ImageSearch::default();
    }
}
