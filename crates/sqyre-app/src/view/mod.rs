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
use sqyre_ui::{glyph, ActionIconSpec, ButtonIcon, Command, Intent, Path, Segment, ShowCx, View};

use crate::updates::UpdateNotice;
use crate::view::data::DataPageView;
use crate::view::macros::MacroPageView;
use crate::view::overlays::{palette_path, ShellOverlaysView};
use crate::view::settings::SettingsPageView;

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
    /// Run has a halo while it can be pressed (a setting).
    pub run_glow: bool,
    pub undo: UndoState,
    /// Whether the left panel shows (its toggle's label and the
    /// saved setting move together, `shell.md`).
    pub left_open: bool,
    /// Whether the right panel shows.
    pub right_open: bool,
}

impl View for ToolbarView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.window_drag_bar();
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
                if cx.run_button(self.can_run, self.run_glow, tip) {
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
            cx.window_buttons();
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
    /// Shown when there is no problem to show.
    pub update: Option<UpdateNotice>,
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
            cx.horizontal(|cx| {
                cx.text(&text);
                for (icon, label, field) in [
                    (glyph::NEWSPAPER, "What's new", "update-notes"),
                    action,
                    (glyph::X, "Later", "update-dismiss"),
                ] {
                    if cx.icon_button(ButtonIcon::Glyph(icon), label) {
                        cx.intent(Intent::Edited(Path::root().child(Segment::Field(field))));
                    }
                }
            });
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

/// What a name field's icon says of renaming, which Enter in the
/// field does (`entities.md`).
fn rename_help(enabled: bool) -> &'static str {
    if enabled {
        "Press Enter to rename"
    } else {
        "Renaming is unavailable: a macro is running, the library is read-only, or this name is fixed"
    }
}
