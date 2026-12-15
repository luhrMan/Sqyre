//! The Macros page view types (the slice): root, toolbar, status,
//! macro list, action tree with rename, and the selected action's
//! form. View types carry only borrowed state and cached derived
//! data; every mutation goes out as an intent.

use sqyre_next_domain::{
    kind, Action, ActionKind, EntityId, EntityKind, LoopJumpMode, MacroMeta, PressInput,
    PressState, TreeNodeRef,
};
use sqyre_next_persist::{Draft, UndoState};
use sqyre_next_ui::{
    glyph, ActionIconSpec, ButtonIcon, Command, Intent, Path, Segment, ShowCx, TreeNode, TreeRow,
    View,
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
    Settings(SettingsPageView<'a>),
}

/// One Settings section, in nav order. Permissions joins in
/// `page-shell` (commit 6), between Sound and Data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Appearance,
    Overlay,
    Sound,
    Data,
}

impl SettingsSection {
    /// Every section, in nav order.
    pub const ALL: &'static [SettingsSection] = &[
        SettingsSection::General,
        SettingsSection::Appearance,
        SettingsSection::Overlay,
        SettingsSection::Sound,
        SettingsSection::Data,
    ];

    /// The section's nav label.
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "General",
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Overlay => "Overlay",
            SettingsSection::Sound => "Sound",
            SettingsSection::Data => "Data",
        }
    }

    /// Everyday words the settings search finds it by.
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            SettingsSection::General => &["general", "application", "behavior"],
            SettingsSection::Appearance => &["appearance", "theme", "display"],
            SettingsSection::Overlay => &["overlay", "buttons"],
            SettingsSection::Sound => &["sound", "audio", "cue"],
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
    pub settings: &'a mut sqyre_next_persist::Settings,
    /// Panic-key capture state (General section, basic side).
    pub panic_capturing: &'a mut bool,
    pub panic_captured: &'a mut Option<String>,
}

impl View for SettingsPageView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let selected = self.selected;
        let mut sections_view = SettingsSectionsView {
            sections: self.sections,
            selected,
            query: self.query,
        };
        cx.place(
            sqyre_next_ui::Place::Left,
            Segment::Named("sections"),
            &mut sections_view,
        );
        let panic_setting = self.settings.runtime.panic_key.clone();
        let group: &mut dyn sqyre_next_domain::Visit = match selected {
            SettingsSection::General => &mut self.settings.runtime,
            SettingsSection::Appearance => &mut self.settings.ui,
            SettingsSection::Overlay => &mut self.settings.overlay,
            SettingsSection::Sound => &mut self.settings.sound,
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
        cx.place(
            sqyre_next_ui::Place::Center,
            Segment::Named("basic"),
            &mut basic,
        );
        let group: &mut dyn sqyre_next_domain::Visit = match selected {
            SettingsSection::General => &mut self.settings.runtime,
            SettingsSection::Appearance => &mut self.settings.ui,
            SettingsSection::Overlay => &mut self.settings.overlay,
            SettingsSection::Sound => &mut self.settings.sound,
            SettingsSection::Data => &mut self.settings.data,
        };
        let mut advanced = SettingsSectionFormView {
            group,
            advanced: true,
            panic: None,
            reload: false,
        };
        cx.place(
            sqyre_next_ui::Place::Right,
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
}

impl View for SettingsSectionsView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.search_row("settings", None, self.query, None);
        if self.sections.is_empty() {
            cx.text(&format!("No match for \"{}\"", self.query.trim()));
            return;
        }
        for section in self.sections {
            if cx.selectable_row(section.label(), *section == self.selected) {
                cx.intent(Intent::Select(section.path()));
            }
        }
    }
}

/// One side (basic or advanced) of a settings section's form.
pub struct SettingsSectionFormView<'a> {
    pub group: &'a mut dyn sqyre_next_domain::Visit,
    pub advanced: bool,
    pub panic: Option<PanicKeyRowView<'a>>,
    pub reload: bool,
}

