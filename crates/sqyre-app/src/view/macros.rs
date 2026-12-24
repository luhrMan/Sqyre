//! The Macros page: the macro list, the action tree and its popups, the
//! Builders, the Variables view, and the forms on the right.

use sqyre_domain::{kind, Action, EntityId, EntityKind, MacroMeta, TagName};
use sqyre_persist::Draft;
use sqyre_theme::Space;
use sqyre_ui::{
    glyph, ActionIconSpec, ButtonIcon, Command, GroupSwitch, GroupedListRow, GroupedMenu, Intent,
    Path, RefOption, Segment, ShowCx, TreeRow, View,
};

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

/// A tag group's hotkey switch (`global-keys.md`, Hotkey tags).
#[derive(Clone, Debug, PartialEq)]
pub struct HotkeySwitch {
    /// The tag it chooses; blank for untagged macros.
    pub tag: TagName,
    pub state: HotkeySwitchState,
    /// The focused program chooses the tags (`global-keys.md`).
    pub follows: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeySwitchState {
    Off,
    On,
    /// A tag above this one is chosen, which picks this one too.
    Covered,
}

impl HotkeySwitch {
    /// The switch for `tag` while `chosen` are the chosen tags.
    pub fn of(tag: TagName, chosen: &[TagName], follows: bool) -> Self {
        let state = if chosen.contains(&tag) {
            HotkeySwitchState::On
        } else if chosen
            .iter()
            .any(|c| !c.key().is_empty() && tag.key().is_under(c.key()))
        {
            HotkeySwitchState::Covered
        } else {
            HotkeySwitchState::Off
        };
        Self {
            tag,
            state,
            follows,
        }
    }

    /// Choose the tag, or drop it when chosen. Choosing one drops the
    /// chosen tags under it, which it picks.
    fn toggle(&self, chosen: &mut Vec<TagName>) {
        match self.state {
            HotkeySwitchState::On => chosen.retain(|c| *c != self.tag),
            HotkeySwitchState::Off => {
                if !self.tag.key().is_empty() {
                    chosen.retain(|c| !c.key().is_under(self.tag.key()));
                }
                chosen.push(self.tag.clone());
            }
            HotkeySwitchState::Covered => {}
        }
    }

    /// The header button showing it, on the group named `label`.
    fn button(&self, label: &str) -> GroupSwitch {
        GroupSwitch {
            icon: ButtonIcon::Glyph(glyph::COMMAND),
            label: format!("Hotkeys of {label}"),
            on: self.state != HotkeySwitchState::Off,
            blocked: if self.follows {
                Some("The focused program chooses the hotkey tags".to_string())
            } else {
                (self.state == HotkeySwitchState::Covered)
                    .then(|| "The tag above already includes this one".to_string())
            },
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
        /// The header's hotkey switch; none on a group that holds only
        /// macros that do not load.
        hotkeys: Option<HotkeySwitch>,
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
    /// The tags whose macros' hotkeys are armed; none arms them all.
    pub hotkey_tags: &'a mut Vec<TagName>,
    /// A header its program's icon names shows only its count beside it.
    pub compact_headers: bool,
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
                    hotkeys,
                } => GroupedListRow {
                    switch: hotkeys.as_ref().map(|switch| switch.button(label)),
                    id: MacroListNode::Group(key.clone()),
                    depth: *depth,
                    label: format!("{label} ({count})"),
                    group: true,
                    open: !collapsed,
                    problem: false,
                    menu: None,
                    icons: icons.clone(),
                    compact: self.compact_headers.then(|| format!("({count})")),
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
                    switch: None,
                    compact: None,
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
                    switch: None,
                    compact: None,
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
        if let Some(MacroListNode::Group(key)) = &outcome.switched {
            let switch = macros.iter().find_map(|row| match row {
                MacroListRow::Group {
                    key: k, hotkeys, ..
                } if k == key => hotkeys.as_ref(),
                _ => None,
            });
            if let Some(switch) = switch {
                switch.toggle(self.hotkey_tags);
                let path = cx.child_path(Segment::Field("hotkey-tags"));
                cx.intent(Intent::Edited(path));
            }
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
    /// The selected actions, the form's first.
    pub selected_actions: Vec<EntityId<kind::Action>>,
    /// What a run of this macro highlights.
    pub run: sqyre_ports::HighlightSnapshot,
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

    /// The path opening this popup is asked for at.
    pub fn path(self) -> Path {
        Path::named(match self {
            TreePopup::AddAction => "add-action",
            TreePopup::Delays => "delays",
            TreePopup::Hotkey => "hotkey",
            TreePopup::Tags => "tags",
        })
    }

    /// The popup `path` asks to open.
    pub fn from_path(path: &Path) -> Option<Self> {
        [Self::AddAction, Self::Delays, Self::Hotkey, Self::Tags]
            .into_iter()
            .find(|popup| popup.path() == *path)
    }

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
        if now && !was {
            cx.intent(Intent::Open(self.path()));
        } else if was && !now {
            *open = None;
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
            let base = match self.selected_actions.first() {
                Some(id) => Path::action(*id),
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
                    if cx.icon_button(ButtonIcon::Glyph(glyph::CLIPBOARD), "Paste") {
                        cx.request_paste();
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
        let outcome = cx.tree_view(rows, &self.selected_actions, &self.run);
        match outcome.selected[..] {
            [] => {}
            // The selected one too: its form may stand behind the
            // macro's settings (`shell.md`).
            [id] => cx.intent(Intent::Select(Path::action(id))),
            _ => cx.intent(Intent::SelectActions(outcome.selected)),
        }
        if let Some(moved) = outcome.moved {
            cx.intent(Intent::MoveActions(moved));
        }
        if let (Some(down), Some(id)) = (outcome.nudge, self.selected_actions.first()) {
            // The keyboard twin of a drag: the same Move command the
            // dispatch gates and applies everywhere else.
            let direction = if down { "move-down" } else { "move-up" };
            let path = Path::action(*id).child(Segment::Field(direction));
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
                sqyre_ui::TreeMenuPick::Copy(id) => {
                    cx.intent(Intent::Run(Path::action(id), Command::Copy));
                }
                sqyre_ui::TreeMenuPick::Cut(id) => {
                    cx.intent(Intent::Run(Path::action(id), Command::Cut));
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
    /// Whether new actions of its type start with a saved default.
    pub has_default: bool,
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
                if cx.icon_button(ButtonIcon::Glyph(glyph::STAR), "Use as the default") {
                    let path = path.child(Segment::Field("default-save"));
                    cx.intent(Intent::Edited(path));
                }
                let eraser = ButtonIcon::Glyph(glyph::ERASER);
                if self.has_default && cx.icon_button(eraser, "Forget the default") {
                    let path = path.child(Segment::Field("default-clear"));
                    cx.intent(Intent::Edited(path));
                }
            });
        });
        cx.scroll_vertical(|cx| cx.action_form(&mut draft.value));
    }
}
