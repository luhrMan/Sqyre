//! The Macros page: the macro list, the action tree and its popups, the
//! Builders, the Variables view, and the forms on the right.

use sqyre_domain::{kind, Action, EntityId, ListSort, MacroMeta, NameKey, TagName};
use sqyre_persist::{Draft, UndoState};
use sqyre_ui::{
    glyph, ActionIconSpec, BarIcon, ButtonKind, Command, DescribedOption, GroupSwitch,
    GroupedListRow, GroupedMenu, HotkeyMark, Intent, Path, ProblemMark, RefOption, RowRename,
    RowRenameEvent, Segment, ShowCx, SideView, StripPicture, Submenu, TreeCommands, TreeNode,
    TreeRow, View,
};

use crate::name_edit::NameEdit;

/// What the macro page's middle shows (`shell.md`): one of the
/// centre views, switched at the left bar's foot. A kind exists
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
    fn strip(&self) -> StripPicture {
        let icon = match self {
            Self::Action(form) => form.icon.clone(),
            Self::Variable(_) => Some(MacroCenterKind::Variables.icon()),
        };
        StripPicture::Icon(icon.unwrap_or(MacroCenterKind::Tree.icon()))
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

    /// The button that switches the group named `label`, in its header.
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
/// does not load (in the trailing Untagged group). The whole list has the
/// same rows without the groups. Each has a `stand_in`
/// for where there is no room for its name. Every row of a
/// group is listed, collapsed or not — the tree view hides a
/// closed group's subtree — and leaves carry their depth, so the
/// nesting shows on the rows themselves.
#[derive(Clone, Debug, PartialEq)]
pub enum MacroListRow {
    Group {
        /// Its tag's [`group_key`]: the group's identity.
        key: String,
        /// The tag its header renames; none for a group that is no tag's, or
        /// of a program whose name is fixed.
        tag: Option<TagName>,
        /// The segment's display spelling (the one that sorts first).
        label: String,
        stand_in: ActionIconSpec,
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
        stand_in: ActionIconSpec,
        favorite: bool,
        hotkey: HotkeyMark,
        /// Why it cannot run and what was reported at it, unless that is
        /// marked nearer to it.
        problem: Option<ProblemMark>,
        depth: usize,
    },
    Broken {
        name: String,
        stand_in: ActionIconSpec,
        problem: ProblemMark,
        depth: usize,
    },
}

impl MacroListRow {
    fn depth(&self) -> usize {
        match self {
            Self::Group { depth, .. } | Self::Macro { depth, .. } | Self::Broken { depth, .. } => {
                *depth
            }
        }
    }

    fn problem(&self) -> Option<&ProblemMark> {
        match self {
            Self::Group { problem, .. } | Self::Macro { problem, .. } => problem.as_ref(),
            Self::Broken { problem, .. } => Some(problem),
        }
    }
}

/// What of the macro list a name field is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListName {
    Macro(EntityId<kind::Macro>),
    /// The last segment of this tag.
    Tag(TagName),
}

impl ListName {
    /// The row that is its field.
    fn node(&self) -> MacroListNode {
        match self {
            Self::Macro(id) => MacroListNode::Macro(*id),
            Self::Tag(tag) => MacroListNode::Group(group_key(tag.key().segments())),
        }
    }

    /// What a screen reader calls the field.
    fn label(&self) -> &'static str {
        match self {
            Self::Macro(_) => "Macro name",
            Self::Tag(_) => "Tag name",
        }
    }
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

/// The key of the group of the tag with these `segments`.
pub fn group_key(segments: &[NameKey]) -> String {
    let keys: Vec<String> = segments.iter().map(|key| format!("{key:?}")).collect();
    keys.join("/")
}

/// The key of the favorites' group. A tag's is the spelling of a `NameKey`, so
/// none is this.
pub const FAVORITES: &str = "favorites";

/// A group that stands in no other, with all its rows, its header first.
pub struct MacroGroup<'a> {
    pub key: &'a str,
    pub rows: &'a [MacroListRow],
}

/// The outermost groups of the list's `rows`.
pub fn groups(rows: &[MacroListRow]) -> impl Iterator<Item = MacroGroup<'_>> {
    let groups = rows.chunk_by(|_, next| next.depth() > 0);
    groups.filter_map(|rows| match rows.first()? {
        MacroListRow::Group { key, .. } => Some(MacroGroup { key, rows }),
        // Every macro stands in a group.
        MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
    })
}