impl View for SettingsSectionFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if self.advanced {
            cx.form_advanced(self.group);
        } else {
            cx.form_basic(self.group);
            if let Some(panic) = self.panic.as_mut() {
                panic.show(cx);
            }
            if self.reload && cx.button(ButtonIcon::Glyph(glyph::ARROW_CLOCKWISE), "Reload library")
            {
                let path = cx.child_path(Segment::Field("settings-reload"));
                cx.intent(Intent::Edited(path));
            }
        }
    }
}

/// The panic-key row (General, basic): the stored key or why there
/// is none, record by key choice, or turn it off.
pub struct PanicKeyRowView<'a> {
    pub setting: Option<sqyre_next_persist::PanicKey>,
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
            Some(sqyre_next_persist::PanicKey::Key(key)) => {
                cx.text(key.as_str());
            }
            Some(sqyre_next_persist::PanicKey::Unknown(word)) => {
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
                if cx.button(ButtonIcon::Glyph(glyph::RECORD), "Record key") {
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
    Settings,
}

impl PageKind {
    /// The pages that have landed, in tab order.
    pub const LANDED: &'static [PageKind] = &[PageKind::Macros, PageKind::Settings];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            PageKind::Macros => "Macros",
            PageKind::Settings => "Settings",
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ButtonIcon {
        match self {
            PageKind::Macros => ButtonIcon::Glyph(glyph::HOUSE),
            PageKind::Settings => ButtonIcon::Glyph(glyph::GEAR),
        }
    }

    /// The page's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            PageKind::Macros => "page-macros",
            PageKind::Settings => "page-settings",
        })
    }

    /// The landed page a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<PageKind> {
        match name {
            "page-macros" => Some(PageKind::Macros),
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
}

impl View for ToolbarView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            for page in self.pages {
                if cx.tab_button(page.icon(), page.label(), *page == self.current) {
                    cx.intent(Intent::Select(page.path()));
                }
            }
            if let Some(name) = &self.running_macro {
                let path = self.selected_macro.clone().unwrap_or_else(Path::root);
                if cx.icon_button(ButtonIcon::Glyph(glyph::STOP), "Stop") {
                    cx.intent(Intent::Run(path, Command::StopRun));
                }
                cx.spinner();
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

/// Right: the selected action's form, or — in the Variables view —
/// the selected declared variable's form.
#[derive(View)]
pub enum RightFormView<'a> {
    Action(ActionFormView<'a>),
    Variable(VariableFormView<'a>),
}

/// One display row of the macro list, grouped by tag path
/// (`lists.md`): a group header, a loaded macro, or a macro that
/// does not load (in the trailing Untagged group).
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
    },
    Macro {
        id: EntityId<kind::Macro>,
        name: String,
        runnable: bool,
        problem: bool,
    },
    Broken {
        name: String,
    },
}

pub struct MacroListView<'a> {
    /// Display rows, filtered, grouped and sorted by the app.
    pub macros: &'a [MacroListRow],
    pub selected: Option<EntityId<kind::Macro>>,
    /// The broken macro selected by name, if any.
    pub selected_broken: Option<&'a str>,
    pub query: &'a mut String,
    pub sort: &'a mut sqyre_next_ui::SortDir,
    /// Groups collapsed for this session, by joined segment keys.
    pub collapsed: &'a mut std::collections::HashSet<String>,
    /// The centre view showing now (the left panel foot's tabs).
    pub macro_view: MacroCenterKind,
}

