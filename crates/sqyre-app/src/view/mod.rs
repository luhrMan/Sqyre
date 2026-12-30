//! The app's view types: the root, its pages, the toolbar and the status
//! line. View types carry only borrowed state and cached derived data; every
//! mutation goes out as an intent.

pub mod data;
pub mod macros;
pub mod overlays;
pub mod settings;
pub mod summary;

use sqyre_persist::UndoState;
use sqyre_theme::Space;
use sqyre_ui::{
    glyph, ActionIconSpec, Command, HistoryStep, Intent, Path, ProblemMark, Problems, RowRename,
    RowRenameEvent, Segment, Severity, ShowCx, SidePanel, TitlePart, View,
};

use crate::name_edit::NameEdit;
use crate::title::TitleOf;
use crate::updates::UpdateNotice;
use crate::view::data::DataPageView;
use crate::view::macros::MacroPageView;
use crate::view::overlays::{palette_path, ShellOverlaysView};
use crate::view::settings::SettingsPageView;

/// The root value: the toolbar and the current page.
#[derive(View)]
pub struct SqyreRoot<'a> {
    #[field(place = Toolbar)]
    pub toolbar: ToolbarView<'a>,
    pub page: PageView<'a>,
}

#[derive(View)]
pub enum PageView<'a> {
    Macros(Box<MacroPageView<'a>>),
    Data(Box<DataPageView<'a>>),
    Settings(Box<SettingsPageView<'a>>),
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
    pub fn icon(self) -> ActionIconSpec {
        match self {
            PageKind::Macros => ActionIconSpec::Glyph(glyph::HOUSE),
            PageKind::Data => ActionIconSpec::Glyph(glyph::DATABASE),
            PageKind::Settings => ActionIconSpec::Glyph(glyph::GEAR),
        }
    }

    /// The page's name in its path.
    fn path_name(self) -> &'static str {
        match self {
            PageKind::Macros => "page-macros",
            PageKind::Data => "page-data",
            PageKind::Settings => "page-settings",
        }
    }

    /// The page's path: the tab's `Select` target.
    pub fn path(self) -> Path {
        Path::named(self.path_name())
    }

    /// The landed page a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<PageKind> {
        let mut pages = PageKind::LANDED.iter().copied();
        pages.find(|page| page.path_name() == name)
    }
}

/// Two rows: the brand shield with the title in the middle, then the
/// panel toggles with the page tabs and Run beside the left one and Undo
/// and Redo beside the right one, and the status line in the space they
/// leave.
pub struct ToolbarView<'a> {
    /// Landed pages, in tab order.
    pub pages: &'a [PageKind],
    /// The page showing now.
    pub current: PageKind,
    /// Only on Macros.
    pub run_button: Option<RunButton>,
    pub running_macro: Option<String>,
    pub undo: UndoState,
    /// Whether the left panel shows (its toggle's label and the
    /// saved setting move together, `shell.md`).
    pub left_open: bool,
    /// Whether the right panel shows.
    pub right_open: bool,
    pub(crate) title: TitleView<'a>,
    pub status: StatusView<'a>,
}

impl ToolbarView<'_> {
    fn panel_toggle(cx: &mut ShowCx<'_>, side: SidePanel, open: bool) {
        let (icon, label) = match (side, open) {
            (SidePanel::Left, true) => (ActionIconSpec::PanelLeft, "Hide left panel"),
            (SidePanel::Left, false) => (ActionIconSpec::PanelLeft, "Show left panel"),
            (SidePanel::Right, true) => (ActionIconSpec::PanelRight, "Hide right panel"),
            (SidePanel::Right, false) => (ActionIconSpec::PanelRight, "Show right panel"),
        };
        if cx.icon_button(icon, label) {
            cx.intent(side.toggle());
        }
    }
}

impl View for ToolbarView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.window_drag_bar();
        cx.horizontal(|cx| {
            // The brand shield is the toolbar's first button, top-left: it
            // opens the command palette, or stops the macro that runs
            // (`shell.md`).
            if cx.brand_button(self.running_macro.as_deref()) {
                cx.intent(match self.running_macro {
                    Some(_) => Intent::Run(Path::root(), Command::StopRun),
                    None => Intent::Open(palette_path()),
                });
            }
            self.title.show(cx);
        });
        cx.horizontal(|cx| {
            Self::panel_toggle(cx, SidePanel::Left, self.left_open);
            cx.row_separator();
            for page in self.pages {
                if cx.tab_button(page.icon(), page.label(), *page == self.current) {
                    cx.intent(Intent::Select(page.path()));
                }
            }
            cx.row_separator();
            if let Some(run) = self.run_button {
                run.show(cx);
            }
            cx.trailing(|cx| {
                // From the right end, so these read line, Undo, Redo, line, toggle.
                Self::panel_toggle(cx, SidePanel::Right, self.right_open);
                cx.row_separator();
                for (step, does) in history_steps(&self.undo).into_iter().rev() {
                    let icon = ActionIconSpec::Glyph(step.icon());
                    let tip = does.as_deref().unwrap_or(step.label());
                    if cx.icon_button_tipped(icon, step.label(), does.is_some(), tip) {
                        cx.intent(step.intent());
                    }
                }
                cx.row_separator();
                cx.space(Space::Lg);
                cx.horizontal(|cx| {
                    if let Some(name) = &self.running_macro {
                        cx.text(&format!("Running {name}"));
                    }
                    self.status.show(cx);
                });
            });
        });
    }
}

