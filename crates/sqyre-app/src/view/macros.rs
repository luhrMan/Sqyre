//! The Macros page: the macro list, the action tree and its popups, the
//! Builders, the Variables view, and the forms on the right.

use sqyre_domain::{kind, Action, EntityId, ListSort, MacroMeta, TagName};
use sqyre_persist::{Draft, UndoState};
use sqyre_ui::{
    glyph, ActionIconSpec, ButtonKind, Command, DescribedOption, GroupSwitch, GroupedListRow,
    GroupedMenu, HotkeyMark, Intent, Path, ProblemMark, RefOption, RowRename, RowRenameEvent,
    Segment, ShowCx, SideView, Strip, StripButton, StripPicture, TreeCommands, TreeNode, TreeRow,
    View,
};

use crate::name_edit::NameEdit;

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
    pub fn icon(self) -> ActionIconSpec {
        match self {
            MacroCenterKind::Tree => ActionIconSpec::Glyph(glyph::TREE_STRUCTURE),
            MacroCenterKind::Variables => ActionIconSpec::Glyph(glyph::BRACKETS_SQUARE),
            MacroCenterKind::AiBuilder => ActionIconSpec::Glyph(glyph::SPARKLE),
            MacroCenterKind::YamlBuilder => ActionIconSpec::Glyph(glyph::BRACKETS_CURLY),
        }
    }

    /// The view's name in its path.
    fn path_name(self) -> &'static str {
        match self {
            MacroCenterKind::Tree => "macro-view-tree",
            MacroCenterKind::Variables => "macro-view-variables",
            MacroCenterKind::AiBuilder => "macro-view-ai",
            MacroCenterKind::YamlBuilder => "macro-view-yaml",
        }
    }

    /// The view's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(self.path_name())
    }

    /// The landed centre view a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<MacroCenterKind> {
        let mut views = MacroCenterKind::LANDED.iter().copied();
        views.find(|view| view.path_name() == name)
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
}