impl View for MacroListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.search_row("macros", Some(Command::New), self.query, Some(self.sort));
        let macros = self.macros;
        let selected = self.selected;
        let selected_broken = self.selected_broken;
        if macros.is_empty() {
            if self.query.trim().is_empty() {
                cx.text("No macros yet");
            } else {
                cx.text(&format!("No match for \"{}\"", self.query.trim()));
            }
            self.show_view_tabs(cx);
            return;
        }
        let total = macros.len();
        cx.virtual_rows(total, |cx, index| match &macros[index] {
            MacroListRow::Group {
                key,
                label,
                depth,
                count,
                collapsed,
            } => {
                let icon = if *collapsed {
                    ButtonIcon::Glyph(glyph::CARET_RIGHT)
                } else {
                    ButtonIcon::Glyph(glyph::CARET_DOWN)
                };
                let text = format!("{}{label} ({count})", "  ".repeat(*depth));
                let key = key.clone();
                if cx.button(icon, &text) {
                    if !self.collapsed.remove(&key) {
                        self.collapsed.insert(key);
                    }
                    let path = cx.child_path(Segment::Field("group"));
                    cx.intent(Intent::Edited(path));
                }
            }
            MacroListRow::Macro {
                id,
                name,
                runnable,
                problem,
            } => {
                let label = if *runnable && !*problem {
                    name.clone()
                } else {
                    format!("{name} ⚠")
                };
                let path = Path::macro_(*id);
                let outcome = cx.menu_row(&path, &label, Some(*id) == selected, EntityKind::Macro);
                if outcome.clicked {
                    cx.intent(Intent::Select(path));
                }
            }
            MacroListRow::Broken { name } => {
                let label = format!("{name} ⚠");
                let is_selected = selected_broken == Some(name.as_str());
                if cx.selectable_row(&label, is_selected) {
                    let path = cx.child_path(Segment::Index(index));
                    cx.intent(Intent::Select(path));
                }
            }
        });
        self.show_view_tabs(cx);
    }
}

impl MacroListView<'_> {
    /// The centre-view tabs at the left panel's foot (`shell.md`):
    /// icon buttons in landed order, the showing one selected.
    fn show_view_tabs(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            for kind in MacroCenterKind::LANDED {
                if cx.tab_button(kind.icon(), kind.label(), *kind == self.macro_view) {
                    cx.intent(Intent::Select(kind.path()));
                }
            }
        });
    }
}

/// The path a broken macro is commanded at (its only command is Delete).
pub fn broken_path() -> Path {
    Path::root().child(Segment::Field("broken"))
}

/// Centre: the selected macro's name row, its meta form, then its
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
    /// The selected macro's meta form over its draft, if any.
    pub meta: Option<MetaFormView<'a>>,
    /// A selected macro that does not load: its name and load error.
    pub broken: Option<(String, String)>,
    /// Whether deleting the broken macro may run.
    pub broken_delete_enabled: bool,
    /// Whether the Add Action picker is open.
    pub add_open: &'a mut bool,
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
        if cx.multiline_edit("Describe the macro", self.draft, 6) {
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
        if cx.icon_button_enabled(
            ButtonIcon::Glyph(glyph::PLUS),
            "Import",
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
        if cx.multiline_edit("Macro YAML", self.text, 12) {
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
    pub draft: Option<&'a mut Draft<sqyre_next_domain::VariableDecl>>,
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
        cx.form(&mut draft.value);
        cx.update_strip(&variable_path(id), "variable", self.dirty);
    }
}

/// The macro's own form (delays, hotkey, tags) over its draft, with
/// the Save/Revert strip naming what it saves.
pub struct MetaFormView<'a> {
    pub draft: &'a mut Draft<MacroMeta>,
    pub path: Path,
    pub dirty: bool,
}