/// Left: the favorites' icons, then each outermost group's, whose submenu
/// lists its macros, over the view tabs (`shell.md`). The submenu of the
/// magnifier is the whole list.
pub struct MacroListView<'a> {
    /// The groups with their macros, sorted by the app.
    pub macros: &'a [MacroListRow],
    /// Every macro once, filtered and sorted by the app.
    pub listed: &'a [MacroListRow],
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
    /// The centre view showing now (the tabs at the bar's foot).
    pub macro_view: MacroCenterKind,
    /// What has a name field for its row, if anything, and what is typed.
    pub renaming: &'a mut NameEdit<ListName>,
    /// Takes the tag whose header asks to be renamed.
    pub asked_tag: &'a mut Option<TagName>,
    /// Whether macros may be made, and the name typed saved, now.
    pub may_change: bool,
    /// The macros to start from.
    pub templates: &'a [DescribedOption],
}

impl View for MacroListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // The view-switch tabs are the bar's pinned foot (`layout.md`):
        // reserved before the icons scroll.
        self.show_view_tabs(cx);
        let rows = self.macros;
        cx.bar_list("macros", false, |cx| self.show_list(cx));
        // Lines part the magnifier, the favorites and the groups.
        if !rows.is_empty() {
            cx.bar_separator();
        }
        cx.scroll_vertical(|cx| {
            for group in groups(rows) {
                if group.key == FAVORITES {
                    self.show_favorites(cx, group.rows);
                    cx.bar_separator();
                } else {
                    self.show_group(cx, &group);
                }
            }
        });
    }
}