impl SideView for RightFormView<'_> {
    /// The selected action's icon, or the Variables view's.
    fn strip(&self) -> Strip {
        let icon = match self {
            Self::Action(form) => form.icon.clone(),
            Self::Variable(_) => Some(MacroCenterKind::Variables.icon()),
        };
        Strip {
            picture: StripPicture::Icon(icon.unwrap_or(MacroCenterKind::Tree.icon())),
            mark: None,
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

    /// What the header of the group named `label` switches.
    fn button(&self, label: &str) -> GroupSwitch {
        GroupSwitch {
            icon: ActionIconSpec::Glyph(glyph::COMMAND),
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
        /// What is wrong with the macros it hides while it is closed.
        problem: Option<ProblemMark>,
    },
    Macro {
        id: EntityId<kind::Macro>,
        name: String,
        favorite: bool,
        hotkey: HotkeyMark,
        /// Why it cannot run and what was reported at it, unless that is
        /// marked nearer to it.
        problem: Option<ProblemMark>,
        depth: usize,
    },
    Broken {
        name: String,
        problem: ProblemMark,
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

/// A favorite macro's button on the closed list's strip.
#[derive(Clone, Debug)]
pub struct FavoriteMacro {
    pub id: EntityId<kind::Macro>,
    pub name: String,
    /// What stands for it there.
    pub initials: String,
}

pub struct MacroListView<'a> {
    /// Display rows, filtered, grouped and sorted by the app.
    pub macros: &'a [MacroListRow],
    /// The worst of the rows' marks, for the closed panel's strip.
    pub mark: Option<&'a ProblemMark>,
    /// The favorites, for that strip.
    pub favorites: &'a [FavoriteMacro],
    pub selected: Option<EntityId<kind::Macro>>,
    /// The broken macro selected by name, if any.
    pub selected_broken: Option<&'a str>,
    /// Every macro's name, for the search to suggest.
    pub names: &'a [String],
    pub query: &'a mut String,
    pub sort: &'a mut ListSort,
    /// Groups collapsed for this session, by joined segment keys.
    pub collapsed: &'a mut std::collections::HashSet<String>,
    /// The tags whose macros' hotkeys are armed; none arms them all.
    pub hotkey_tags: &'a mut Vec<TagName>,
    /// A header its program's icon names shows only its count beside it.
    pub compact_headers: bool,
    /// The centre view showing now (the left panel foot's tabs).
    pub macro_view: MacroCenterKind,
    /// The macro whose row is a name field, if any, and what is typed.
    pub renaming: &'a mut NameEdit<EntityId<kind::Macro>>,
    /// Whether macros may be made, and the name typed saved, now.
    pub may_change: bool,
    /// The macros to start from, and whether their popup is open.
    pub templates: &'a [DescribedOption],
    pub templates_open: &'a mut bool,
}

impl SideView for MacroListView<'_> {
    /// A list, and the worst of its rows' marks.
    fn strip(&self) -> Strip {
        Strip {
            picture: StripPicture::Icon(ActionIconSpec::Glyph(glyph::LIST_BULLETS)),
            mark: self.mark.cloned(),
        }
    }

    /// The favorite macros, then the middle's views.
    fn strip_buttons(&self) -> impl Iterator<Item = StripButton> {
        let favorites = self.favorites.iter().map(|favorite| StripButton {
            picture: StripPicture::Icon(ActionIconSpec::Initials(favorite.initials.clone())),
            label: favorite.name.clone(),
            selected: self.selected == Some(favorite.id),
            path: Path::macro_(favorite.id),
        });
        let views = MacroCenterKind::LANDED.iter().map(|kind| StripButton {
            picture: StripPicture::Icon(kind.icon()),
            label: kind.label().to_string(),
            selected: *kind == self.macro_view,
            path: kind.path(),
        });
        favorites.chain(views)
    }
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
        let (templates, templates_open) = (self.templates, &mut *self.templates_open);
        let names = RefOption::named(self.names);
        let outcome = cx.search_row_ending(
            ("macros", &names),
            Some(Command::New),
            self.query,
            self.sort,
            has_groups.then_some(any_collapsed),
            (1, |cx| show_templates(cx, templates, templates_open)),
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
            cx.empty_list(self.query, "No macros yet");
            if self.query.trim().is_empty() && self.may_change {
                cx.horizontal(|cx| {
                    let icon = ActionIconSpec::Glyph(glyph::BOOK_OPEN);
                    let label = "Start from a template";
                    if cx.icon_button_kind(icon, label, ButtonKind::Create, true, "") {
                        cx.intent(Intent::Open(templates_path()));
                    }
                    cx.text("New here? Try a template");
                });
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
                    problem,
                } => GroupedListRow {
                    switch: hotkeys.as_ref().map(|switch| switch.button(label)),
                    id: MacroListNode::Group(key.clone()),
                    depth: *depth,
                    label: label.clone(),
                    count: Some(*count),
                    group: true,
                    open: !collapsed,
                    problem: problem.clone(),
                    menu: None,
                    icons: icons.clone(),
                    compact: self.compact_headers,
                },
                MacroListRow::Macro {
                    id,
                    name,
                    favorite,
                    hotkey,
                    problem,
                    depth,
                } => GroupedListRow {
                    id: MacroListNode::Macro(*id),
                    depth: *depth,
                    label: name.clone(),
                    count: None,
                    group: false,
                    open: true,
                    problem: problem.clone(),
                    menu: Some(GroupedMenu {
                        path: Path::macro_(*id),
                        favorite: *favorite,
                        hotkey: *hotkey,
                    }),
                    icons: Vec::new(),
                    switch: None,
                    compact: false,
                },
                MacroListRow::Broken {
                    name,
                    problem,
                    depth,
                } => GroupedListRow {
                    id: MacroListNode::Broken(name.clone()),
                    depth: *depth,
                    label: name.clone(),
                    count: None,
                    group: false,
                    open: true,
                    problem: Some(problem.clone()),
                    menu: None,
                    icons: Vec::new(),
                    switch: None,
                    compact: false,
                },
            })
            .collect();
        let selected_node = match (selected, selected_broken) {
            (Some(id), _) => Some(MacroListNode::Macro(id)),
            (None, Some(name)) => Some(MacroListNode::Broken(name.to_string())),
            (None, None) => None,
        };
        let renamed = self.renaming.of();
        let rename = renamed.map(|id| RowRename {
            id: MacroListNode::Macro(id),
            label: "Macro name",
            help: super::rename_help(self.may_change),
            value: &mut self.renaming.text,
            asked_for: &mut self.renaming.asked_for,
        });
        let outcome = cx.grouped_rows(&grouped, selected_node, rename);
        if let Some((id, did)) = renamed.zip(outcome.renamed) {
            let path = Path::macro_(id);
            if did == RowRenameEvent::Changed {
                cx.intent(Intent::Edited(path.clone()));
            }
            if super::name_field_did(self.renaming, did, self.may_change) {
                cx.intent(super::name_entered(&path));
            }
        }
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

/// Centre: the selected macro's action tree and its toolbar — or, for a
/// macro that does not load, why not and its one command.
pub struct MacroCenterView<'a> {
    pub rows: &'a [TreeRow],
    /// The selected rows, the form's first.
    pub selected_rows: Vec<TreeNode>,
    /// What a run of this macro highlights.
    pub run: sqyre_ports::HighlightSnapshot,
    pub macro_path: Path,
    /// Whether the macro may change now.
    pub may_change: bool,
    /// What Undo and Redo would do now, for the tree's menu.
    pub undo: UndoState,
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
            ActionIconSpec::Glyph(glyph::SPARKLE),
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
            ActionIconSpec::Glyph(glyph::TRAY_ARROW_DOWN),
            "Import",
            ButtonKind::Create,
            !self.import.trim().is_empty(),
            "",
        ) {
            let path = cx.child_path(Segment::Field("ai-import"));
            cx.intent(Intent::Edited(path));
        }
    }
}