impl View for MetaFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.form(&mut self.draft.value);
        cx.update_strip(&self.path.clone(), "macro", self.dirty);
    }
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
            self.yaml.show(cx);
            return;
        }
        if self.view == MacroCenterKind::AiBuilder {
            self.ai.show(cx);
            return;
        }
        if let Some((name, error)) = &self.broken {
            cx.text(&format!("{name} does not load"));
            cx.text(error);
            if cx.icon_button_enabled(
                ButtonIcon::Glyph(glyph::TRASH),
                "Delete",
                self.broken_delete_enabled,
                "A macro is running, or the library is read-only",
            ) {
                cx.intent(Intent::Run(broken_path(), Command::Delete));
            }
            if let Some((path, message)) = &self.confirm_delete {
                cx.confirm_prompt(path, message, "Delete", ButtonIcon::Glyph(glyph::TRASH));
            }
            return;
        }
        let macro_path = self.macro_path.clone();
        cx.horizontal(|cx| {
            cx.text("Name:");
            if cx.text_edit("Macro name", &mut *self.rename_text) {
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
            cx.confirm_prompt(path, message, "Delete", ButtonIcon::Glyph(glyph::TRASH));
        }
        if self.view == MacroCenterKind::Variables {
            self.variables.show(cx);
            return;
        }
        if let Some(meta) = self.meta.as_mut() {
            meta.show(cx);
        }
        let rows = self.rows;
        let selected = self.selected_action;
        let outcome = cx.tree_view(rows, selected);
        if let Some(id) = outcome.selected {
            if outcome.selected != selected {
                cx.intent(Intent::Select(Path::action(id)));
            }
        }
        if let Some(moved) = outcome.moved {
            cx.intent(Intent::MoveAction(moved));
        }
        if let Some(moved) = outcome.kbd_move {
            // The keyboard twin of a drag: the same Move command the
            // dispatch gates and applies everywhere else.
            let direction = match moved.slot {
                sqyre_next_domain::InsertSlot::Before(_) => "move-up",
                _ => "move-down",
            };
            let path = Path::action(moved.source).child(Segment::Field(direction));
            cx.intent(Intent::Run(path, Command::Move));
        }
        // The Add Action picker (own-order list, lists.md): a type pick
        // inserts a blank of that type at the selected place.
        if !macro_path.is_root() {
            cx.horizontal(|cx| {
                if cx.button(ButtonIcon::Glyph(glyph::PLUS), "Add action") {
                    *self.add_open = !*self.add_open;
                }
                if cx.icon_button(ButtonIcon::Glyph(glyph::RECORD), "Record") {
                    let path = cx.child_path(Segment::Field("record-start"));
                    cx.intent(Intent::Edited(path));
                }
            });
            if *self.add_open {
                let base = match self.selected_action {
                    Some(id) => Path::action(id),
                    None => macro_path.clone(),
                };
                for meta in sqyre_next_domain::action_type_table() {
                    let icon = ButtonIcon::Painted(ActionIconSpec::for_type(meta.action_type));
                    if cx.button(icon, meta.label) {
                        let path = base.child(Segment::Named(meta.label));
                        cx.intent(Intent::Run(path, Command::New));
                        *self.add_open = false;
                    }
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
        cx.action_form(&mut draft.value);
        let path = Path::action(id);
        cx.update_strip(&path, "action", self.dirty);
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

fn key_label(key: sqyre_next_domain::Key) -> String {
    use sqyre_next_domain::Key;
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_domain::{ActionKind, ImageSearch, MouseButton};

    #[test]
    fn tree_rows_include_else_folder_when_visible() {
        let mut action = Action::new(ActionKind::ImageSearch(Box::default()));
        action.flags.else_enabled = Some(true);
        let rows = build_tree_rows(&action);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].node, TreeNode::Else(action.id));
        assert_eq!(rows[1].depth, 1);
    }

    #[test]
    fn press_icons_follow_input_and_state() {
        let press = Action::new(ActionKind::Press(sqyre_next_domain::Press::new(
            PressInput::Button(MouseButton::Right),
            PressState::Down,
        )));
        assert_eq!(icon_for(&press), ActionIconSpec::Mouse(MouseButton::Right));
        let _ = ImageSearch::default();
    }
}