/// The toolbar's Run on Macros, for the selected macro, which is Stop while
/// a macro runs (`shell.md`).
#[derive(Clone, Copy, Debug)]
pub struct RunButton {
    /// A macro runs, the selected one or another.
    pub running: bool,
    pub can_run: bool,
}

impl RunButton {
    fn show(self, cx: &mut ShowCx<'_>) {
        let (pressed, command) = if self.running {
            let stop = cx.icon_button(ActionIconSpec::Glyph(glyph::STOP), "Stop");
            (stop, Command::StopRun)
        } else {
            let tip = "Select a runnable macro";
            (cx.run_button(self.can_run, tip), Command::RunMacro)
        };
        if pressed {
            cx.intent(Intent::Run(Path::root(), command));
        }
    }
}

/// The names of what the page shows, in the middle of the toolbar's first
/// row; a double click makes one a field (`shell.md`).
pub(crate) struct TitleView<'a> {
    /// Each with what it renames, if anything.
    pub(crate) parts: Vec<TitlePart<Option<TitleOf>>>,
    pub(crate) typed: &'a mut NameEdit<TitleOf>,
    /// Whether the name typed may be saved now.
    pub(crate) may_change: bool,
}

impl View for TitleView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let renamed = self.typed.of();
        let rename = renamed.map(|of| RowRename {
            id: Some(of),
            label: "New name",
            help: rename_help(self.may_change),
            value: &mut self.typed.text,
            asked_for: &mut self.typed.asked_for,
        });
        let outcome = cx.title_row(&self.parts, rename);
        if let Some(of) = outcome.asked.flatten() {
            let path = of.path().child(Segment::Field("title-rename"));
            cx.intent(Intent::Edited(path));
        }
        if let Some((of, did)) = renamed.zip(outcome.renamed) {
            let entered = of.path().child(Segment::Field("title-enter"));
            if name_field_did(self.typed, did, self.may_change) {
                cx.intent(Intent::Edited(entered));
            }
        }
    }
}

/// Follow what the field of `typed` did: Esc closes it, and so does leaving
/// it with nothing typed to come back to. Whether to save the name.
fn name_field_did<T: Copy + PartialEq>(
    typed: &mut NameEdit<T>,
    did: RowRenameEvent,
    may_change: bool,
) -> bool {
    match did {
        RowRenameEvent::Submitted => return may_change,
        RowRenameEvent::Cancelled => typed.close(),
        RowRenameEvent::Left if !typed.is_dirty() => typed.close(),
        RowRenameEvent::Changed | RowRenameEvent::Left => {}
    }
    false
}

/// Undo, then Redo, each with what its button or menu item says it would
/// do. None while there is no such step.
fn history_steps(undo: &UndoState) -> [(HistoryStep, Option<String>); 2] {
    let steps = [
        (HistoryStep::Undo, &undo.undo),
        (HistoryStep::Redo, &undo.redo),
    ];
    steps.map(|(step, did)| {
        let does = did.as_ref().map(|did| format!("{}: {did}", step.label()));
        (step, does)
    })
}

/// The one status line: problem counts, newest first. A new
/// problem pops its tooltip once (I17); warnings dismiss here,
/// errors stay while their cause holds. What was just undone or redone
/// shows for a moment before warnings and updates, never before errors.
/// Its buttons lead, so a long text never pushes them out of reach.
pub struct StatusView<'a> {
    pub errors: usize,
    pub warnings: usize,
    /// Every problem, on one mark.
    pub mark: Option<ProblemMark>,
    /// The newest problem's message.
    pub first: String,
    /// Where that newest problem sits, for a click on the text.
    pub newest: Option<Path>,
    pub newest_since: u64,
    pub seen_since: &'a mut u64,
    /// What was just undone or redone.
    pub note: Option<String>,
    /// Shown when there is no problem to show.
    pub update: Option<UpdateNotice>,
}

