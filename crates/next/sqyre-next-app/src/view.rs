//! The Macros page view types (the slice): root, toolbar, status,
//! macro list, action tree with rename, and the selected action's
//! form. View types carry only borrowed state and cached derived
//! data; every mutation goes out as an intent.

use sqyre_next_domain::{
    kind, Action, ActionKind, EntityId, EntityKind, LoopJumpMode, PressInput, PressState,
    TreeNodeRef,
};
use sqyre_next_persist::{Draft, UndoState};
use sqyre_next_ui::{
    glyph, ActionIconSpec, ButtonIcon, Command, Intent, Path, ShowCx, TreeNode, TreeRow, View,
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
    Macros(MacroPageView<'a>),
}

/// One primary page. A variant exists only once its page has landed;
/// the toolbar shows a tab for each landed page, in `shell.md`
/// order (Macros, Data Editor, Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Macros,
}

impl PageKind {
    /// The pages that have landed, in tab order.
    pub const LANDED: &'static [PageKind] = &[PageKind::Macros];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            PageKind::Macros => "Macros",
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ButtonIcon {
        match self {
            PageKind::Macros => ButtonIcon::Glyph(glyph::HOUSE),
        }
    }

    /// The page's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(match self {
            PageKind::Macros => "page-macros",
        })
    }

    /// The landed page a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<PageKind> {
        match name {
            "page-macros" => Some(PageKind::Macros),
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

/// The Macros page: list left, tree centre, the selected action's
/// form right. Field order is reading order only; the derive shows
/// placed fields in panel-safe order (centre last).
#[derive(View)]
pub struct MacroPageView<'a> {
    #[field(place = Left)]
    pub list: MacroListView<'a>,
    #[field(place = Center)]
    pub center: MacroCenterView<'a>,
    #[field(place = Right)]
    pub form: ActionFormView<'a>,
}

pub struct MacroListView<'a> {
    /// Display rows (filtered and sorted by the app): id, name,
    /// runnable, has a problem.
    pub macros: &'a [(EntityId<kind::Macro>, String, bool, bool)],
    pub selected: Option<EntityId<kind::Macro>>,
    pub query: &'a mut String,
    pub sort: &'a mut sqyre_next_ui::SortDir,
}

impl View for MacroListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.search_row("macros", Some(Command::New), self.query, Some(self.sort));
        let macros = self.macros;
        let selected = self.selected;
        if macros.is_empty() {
            if self.query.trim().is_empty() {
                cx.text("No macros yet");
            } else {
                cx.text(&format!("No match for \"{}\"", self.query.trim()));
            }
            return;
        }
        let total = macros.len();
        cx.virtual_rows(total, |cx, index| {
            let (id, name, runnable, problem) = &macros[index];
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
        });
    }
}

/// Centre: the selected macro's name row, then its action tree.
pub struct MacroCenterView<'a> {
    pub rows: &'a [TreeRow],
    pub selected_action: Option<EntityId<kind::Action>>,
    pub macro_path: Path,
    pub rename_text: &'a mut String,
    /// Whether Rename may run (the app's enablement table).
    pub rename_enabled: bool,
    /// A delete awaiting confirmation: its path and prompt message.
    pub confirm_delete: Option<(Path, String)>,
}

impl View for MacroCenterView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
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