/// Centre, YAML Builder view: the selected macro's YAML as a
/// document (or a blank one to import), saved or imported through
/// the same Save command the strips emit.
pub struct YamlBuilderView<'a> {
    pub text: &'a mut String,
    /// Where Save is commanded (the macro, the broken macro, root).
    pub path: Path,
    /// Whether Save makes a new macro, no macro being selected.
    pub imports: bool,
    pub can_save: bool,
}

impl View for YamlBuilderView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // Shown before the text, which fills what is left.
        cx.panel_foot(Segment::Field("yaml-actions"), |cx| {
            let blocked = "Nothing changed, a macro is running, or the library is read-only";
            let pressed = if self.imports {
                cx.icon_button_kind(
                    ActionIconSpec::Glyph(glyph::TRAY_ARROW_DOWN),
                    "Import",
                    ButtonKind::Create,
                    self.can_save,
                    blocked,
                )
            } else {
                let disk = ActionIconSpec::Glyph(glyph::FLOPPY_DISK);
                cx.save_button(disk, "Save macro", self.can_save, blocked)
            };
            if pressed {
                cx.intent(Intent::Run(self.path.clone(), Command::Save));
            }
        });
        cx.text("Macro YAML");
        if cx.yaml_edit("Macro YAML", self.text) {
            let path = cx.child_path(Segment::Field("yaml"));
            cx.intent(Intent::Edited(path));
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
    pub problem: Option<ProblemMark>,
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
        let away = cx.list_away(|cx| {
            let mut took = false;
            for row in self.declared {
                let label = format!("{}: {}", row.name, row.kind_label);
                let selected = Some(row.id) == self.selected;
                if cx.marked_row(row.problem.as_ref(), |cx| {
                    cx.selectable_row(&label, selected)
                }) {
                    took = true;
                    cx.intent(Intent::Select(variable_path(row.id)));
                }
            }
            took
        });
        if away {
            cx.intent(Intent::Deselect(MacroCenterKind::Variables.path()));
        }
        cx.text("Runtime");
        if self.runtime.is_empty() {
            cx.text("No runtime variables");
        }
        cx.list(|cx| {
            for (name, value) in self.runtime {
                cx.row(|cx| cx.variable_line("", name, &format!("= {value}")));
            }
        });
        cx.text("Built-ins");
        cx.list(|cx| {
            for (name, description) in self.builtins {
                cx.row(|cx| cx.variable_line("", name, &format!("— {description}")));
            }
        });
    }
}

/// Right, Variables view: the selected declared variable's form
/// over its draft, with the Save strip naming what it saves.
pub struct VariableFormView<'a> {
    pub draft: Option<&'a mut Draft<sqyre_domain::VariableDecl>>,
    pub variable_id: Option<EntityId<kind::Variable>>,
    pub dirty: bool,
}

impl View for VariableFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Some(id) = self.variable_id else {
            cx.text("Select a variable");
            return;
        };
        let Some(draft) = self.draft.as_deref_mut() else {
            return;
        };
        super::draft_form(cx, &variable_path(id), "variable", self.dirty, |cx| {
            cx.form(&mut draft.value);
        });
    }
}