impl<'a> StatusView<'a> {
    pub fn of(
        problems: &Problems,
        seen_since: &'a mut u64,
        note: Option<String>,
        update: Option<UpdateNotice>,
    ) -> Self {
        let count = |severity| problems.iter().filter(|p| p.severity == severity).count();
        let newest = problems.iter().max_by_key(|p| p.since);
        Self {
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
            mark: ProblemMark::of(problems.iter()),
            first: newest.map(|p| p.message.clone()).unwrap_or_default(),
            newest: newest.map(|p| p.scope.clone()),
            newest_since: newest.map_or(0, |p| p.since),
            seen_since,
            note,
            update,
        }
    }

    fn show_mark(&self, cx: &mut ShowCx<'_>) {
        if let Some(mark) = &self.mark {
            cx.problem_mark(mark);
        }
    }

    /// A click on the problem text goes to the newest problem the line names.
    fn go_from_text(&self, cx: &mut ShowCx<'_>, text: &str) {
        if cx.text_button(text) {
            if let Some(path) = &self.newest {
                cx.intent(Intent::GoTo(path.clone()));
            }
        }
    }
}

impl View for StatusView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        if self.errors > 0 {
            let first = self.first.clone();
            cx.show_problem_once(self.newest_since, self.seen_since, &first);
            self.show_mark(cx);
            self.go_from_text(cx, &format!("{} problem(s): {first}", self.errors));
        } else if let Some(note) = &self.note {
            cx.text(note);
        } else if self.warnings > 0 {
            let first = self.first.clone();
            cx.show_problem_once(self.newest_since, self.seen_since, &first);
            let warnings = self.warnings;
            if cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Dismiss warnings") {
                cx.intent(Intent::Run(Path::root(), Command::DismissWarnings));
            }
            self.show_mark(cx);
            self.go_from_text(cx, &format!("{warnings} warning(s)"));
        } else if let Some(update) = &self.update {
            let (text, action) = match update {
                UpdateNotice::Available(version) => (
                    format!("Sqyre {version} is available"),
                    (
                        glyph::DOWNLOAD_SIMPLE,
                        "Download and install",
                        "update-install",
                    ),
                ),
                UpdateNotice::Installed(version) => (
                    format!("Sqyre {version} is installed"),
                    (glyph::ARROW_CLOCKWISE, "Restart Sqyre", "update-restart"),
                ),
            };
            for (icon, label, field) in [
                (glyph::NEWSPAPER, "What's new", "update-notes"),
                action,
                (glyph::X, "Later", "update-dismiss"),
            ] {
                if cx.icon_button(ActionIconSpec::Glyph(icon), label) {
                    cx.intent(Intent::Edited(Path::root().child(Segment::Field(field))));
                }
            }
            cx.text(&text);
        }
    }
}

/// The root the shell shows: the derived root (toolbar, page) first,
/// then the page-shell overlays over it.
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

/// Why a button that changes the library stands disabled.
pub(crate) const CHANGE_BLOCKED: &str = "A macro is running, or the library is read-only";

/// The centre for a selected macro or program that does not load: why,
/// and the Delete commanded at `path`.
fn show_broken(cx: &mut ShowCx<'_>, name: &str, error: &str, path: Path, may_delete: bool) {
    cx.text(&format!("{name} does not load"));
    cx.text(error);
    if cx.icon_button_kind(
        ActionIconSpec::Glyph(glyph::TRASH),
        "Delete",
        sqyre_ui::ButtonKind::Danger,
        may_delete,
        CHANGE_BLOCKED,
    ) {
        cx.intent(Intent::Run(path, Command::Delete));
    }
}

/// Enter in the field of the name of what `path` names: save what was
/// typed. Rename commanded at `path` opens that field instead.
pub(crate) fn name_entered(path: &Path) -> Intent {
    Intent::Edited(path.child(Segment::Field("name-enter")))
}

/// What a name field's icon says of renaming, which Enter in the
/// field does (`entities.md`).
fn rename_help(enabled: bool) -> &'static str {
    if enabled {
        "Press Enter to rename"
    } else {
        "Renaming is unavailable: a macro is running, the library is read-only, or this name is fixed"
    }
}

/// A form over a draft of what `path` names (`fields.md`): the strip
/// that saves it, `what` it is, at the panel's foot, and its `fields`
/// scrolling above.
fn draft_form(
    cx: &mut ShowCx<'_>,
    path: &Path,
    what: &str,
    dirty: bool,
    fields: impl FnOnce(&mut ShowCx<'_>),
) {
    cx.panel_foot(Segment::Field("actions"), |cx| {
        cx.update_strip(path, what, dirty);
    });
    cx.scroll_vertical(fields);
}

/// A command to run in a terminal, and the button that copies it.
fn show_command(cx: &mut ShowCx<'_>, command: &str) {
    cx.horizontal(|cx| {
        cx.row_text(command, 1, None);
        if cx.icon_button(ActionIconSpec::Glyph(glyph::COPY), "Copy command") {
            cx.copy_text(command);
        }
    });
}