impl MacroListView<'_> {
    /// The favorites' icons, each of which selects its macro.
    fn show_favorites(&self, cx: &mut ShowCx<'_>, rows: &[MacroListRow]) {
        for row in rows {
            let MacroListRow::Macro {
                id,
                name,
                stand_in,
                favorite,
                hotkey,
                problem,
                ..
            } = row
            else {
                continue;
            };
            let icon = BarIcon {
                saved: &[],
                stand_in: stand_in.clone(),
                label: name,
                count: None,
                selected: self.selected == Some(*id),
                problem: problem.as_ref(),
            };
            let menu = GroupedMenu {
                path: Path::macro_(*id),
                favorite: *favorite,
                hotkey: *hotkey,
            };
            if cx.bar_macro(&icon, &menu).clicked {
                cx.intent(Intent::Select(menu.path));
            }
        }
    }

    /// The icon of `group` and, while it is open, the submenu of its macros.
    fn show_group(&mut self, cx: &mut ShowCx<'_>, group: &MacroGroup<'_>) {
        let MacroListRow::Group {
            key,
            label,
            stand_in,
            count,
            icons,
            ..
        } = &group.rows[0]
        else {
            return;
        };
        let problem =
            ProblemMark::merged(group.rows.iter().filter_map(MacroListRow::problem).cloned());
        let icon = BarIcon {
            saved: icons,
            stand_in: stand_in.clone(),
            label,
            count: Some(*count),
            selected: group.rows.iter().any(|row| self.is_selected(row)),
            problem: problem.as_ref(),
        };
        cx.bar_submenu(&icon, Submenu::Group(key.clone()), |cx| {
            let mut shown = self.grouped(group.rows);
            shown[0].stays_open = true;
            // Its icon stands beside it on the bar: here it says its name.
            shown[0].icons.clear();
            self.show_rows(cx, shown);
        });
    }

    /// Whether `row` is the selected macro's. A favorite's own icon says so.
    fn is_selected(&self, row: &MacroListRow) -> bool {
        match row {
            MacroListRow::Group { .. } => false,
            MacroListRow::Macro { id, favorite, .. } => !favorite && self.selected == Some(*id),
            MacroListRow::Broken { name, .. } => self.selected_broken == Some(name.as_str()),
        }
    }

    /// The whole list under its search.
    fn show_list(&mut self, cx: &mut ShowCx<'_>) {
        let names = RefOption::named(self.names);
        cx.search_row("macros", &names, Some(Command::New), self.query, self.sort);
        if self.listed.is_empty() {
            cx.empty_list(self.query, "No macros yet");
            if self.query.trim().is_empty() && self.may_change {
                cx.horizontal(|cx| {
                    let label = "Start from a template";
                    if cx.icon_button_kind(TEMPLATES_ICON, label, ButtonKind::Create, true, "") {
                        cx.open_submenu(Submenu::Templates);
                    }
                    cx.text("New here? Try a template");
                });
            }
            return;
        }
        let shown = self.grouped(self.listed);
        self.show_rows(cx, shown);
    }

    /// `rows` for the grouped tree view (`lists.md`, the one tree view): tag
    /// groups are its dirs, macros its leaves, each leaf at its group's
    /// depth. An unrunnable macro carries the problem mark beside a macro
    /// with a problem (I17).
    fn grouped(&self, rows: &[MacroListRow]) -> Vec<GroupedListRow<MacroListNode>> {
        rows.iter()
            .map(|row| match row {
                MacroListRow::Group {
                    key,
                    tag,
                    label,
                    depth,
                    count,
                    collapsed,
                    icons,
                    hotkeys,
                    problem,
                    ..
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
                    renames: tag.is_some(),
                    stays_open: false,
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
                    ..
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
                    renames: false,
                    stays_open: false,
                    icons: Vec::new(),
                    switch: None,
                    compact: false,
                },
                MacroListRow::Broken {
                    name,
                    problem,
                    depth,
                    ..
                } => GroupedListRow {
                    id: MacroListNode::Broken(name.clone()),
                    depth: *depth,
                    label: name.clone(),
                    count: None,
                    group: false,
                    open: true,
                    problem: Some(problem.clone()),
                    menu: None,
                    renames: false,
                    stays_open: false,
                    icons: Vec::new(),
                    switch: None,
                    compact: false,
                },
            })
            .collect()
    }

    /// The rows `shown` in a submenu. It stays open when one is clicked, for
    /// the double click that renames it.
    fn show_rows(&mut self, cx: &mut ShowCx<'_>, shown: Vec<GroupedListRow<MacroListNode>>) {
        let lines = cx.grouped_lines(&shown);
        cx.list_room(lines, |cx| self.show_tree(cx, &shown));
    }

    fn show_tree(&mut self, cx: &mut ShowCx<'_>, shown: &[GroupedListRow<MacroListNode>]) {
        let selected_node = match (self.selected, self.selected_broken) {
            (Some(id), _) => Some(MacroListNode::Macro(id)),
            (None, Some(name)) => Some(MacroListNode::Broken(name.to_string())),
            (None, None) => None,
        };
        let renamed = self.renaming.of();
        let rename = renamed.as_ref().map(|of| RowRename {
            id: of.node(),
            label: of.label(),
            help: super::rename_help(self.may_change),
            value: &mut self.renaming.text,
            asked_for: &mut self.renaming.asked_for,
        });
        let outcome = cx.grouped_rows(shown, selected_node, rename);
        if let Some((of, did)) = renamed.zip(outcome.renamed) {
            let path = match of {
                ListName::Macro(id) => Path::macro_(id),
                ListName::Tag(_) => cx.child_path(Segment::Field("tag")),
            };
            if did == RowRenameEvent::Changed {
                cx.intent(Intent::Edited(path.clone()));
            }
            if super::name_field_did(self.renaming, did, self.may_change) {
                cx.intent(super::name_entered(&path));
            }
        }
        if let Some(MacroListNode::Group(key)) = &outcome.rename_asked {
            *self.asked_tag = self.macros.iter().find_map(|row| match row {
                MacroListRow::Group { key: k, tag, .. } => tag.clone().filter(|_| k == key),
                MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
            });
            let path = cx.child_path(Segment::Field("tag-rename"));
            cx.intent(Intent::Edited(path));
        }
        // A group toggled (a click on its row beside the header, or a key):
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
            let switch = self.macros.iter().find_map(|row| match row {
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
                    let index = self.macros.iter().position(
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

    /// The centre-view tabs at the left bar's pinned foot
    /// (`shell.md`): icon buttons in landed order, the showing
    /// one selected, always visible (`layout.md`). Under them the templates'.
    fn show_view_tabs(&mut self, cx: &mut ShowCx<'_>) {
        cx.foot_tabs(Segment::Field("foot"), |cx| {
            for kind in MacroCenterKind::LANDED {
                let showing = *kind == self.macro_view;
                if cx.scrolled_tab_button(kind.icon(), kind.label(), showing, None) {
                    cx.intent(Intent::Select(kind.path()));
                }
            }
            cx.row_separator();
            cx.foot_submenu(
                TEMPLATES_ICON,
                "Templates",
                ButtonKind::Create,
                Submenu::Templates,
                |cx| cx.scroll_to_fit(|cx| show_templates(cx, self.templates)),
            );
        });
    }
}

/// The path a broken macro is commanded at (its only command is Delete).
pub fn broken_path() -> Path {
    Path::root().child(Segment::Field("broken"))
}

/// The control that is the action tree's search.
pub const TREE_SEARCH: &str = "tree-search";

/// The search over the action tree (`action-tree.md`).
pub struct TreeSearchView<'a> {
    pub query: &'a mut String,
    /// The names of all the macro's actions, for the search to suggest.
    pub names: &'a [String],
    /// The tree's rows are only what it found.
    pub searched: bool,
}

/// Centre: the selected macro's action tree and its toolbar — or, for a
/// macro that does not load, why not and its one command.
pub struct MacroCenterView<'a> {
    pub rows: &'a [TreeRow],
    pub search: TreeSearchView<'a>,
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
    /// Where the problems of the text are, each under its line.
    pub problems_at: Path,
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
        if cx.yaml_edit("Macro YAML", self.text, &self.problems_at) {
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

/// What the templates show as.
pub const TEMPLATES_ICON: ActionIconSpec = ActionIconSpec::Glyph(glyph::BOOK_OPEN);

/// The path below which each template is picked.
pub fn templates_path() -> Path {
    Path::named("templates")
}

/// The templates to pick one from.
fn show_templates(cx: &mut ShowCx<'_>, templates: &[DescribedOption]) {
    if let Some(index) = cx.described_picker("templates", templates) {
        let pick = templates_path().child(Segment::Index(index));
        cx.intent(Intent::Run(pick, Command::New));
    }
}

/// The popups of the action tree's search and of its bottom toolbar
/// (`shell.md`), at most one open.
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

    /// What `show` shows: this popup's button and, while it is the `open`
    /// one, the popup. A press on a closed one asks to open it.
    fn show(
        self,
        cx: &mut ShowCx<'_>,
        open: &mut Option<TreePopup>,
        show: impl FnOnce(&mut ShowCx<'_>, &mut bool),
    ) {
        let was = *open == Some(self);
        let mut now = was;
        show(cx, &mut now);
        if now && !was {
            cx.intent(Intent::Open(self.path()));
        }
        if was && !now {
            *open = None;
        }
    }
}

/// The path the macro's settings are edited at: below it, the section
/// a popup shows, then its fields.
pub fn macro_settings_path() -> Path {
    Path::named("macro-settings")
}

/// The prompt over the page while the mouse and keys are recorded.
pub(crate) fn show_recording(cx: &mut ShowCx<'_>, events: usize) {
    if cx.recorder_prompt(&format!("Recording… {events} events captured")) {
        let path = cx.child_path(Segment::Field("record-stop"));
        cx.intent(Intent::Edited(path));
    }
}

impl MacroCenterView<'_> {
    /// The search over the tree, with Add action at its right end.
    fn show_search(&mut self, cx: &mut ShowCx<'_>) {
        let popup = &mut *self.popup;
        let adding = if *popup == Some(TreePopup::AddActionAtEnd) {
            TreePopup::AddActionAtEnd
        } else {
            TreePopup::AddAction
        };
        let base = match self.selected_rows.first() {
            Some(row) if adding == TreePopup::AddAction => row.path(),
            _ => self.macro_path.clone(),
        };
        let names = RefOption::named(self.search.names);
        let query = &mut *self.search.query;
        let path = cx.child_path(Segment::Field("add-action"));
        let mut picked = false;
        let mut changed = false;
        adding.show(cx, popup, |cx, open| {
            let add = (&path, adding.icon(), adding.label());
            changed = cx.search_with_popup(("actions", &names), query, add, open, |cx| {
                if let Some(action_type) = cx.action_type_picker() {
                    let path = base.child(Segment::Named(action_type.label()));
                    cx.intent(Intent::Run(path, Command::New));
                    picked = true;
                }
            });
        });
        if picked {
            *popup = None;
        }
        if changed {
            let path = cx.child_path(Segment::Field(TREE_SEARCH));
            cx.intent(Intent::Edited(path));
        }
    }
}

impl View for MacroCenterView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if let Some(events) = self.recording_events {
            show_recording(cx, events);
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
            cx.panel_foot(Segment::Field("tree-actions"), |cx| {
                // Scrolls sideways where the panel is too narrow.
                cx.horizontal_scrolled(|cx| {
                    if cx.record_button("Record", true, "") {
                        let path = cx.child_path(Segment::Field("record-start"));
                        cx.intent(Intent::Edited(path));
                    }
                    if let Some(draft) = meta {
                        cx.space_before_last(TreePopup::SETTINGS.len());
                        for (setting, section) in TreePopup::SETTINGS {
                            let id = macro_settings_path().child(Segment::Named(section));
                            let (icon, label) = (setting.icon(), setting.label());
                            setting.show(cx, popup, |cx, open| {
                                cx.popup_button(
                                    &id,
                                    icon,
                                    label,
                                    ButtonKind::Neutral,
                                    open,
                                    |cx| {
                                        cx.form_section(&mut draft.value, section);
                                        cx.update_strip(&macro_path, "macro", dirty);
                                    },
                                );
                            });
                        }
                    }
                });
            });
            self.show_search(cx);
            if self.search.searched && self.rows.is_empty() {
                cx.empty_list(self.search.query, "");
            }
        }
        let (rows, searched) = (self.rows, self.search.searched);
        let commands = (!macro_path.is_root()).then(|| TreeCommands {
            blocked: (!self.may_change).then_some(super::CHANGE_BLOCKED),
            steps: super::history_steps(&self.undo)
                .into_iter()
                .filter_map(|(step, does)| Some((step, does?)))
                .collect(),
        });
        let outcome = cx.tree_view(
            rows,
            searched,
            &self.selected_rows,
            &self.run,
            commands.as_ref(),
        );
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