/// The path the templates are opened at, and below it each is picked at.
pub fn templates_path() -> Path {
    Path::named("templates")
}

/// The button of the templates and, while it is `open`, their popup.
fn show_templates(cx: &mut ShowCx<'_>, templates: &[DescribedOption], open: &mut bool) {
    let mut picked = false;
    let path = cx.child_path(Segment::Field("templates"));
    let icon = ActionIconSpec::Glyph(glyph::BOOK_OPEN);
    let button = (icon, "Templates", ButtonKind::Create);
    let stays = popup_button(cx, &path, &templates_path(), button, *open, |cx| {
        if let Some(index) = cx.described_picker("templates", templates) {
            let pick = templates_path().child(Segment::Index(index));
            cx.intent(Intent::Run(pick, Command::New));
            picked = true;
        }
    });
    *open = *open && stays && !picked;
}

/// The button at `path` and, while it is `open`, its popup. A press on a
/// closed one asks to open the surface at `surface`. Returns whether an open
/// one stays open.
fn popup_button(
    cx: &mut ShowCx<'_>,
    path: &Path,
    surface: &Path,
    (icon, label, kind): (ActionIconSpec, &str, ButtonKind),
    open: bool,
    contents: impl FnOnce(&mut ShowCx<'_>),
) -> bool {
    let mut now = open;
    cx.popup_button(path, icon, label, kind, &mut now, contents);
    if now && !open {
        cx.intent(Intent::Open(surface.clone()));
    }
    now && open
}

/// The popups on the action tree's bottom toolbar (`shell.md`), at
/// most one open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreePopup {
    AddAction,
    /// The same popup, whose pick goes to the macro's end whatever is
    /// selected: the tree's menu opens it.
    AddActionAtEnd,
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
            TreePopup::AddActionAtEnd => "add-action-at-end",
            TreePopup::Delays => "delays",
            TreePopup::Hotkey => "hotkey",
            TreePopup::Tags => "tags",
        })
    }

    /// The popup `path` asks to open.
    pub fn from_path(path: &Path) -> Option<Self> {
        [
            Self::AddAction,
            Self::AddActionAtEnd,
            Self::Delays,
            Self::Hotkey,
            Self::Tags,
        ]
        .into_iter()
        .find(|popup| popup.path() == *path)
    }

    /// The button's name.
    fn label(self) -> &'static str {
        match self {
            TreePopup::AddAction | TreePopup::AddActionAtEnd => "Add action",
            TreePopup::Delays => "Delays",
            TreePopup::Hotkey => "Hotkey",
            TreePopup::Tags => "Tags",
        }
    }

    fn icon(self) -> ActionIconSpec {
        ActionIconSpec::Glyph(match self {
            TreePopup::AddAction | TreePopup::AddActionAtEnd => glyph::PLUS,
            TreePopup::Delays => glyph::TIMER,
            TreePopup::Hotkey => glyph::COMMAND,
            TreePopup::Tags => glyph::TAG,
        })
    }

    fn kind(self) -> ButtonKind {
        match self {
            TreePopup::AddAction | TreePopup::AddActionAtEnd => ButtonKind::Create,
            TreePopup::Delays | TreePopup::Hotkey | TreePopup::Tags => ButtonKind::Neutral,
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
        let button = (self.icon(), self.label(), self.kind());
        let stays = popup_button(cx, path, &self.path(), button, was, contents);
        if was && !stays {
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
            self.yaml.show(cx);
            return;
        }
        if self.view == MacroCenterKind::AiBuilder {
            cx.scroll_vertical(|cx| self.ai.show(cx));
            return;
        }
        if let Some((name, error)) = &self.broken {
            super::show_broken(cx, name, error, broken_path(), self.broken_delete_enabled);
            if let Some((path, message)) = &self.confirm_delete {
                cx.delete_prompt(path, message);
            }
            return;
        }
        let macro_path = self.macro_path.clone();
        if let Some((path, message)) = &self.confirm_delete {
            cx.delete_prompt(path, message);
        }
        if self.view == MacroCenterKind::Variables {
            cx.scroll_vertical(|cx| self.variables.show(cx));
            return;
        }
        // The tree's own button area (`layout.md`): pinned at
        // the centre's foot, shown before the tree's scroll
        // area fills the panel, so its buttons are always
        // visible. Its popups open over the tree.
        if !macro_path.is_root() {
            let popup = &mut *self.popup;
            let meta = &mut self.meta;
            let dirty = self.meta_dirty;
            let adding = if *popup == Some(TreePopup::AddActionAtEnd) {
                TreePopup::AddActionAtEnd
            } else {
                TreePopup::AddAction
            };
            let base = match self.selected_rows.first() {
                Some(row) if adding == TreePopup::AddAction => row.path(),
                _ => macro_path.clone(),
            };
            cx.panel_foot(Segment::Field("tree-actions"), |cx| {
                // Scrolls sideways where the panel is too narrow.
                cx.horizontal_scrolled(|cx| {
                    let mut picked = false;
                    let add = cx.child_path(Segment::Field("add-action"));
                    adding.show(cx, &add, popup, |cx| {
                        if let Some(action_type) = cx.action_type_picker() {
                            let path = base.child(Segment::Named(action_type.label()));
                            cx.intent(Intent::Run(path, Command::New));
                            picked = true;
                        }
                    });
                    if picked {
                        *popup = None;
                    }
                    if cx.record_button("Record", true, "") {
                        let path = cx.child_path(Segment::Field("record-start"));
                        cx.intent(Intent::Edited(path));
                    }
                    if let Some(draft) = meta {
                        cx.space_before_last(TreePopup::SETTINGS.len());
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
        let commands = (!macro_path.is_root()).then(|| TreeCommands {
            blocked: (!self.may_change).then_some(super::CHANGE_BLOCKED),
            steps: super::history_steps(&self.undo)
                .into_iter()
                .filter_map(|(step, does)| Some((step, does?)))
                .collect(),
        });
        let outcome = cx.tree_view(rows, &self.selected_rows, &self.run, commands.as_ref());
        if outcome.cleared {
            cx.intent(Intent::SelectRows(Vec::new()));
        } else {
            match outcome.selected[..] {
                [] => {}
                // The selected one too: its form may stand behind the
                // macro's settings (`shell.md`).
                [row] => cx.intent(Intent::Select(row.path())),
                _ => cx.intent(Intent::SelectRows(outcome.selected)),
            }
        }
        if let Some(moved) = outcome.moved {
            cx.intent(Intent::MoveActions(moved));
        }
        if let (Some(down), Some(row)) = (outcome.nudge, self.selected_rows.first()) {
            // The keyboard twin of a drag: the same Move command the
            // dispatch gates and applies everywhere else.
            let direction = if down { "move-down" } else { "move-up" };
            let path = row.path().child(Segment::Field(direction));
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
                sqyre_ui::TreeMenuPick::PasteAt(row) => paste_here(cx, &row.path()),
                sqyre_ui::TreeMenuPick::PasteAtEnd => paste_here(cx, &macro_path),
                sqyre_ui::TreeMenuPick::AddAtEnd => {
                    cx.intent(Intent::Open(TreePopup::AddActionAtEnd.path()));
                }
                sqyre_ui::TreeMenuPick::Step(step) => cx.intent(step.intent()),
            }
        }
    }
}

/// Paste where `path` says: by the tree row it is of, or at the end of the
/// macro.
fn paste_here(cx: &mut ShowCx<'_>, path: &Path) {
    cx.intent(Intent::Edited(path.child(Segment::Field("paste-here"))));
    cx.request_paste();
}

/// Right: the selected action's form over its draft, with the
/// Save strip naming what it saves.
pub struct ActionFormView<'a> {
    pub draft: Option<&'a mut Draft<Action>>,
    pub action_id: Option<EntityId<kind::Action>>,
    /// The selected action's icon in the tree, for the panel's strip.
    pub icon: Option<ActionIconSpec>,
    pub dirty: bool,
}

impl View for ActionFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let Some(id) = self.action_id else {
            cx.text("Select an action");
            return;
        };
        let Some(draft) = self.draft.as_deref_mut() else {
            return;
        };
        let path = Path::action(id);
        let dirty = self.dirty;
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.horizontal(|cx| {
                cx.update_strip(&path, "action", dirty);
                if cx.icon_button(ActionIconSpec::Glyph(glyph::LIST_BULLETS), "Logs") {
                    cx.intent(Intent::Open(path.child(Segment::Named("logs"))));
                }
            });
        });
        cx.scroll_vertical(|cx| cx.action_form(&mut draft.value));
    }
}
