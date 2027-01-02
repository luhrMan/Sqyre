//! The Data Editor page: its lists, its centre and one form per entity.

use sqyre_domain::{
    kind, Atlas, AtlasTarget, EntityId, EntityKind, Item, ListSort, NameKey, OverlayButton,
    ProgramEntityKind, ProgramMeta, Track, Visit, WireEnum,
};
use sqyre_persist::{Draft, Library};
use sqyre_ui::{
    glyph, ActionIconSpec, Command, FormPart, HeatmapStampMap, IconView, ImageView, Intent,
    MaskEditor, MatchCheckView, Path, PlaceRef, PointEditor, ProblemMark, RefOption, RowPicture,
    Scoring, SearchAreaEditor, Segment, ShowCx, SideView, Strip, StripPicture, View,
    WindowPickerView,
};

use crate::catalog::EntityImages;
use crate::data::tools::{match_check_path, screen_cap_path, MatchCheck, ScreenCap};

use super::{draft_form, CHANGE_BLOCKED};
use crate::name_edit::NameField;

/// One Data Editor tab (`shell.md`): Programs, one tab per
/// program-entity kind, then the two tools, in tab-bar order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTab {
    Programs,
    Items,
    Masks,
    Points,
    SearchAreas,
    MousePaths,
    Atlases,
    OverlayButtons,
    ScreenCap,
    MatchCheck,
}

impl DataTab {
    /// Every tab, in tab-bar order.
    pub const ALL: &'static [DataTab] = &[
        DataTab::Programs,
        DataTab::Items,
        DataTab::Masks,
        DataTab::Points,
        DataTab::SearchAreas,
        DataTab::MousePaths,
        DataTab::Atlases,
        DataTab::OverlayButtons,
        // A phone shows one app at a time: they would only see Sqyre.
        #[cfg(not(target_os = "android"))]
        DataTab::ScreenCap,
        #[cfg(not(target_os = "android"))]
        DataTab::MatchCheck,
    ];

    /// The tab's name, as a screen reader reads it.
    pub fn label(self) -> &'static str {
        match self {
            DataTab::Programs => EntityKind::Program.spec().title_plural,
            DataTab::Items => ProgramEntityKind::Item.spec().title_plural,
            DataTab::Points => ProgramEntityKind::Point.spec().title_plural,
            DataTab::SearchAreas => ProgramEntityKind::SearchArea.spec().title_plural,
            DataTab::MousePaths => ProgramEntityKind::MousePath.spec().title_plural,
            DataTab::Masks => ProgramEntityKind::Mask.spec().title_plural,
            DataTab::Atlases => ProgramEntityKind::Atlas.spec().title_plural,
            DataTab::OverlayButtons => ProgramEntityKind::OverlayButton.spec().title_plural,
            DataTab::ScreenCap => "Screen Cap",
            DataTab::MatchCheck => "Match Check",
        }
    }

    /// The tab's icon.
    pub fn icon(self) -> ActionIconSpec {
        match self {
            DataTab::Programs => ActionIconSpec::Glyph(glyph::APP_WINDOW),
            DataTab::Items => ActionIconSpec::Glyph(glyph::STACK),
            DataTab::Points => ActionIconSpec::Glyph(glyph::MAP_PIN),
            DataTab::SearchAreas => ActionIconSpec::Glyph(glyph::SQUARES_FOUR),
            DataTab::MousePaths => ActionIconSpec::Glyph(glyph::PATH),
            DataTab::Masks => ActionIconSpec::Glyph(glyph::CIRCLE),
            DataTab::Atlases => ActionIconSpec::Glyph(glyph::MAP_TRIFOLD),
            DataTab::OverlayButtons => ActionIconSpec::Glyph(glyph::PLAY_CIRCLE),
            DataTab::ScreenCap => ActionIconSpec::Glyph(glyph::CAMERA),
            DataTab::MatchCheck => ActionIconSpec::Glyph(glyph::CROSSHAIR),
        }
    }

    /// The tab's name in its path.
    fn path_name(self) -> &'static str {
        match self {
            DataTab::Programs => "data-tab-programs",
            DataTab::Items => "data-tab-items",
            DataTab::Points => "data-tab-points",
            DataTab::SearchAreas => "data-tab-search-areas",
            DataTab::MousePaths => "data-tab-mouse-paths",
            DataTab::Masks => "data-tab-masks",
            DataTab::Atlases => "data-tab-atlases",
            DataTab::OverlayButtons => "data-tab-overlay-buttons",
            DataTab::ScreenCap => "data-tab-screen-cap",
            DataTab::MatchCheck => "data-tab-match-check",
        }
    }

    /// The tab's path: its `Select` target.
    pub fn path(self) -> Path {
        Path::named(self.path_name())
    }

    /// The landed tab a named path selects, if any.
    pub fn from_path_name(name: &str) -> Option<DataTab> {
        let mut tabs = DataTab::ALL.iter().copied();
        tabs.find(|tab| tab.path_name() == name)
    }

    /// Whether this tab uses what it lists without changing it.
    pub fn is_tool(self) -> bool {
        matches!(self, DataTab::ScreenCap | DataTab::MatchCheck)
    }

    /// Whether a separator stands before this tab: the programs' own,
    /// what is searched for, what has a place on screen, and the tools
    /// (`shell.md`).
    fn starts_group(self) -> bool {
        matches!(self, DataTab::Items | DataTab::Points | DataTab::ScreenCap)
    }

    /// Whether this tab lists `selection`.
    pub fn lists(self, selection: DataSelection) -> bool {
        self.entity_kind() == selection.tab().entity_kind()
    }

    /// The entity kind this tab lists; `None` on Programs, whose centre
    /// is the program's own form.
    pub fn entity_kind(self) -> Option<ProgramEntityKind> {
        match self {
            DataTab::Programs => None,
            DataTab::Items | DataTab::MatchCheck => Some(ProgramEntityKind::Item),
            DataTab::Points => Some(ProgramEntityKind::Point),
            DataTab::SearchAreas | DataTab::ScreenCap => Some(ProgramEntityKind::SearchArea),
            DataTab::MousePaths => Some(ProgramEntityKind::MousePath),
            DataTab::Masks => Some(ProgramEntityKind::Mask),
            DataTab::Atlases => Some(ProgramEntityKind::Atlas),
            DataTab::OverlayButtons => Some(ProgramEntityKind::OverlayButton),
        }
    }

    /// This tab's slot in the app's per-list query/sort state.
    pub fn entity_index(self) -> Option<usize> {
        match self {
            DataTab::Programs => None,
            DataTab::Items | DataTab::MatchCheck => Some(0),
            DataTab::Points => Some(1),
            DataTab::SearchAreas | DataTab::ScreenCap => Some(2),
            DataTab::Masks => Some(3),
            DataTab::Atlases => Some(4),
            DataTab::OverlayButtons => Some(5),
            DataTab::MousePaths => Some(6),
        }
    }

    /// The search row's list name ("Search {list}", "New {list}").
    pub fn list_name(self) -> &'static str {
        match self {
            DataTab::Programs => EntityKind::Program.spec().plural,
            DataTab::Items | DataTab::MatchCheck => ProgramEntityKind::Item.spec().plural,
            DataTab::Points => ProgramEntityKind::Point.spec().plural,
            DataTab::SearchAreas | DataTab::ScreenCap => {
                ProgramEntityKind::SearchArea.spec().plural
            }
            DataTab::MousePaths => ProgramEntityKind::MousePath.spec().plural,
            DataTab::Masks => ProgramEntityKind::Mask.spec().plural,
            DataTab::Atlases => ProgramEntityKind::Atlas.spec().plural,
            DataTab::OverlayButtons => ProgramEntityKind::OverlayButton.spec().plural,
        }
    }

    /// The empty-list sentence's noun phrase ("No items yet").
    pub fn empty_text(self) -> &'static str {
        match self {
            DataTab::Programs => "No programs yet",
            DataTab::Items | DataTab::MatchCheck => "No items yet",
            DataTab::Points => "No points yet",
            DataTab::SearchAreas | DataTab::ScreenCap => "No search areas yet",
            DataTab::MousePaths => "No mouse paths yet",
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
/// (`window-pick` with a library-window `Index`).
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataSelection {
    Item(EntityId<kind::Item>),
    Point(EntityId<kind::Point>),
    SearchArea(EntityId<kind::SearchArea>),
    MousePath(EntityId<kind::MousePath>),
    Mask(EntityId<kind::Mask>),
    Atlas(EntityId<kind::Atlas>),
    OverlayButton(EntityId<kind::OverlayButton>),
}

impl DataSelection {
    /// The entity `segment` names, if it names one.
    pub fn at(segment: Segment) -> Option<Self> {
        Some(match segment {
            Segment::Item(id) => DataSelection::Item(id),
            Segment::Point(id) => DataSelection::Point(id),
            Segment::SearchArea(id) => DataSelection::SearchArea(id),
            Segment::MousePath(id) => DataSelection::MousePath(id),
            Segment::Mask(id) => DataSelection::Mask(id),
            Segment::Atlas(id) => DataSelection::Atlas(id),
            Segment::OverlayButton(id) => DataSelection::OverlayButton(id),
            _ => return None,
        })
    }

    /// Its kind.
    pub fn kind(self) -> ProgramEntityKind {
        match self {
            DataSelection::Item(_) => ProgramEntityKind::Item,
            DataSelection::Point(_) => ProgramEntityKind::Point,
            DataSelection::SearchArea(_) => ProgramEntityKind::SearchArea,
            DataSelection::MousePath(_) => ProgramEntityKind::MousePath,
            DataSelection::Mask(_) => ProgramEntityKind::Mask,
            DataSelection::Atlas(_) => ProgramEntityKind::Atlas,
            DataSelection::OverlayButton(_) => ProgramEntityKind::OverlayButton,
        }
    }

    /// The tab that lists it.
    pub fn tab(self) -> DataTab {
        match self {
            DataSelection::Item(_) => DataTab::Items,
            DataSelection::Point(_) => DataTab::Points,
            DataSelection::SearchArea(_) => DataTab::SearchAreas,
            DataSelection::MousePath(_) => DataTab::MousePaths,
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
            DataSelection::MousePath(id) => Segment::MousePath(id),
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
        /// How much of what the tab lists it holds; none on Programs.
        count: Option<usize>,
        problem: Option<ProblemMark>,
    },
    Broken {
        name: String,
        problem: ProblemMark,
    },
}

/// One row of a tab's entity list: its identity path (the row menu's
/// and the form's target), its label, and its problem mark.
#[derive(Clone, Debug)]
pub struct DataEntityRow {
    pub path: Path,
    pub label: String,
    pub problem: Option<ProblemMark>,
    /// The point or search area it is, for its tooltip.
    pub place: Option<PlaceRef>,
    /// What it leads with: an overlay button's face.
    pub icon: Option<sqyre_ports::RgbaIcon>,
}

/// The Data Editor page: program list left, the selected program's
/// entities — or, on the Programs tab, its own form — centre, both
/// over the editor tabs, the selected entity's form right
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

/// Left: the program search row and rows, over the editor tabs
/// (`shell.md`).
pub struct ProgramListView<'a> {
    pub programs: &'a [ProgramListRow],
    /// The worst of the rows' marks, for the closed panel's strip.
    pub mark: Option<&'a ProblemMark>,
    pub selected: Option<EntityId<kind::Program>>,
    /// The broken program selected by name, if any.
    pub selected_broken: Option<&'a str>,
    /// Those names as icon-only suggestions.
    pub suggestions: &'a [RefOption],
    pub query: &'a mut String,
    pub sort: &'a mut ListSort,
    /// The editor tab showing now.
    pub tab: DataTab,
    pub tab_counts: &'a [(DataTab, usize)],
}

/// The editor tabs in tab order from the left end of a panel's foot,
/// `showing` selected and each with its count in `counts` when it has
/// one (`shell.md`), then what `after` adds to the row.
fn show_tabs_foot(
    cx: &mut ShowCx<'_>,
    showing: DataTab,
    counts: &[(DataTab, usize)],
    after: impl FnOnce(&mut ShowCx<'_>),
) {
    cx.panel_foot(Segment::Field("foot"), |cx| {
        cx.horizontal_scrolled(|cx| {
            for tab in DataTab::ALL {
                if tab.starts_group() {
                    cx.row_separator();
                }
                let count = counts.iter().find(|(of, _)| of == tab);
                let count = count.map(|(_, count)| *count);
                if cx.scrolled_tab_button(tab.icon(), tab.label(), *tab == showing, count) {
                    cx.intent(Intent::Select(tab.path()));
                }
            }
            after(cx);
        });
    });
}

impl SideView for ProgramListView<'_> {
    /// The editor tab on show, and the worst of the programs' marks.
    fn strip(&self) -> Strip {
        Strip {
            picture: StripPicture::Icon(self.tab.icon()),
            mark: self.mark.cloned(),
        }
    }

    fn strip_rows(&self) -> impl Iterator<Item = StripPicture> {
        self.programs.iter().map(|row| {
            let (ProgramListRow::Loaded { name, .. } | ProgramListRow::Broken { name, .. }) = row;
            StripPicture::Program(NameKey::of(name))
        })
    }
}

impl View for ProgramListView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // Reserved before the list scrolls (`layout.md`).
        show_tabs_foot(cx, self.tab, self.tab_counts, |_| {});
        cx.search_row(
            "programs",
            self.suggestions,
            Some(Command::New),
            self.query,
            self.sort,
            None,
        );
        let programs = self.programs;
        let selected = self.selected;
        let selected_broken = self.selected_broken;
        if programs.is_empty() {
            cx.empty_list(self.query, "No programs yet");
            return;
        }
        let total = programs.len();
        let selected_index = programs.iter().position(|row| match row {
            ProgramListRow::Loaded { id, .. } => Some(*id) == selected,
            ProgramListRow::Broken { name, .. } => selected_broken == Some(name.as_str()),
        });
        let (next, _) =
            cx.virtual_rows(total, selected_index, |cx, index| match &programs[index] {
                ProgramListRow::Loaded {
                    id,
                    name,
                    count,
                    problem,
                } => {
                    let path = program_path(*id);
                    // The program's saved icon leads its row when it
                    // has one (`lists.md`).
                    let icon = cx.program_icon(&NameKey::of(name));
                    let outcome = cx.marked_row(problem.as_ref(), |cx| {
                        cx.program_row(&path, name, Some(*id) == selected, icon.as_ref(), *count)
                    });
                    if outcome.clicked {
                        cx.intent(Intent::Select(path));
                    }
                    outcome
                }
                ProgramListRow::Broken { name, problem } => {
                    let is_selected = selected_broken == Some(name.as_str());
                    let outcome = cx.marked_row(Some(problem), |cx| {
                        cx.program_row(
                            &cx.child_path(Segment::Index(index)),
                            name,
                            is_selected,
                            None,
                            None,
                        )
                    });
                    if outcome.clicked {
                        let path = cx.child_path(Segment::Index(index));
                        cx.intent(Intent::Select(path));
                    }
                    outcome
                }
            });
        // ↑/↓ from a focused row (lists.md).
        if let Some(next) = next {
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

/// Centre: on the Programs tab the selected program's own form
/// (or why a broken one does not load); on an entity tab the
/// selected program's entities of that kind. The editor tabs stand
/// at its foot.
pub struct DataCenterView<'a> {
    pub tab: DataTab,
    /// How much of the selected program each tab lists.
    pub tab_counts: &'a [(DataTab, usize)],
    /// Entity rows for the active tab (empty on Programs).
    pub rows: &'a [DataEntityRow],
    /// The entities' saved images, for the items' grid and the rows' tooltips.
    pub images: &'a EntityImages,
    pub selected_path: Option<Path>,
    /// The entity row under the pointer.
    pub hovered: &'a mut Option<Path>,
    /// Those names as the search suggests them.
    pub suggestions: &'a [RefOption],
    /// The centre list's search row state (entity tabs only).
    pub query: &'a mut String,
    pub sort: &'a mut dyn WireEnum,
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
        // Reserved before the content scrolls (`layout.md`).
        self.show_foot(cx);
        if let Some((name, error)) = &self.broken {
            let enabled = self.broken_delete_enabled;
            super::show_broken(cx, name, error, broken_program_path(), enabled);
            if let Some((path, message)) = &self.confirm_delete {
                if *path == broken_program_path() {
                    cx.delete_prompt(path, message);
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
                    cx.delete_prompt(path, message);
                }
            }
            return;
        }
        cx.search_row(
            self.tab.list_name(),
            self.suggestions,
            (!self.tab.is_tool()).then_some(Command::New),
            self.query,
            self.sort,
            None,
        );
        if !self.program_selected {
            cx.text("Select a program");
            return;
        }
        if self.rows.is_empty() {
            cx.empty_list(self.query, self.tab.empty_text());
            return;
        }
        let kind = EntityKind::Of(self.tab.entity_kind().expect("entity tab"));
        let rows = self.rows;
        let selected = self.selected_path.clone();
        let total = rows.len();
        let selected_index = rows
            .iter()
            .position(|row| selected.as_ref() == Some(&row.path));
        if self.tab.entity_kind() == Some(ProgramEntityKind::Item) {
            let (picked, away) = cx.item_grid(total, selected_index, |index| {
                let row = &rows[index];
                let cell = sqyre_ui::TargetCell {
                    name: row.label.clone(),
                    tint: sqyre_ui::TargetTint::None,
                    variants: row.images(self.images),
                };
                (&row.path, cell)
            });
            if let Some(index) = picked {
                cx.intent(Intent::Select(rows[index].path.clone()));
            } else if away {
                self.deselect_listed(cx);
            }
            self.show_confirm_delete(cx);
            return;
        }
        let mut hovered = None;
        let (next, away) = cx.virtual_rows(total, selected_index, |cx, index| {
            let row = &rows[index];
            let is_selected = selected.as_ref() == Some(&row.path);
            let outcome = cx.marked_row(row.problem.as_ref(), |cx| {
                cx.menu_row(
                    &row.path,
                    &row.label,
                    is_selected,
                    kind,
                    RowPicture {
                        icon: row.icon.as_ref().map(IconView::Rgba),
                        images: &row.images(self.images),
                        place: row.place.as_ref(),
                    },
                )
            });
            if outcome.clicked {
                cx.intent(Intent::Select(row.path.clone()));
            }
            if outcome.hovered {
                hovered = Some(row.path.clone());
            }
            outcome
        });
        cx.track_hover(self.hovered, hovered);
        // ↑/↓ from a focused row (lists.md).
        if let Some(next) = next {
            cx.intent(Intent::Select(rows[next].path.clone()));
        } else if away {
            self.deselect_listed(cx);
        }
        self.show_confirm_delete(cx);
    }
}

impl DataCenterView<'_> {
    /// Empty space of the entity list or item grid: the program stays.
    fn deselect_listed(&self, cx: &mut ShowCx<'_>) {
        if let Some(program) = self.selected_path.as_ref().and_then(Path::program_id) {
            cx.intent(Intent::Deselect(program_path(program)));
        }
    }

    /// The centre's pinned foot (`shell.md`): the editor tabs, and the
    /// program form's Save at its right end.
    fn show_foot(&self, cx: &mut ShowCx<'_>) {
        show_tabs_foot(cx, self.tab, self.tab_counts, |cx| {
            if let Some(form) = self.program_form.as_ref().filter(|f| f.draft.is_some()) {
                cx.space_before_last(1);
                cx.update_strip(&form.name.path, "program", form.dirty);
            }
        });
    }

    /// An entity's delete prompt, under its list.
    fn show_confirm_delete(&self, cx: &mut ShowCx<'_>) {
        if let Some((path, message)) = &self.confirm_delete {
            if path.program_id().is_some() {
                cx.delete_prompt(path, message);
            }
        }
    }
}

/// The name row every form of the Data Editor leads with, and the one under
/// an item's icon variants: the name as text, which Enter renames
/// (`entities.md`). Renaming is an op, not a field edit (the name is the
/// entity's key, not a field).
pub struct NameRowView<'a> {
    /// The field's accessible name.
    pub label: &'static str,
    pub name: NameField<'a>,
    /// Where Rename is commanded (the entity's path).
    pub path: Path,
    /// Whether Rename may run (the app's enablement table).
    pub rename_enabled: bool,
}

impl View for NameRowView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let help = super::rename_help(self.rename_enabled);
        let asked_for = std::mem::take(self.name.asked_for);
        let entry = cx.text_edit(self.label, help, self.name.text, asked_for);
        if entry.changed {
            let name = cx.child_path(Segment::Field("entity-name"));
            cx.intent(Intent::Edited(name));
        }
        if entry.submitted && self.rename_enabled {
            cx.intent(super::name_entered(&self.path));
        }
    }
}

/// The program form's tags field.
const TAGS: &str = "Tags";

/// Centre on the Programs tab: the selected program's name row,
/// its running-program row and tags over its meta draft; its Save
/// is in the centre's foot. The binding itself is the row's picker and
/// eraser, never typed fields (`data-editor-forms.md`).
pub struct ProgramFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: Option<&'a mut Draft<ProgramMeta>>,
    pub dirty: bool,
    /// The row's leading icon: the loaded process icon when one
    /// stands for the draft binding, else the window glyph.
    pub icon: Option<IconView<'a>>,
    /// The window picker, while it stands open over the row.
    pub picker: Option<WindowPickerView<'a>>,
}

impl View for ProgramFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let names = cx.shared_names_of(&[self.name.label, TAGS]);
        cx.sharing(names, |cx| self.name.show(cx));
        match self.draft.as_deref_mut() {
            Some(draft) => {
                let program = draft.target().id();
                let row_path = running_program_path(program);
                let picker_path = window_picker_path(program);
                let outcome = cx.row(|cx| {
                    cx.running_program_row(
                        &row_path,
                        &draft.value.process_path,
                        &draft.value.window_title,
                        self.icon,
                        self.picker.as_ref(),
                    )
                });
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
                if let Some(window) = outcome.picked {
                    let path = picker_path
                        .child(Segment::Field("window-pick"))
                        .child(Segment::Index(window));
                    cx.intent(Intent::Edited(path));
                }
                if outcome.picker_closed {
                    cx.intent(Intent::Close(picker_path));
                }
                let tags = &mut draft.value.tags;
                if cx.sharing(names, |cx| cx.tags_edit(TAGS, EntityKind::Macro, tags)) {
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
    /// The editor tab the form belongs to.
    pub tab: DataTab,
    /// The saved image or face of what is selected, if it has one.
    pub picture: Option<StripPicture>,
    pub body: DataFormBody<'a>,
}

pub enum DataFormBody<'a> {
    /// Nothing to edit; the hint says why.
    None(&'static str),
    Item(Box<ItemFormView<'a>>),
    Point(Box<PlaceFormView<'a, PointEditor<'a>>>),
    SearchArea(Box<PlaceFormView<'a, SearchAreaEditor<'a>>>),
    MousePath(MousePathFormView<'a>),
    Mask(Box<MaskFormView<'a>>),
    Atlas(Box<AtlasFormView<'a>>),
    OverlayButton(Box<OverlayButtonFormView<'a>>),
    ScreenCap(ScreenCapView<'a>),
    MatchCheck(MatchCheckToolView<'a>),
}

impl DataEntityRow {
    /// Its own among the saved `images`.
    fn images(&self, images: &EntityImages) -> sqyre_ui::ItemVariants {
        let own = self.path.segments().last().and_then(|at| images.get(at));
        own.cloned().unwrap_or_default()
    }

    /// Its face, or else the one of its saved `images` that stands for it.
    pub fn strip_picture(&self, library: &Library, images: &EntityImages) -> Option<StripPicture> {
        if let Some(face) = &self.icon {
            return Some(StripPicture::Face(face.clone()));
        }
        let saved = if let Some(Segment::Item(id)) = self.path.segments().last() {
            crate::catalog::item_icon(library, images, *id)
        } else {
            let own = self.images(images);
            own.iter().find(|bytes| !bytes.is_empty()).cloned()
        };
        saved.map(StripPicture::Saved)
    }
}

impl SideView for DataFormView<'_> {
    /// What the form edits, by its own image or else its tab's icon, or a
    /// panel while it edits nothing.
    fn strip(&self) -> Strip {
        let picture = match &self.body {
            DataFormBody::None(_) => StripPicture::Icon(ActionIconSpec::PanelRight),
            DataFormBody::Item(_)
            | DataFormBody::Point(_)
            | DataFormBody::SearchArea(_)
            | DataFormBody::MousePath(_)
            | DataFormBody::Mask(_)
            | DataFormBody::Atlas(_)
            | DataFormBody::OverlayButton(_)
            | DataFormBody::ScreenCap(_)
            | DataFormBody::MatchCheck(_) => {
                let own = self.picture.clone();
                own.unwrap_or_else(|| StripPicture::Icon(self.tab.icon()))
            }
        };
        Strip {
            picture,
            mark: None,
        }
    }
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
            DataFormBody::MousePath(view) => view.show(cx),
            DataFormBody::Mask(view) => view.show(cx),
            DataFormBody::Atlas(view) => view.show(cx),
            DataFormBody::OverlayButton(view) => view.show(cx),
            DataFormBody::ScreenCap(view) => view.show(cx),
            DataFormBody::MatchCheck(view) => view.show(cx),
        }
    }
}

/// Right, Screen Cap: the selected search area's picture, to save or to
/// make an item of.
pub struct ScreenCapView<'a> {
    pub cap: &'a mut ScreenCap,
    /// Whether a search area is selected.
    pub area: bool,
    /// Whether a macro runs, or the library is read-only.
    pub may_change: bool,
}

impl View for ScreenCapView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let edited = |field| Intent::Edited(screen_cap_path().child(Segment::Field(field)));
        // On the picture where there is one, else beside the others.
        let (again, take) = ("Take again", "take");
        let button = |cx: &mut ShowCx<'_>, icon, label, enabled, tip, field| {
            if cx.icon_button_enabled(ActionIconSpec::Glyph(icon), label, enabled, tip) {
                cx.intent(edited(field));
            }
        };
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.horizontal(|cx| {
                let pick = "Pick two corners on the screen";
                button(
                    cx,
                    glyph::CROSSHAIR,
                    pick,
                    self.may_change,
                    CHANGE_BLOCKED,
                    "pick",
                );
                let none = "Select a search area";
                // With a picture showing, its refresh button does this.
                if self.cap.shot.is_none() {
                    button(cx, glyph::CAMERA, again, self.area, none, take);
                }
                let taken = self.cap.shot.is_some();
                let none = "There is no picture yet";
                let icon = ActionIconSpec::Glyph(glyph::FLOPPY_DISK);
                if cx.save_button(icon, "Save picture", taken, none) {
                    cx.intent(edited("save"));
                }
                let make = taken && self.may_change;
                button(
                    cx,
                    glyph::PLUS,
                    "New item from picture",
                    make,
                    none,
                    "new-item",
                );
                button(
                    cx,
                    glyph::FOLDER_OPEN,
                    "Open the pictures' folder",
                    true,
                    "",
                    "folder",
                );
            });
        });
        cx.text_edit("Picture name", "", &mut self.cap.name, false);
        if !self.area {
            cx.text("Select a search area, or pick two corners on the screen");
        }
        if let Some(working) = self.cap.working() {
            cx.loading(working);
        }
        if !self.cap.said.is_empty() {
            cx.text(&self.cap.said);
        }
        if let Some(shot) = &self.cap.shot {
            let mut image = ImageView {
                bytes: &shot.png,
                alt: "Search area picture",
                state: &mut self.cap.zoom,
                refresh: (again, edited(take)),
            };
            image.show(cx);
        }
    }
}

/// Right, Match Check: what the selected item's icon matches in a search
/// area, looked at again and again.
pub struct MatchCheckToolView<'a> {
    pub check: &'a mut MatchCheck,
    pub variants: &'a [VariantRow],
    pub selected_variant: Option<EntityId<kind::Variant>>,
}

impl View for MatchCheckToolView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let areas = EntityKind::Of(ProgramEntityKind::SearchArea);
        let beside = ["Search area", "Icon variant"];
        let names = cx.shared_names(&beside, &self.check.settings, FormPart::Whole);
        let picked = cx.sharing(names, |cx| {
            cx.ref_choice("Search area", &self.check.area, areas)
        });
        if let Some(area) = picked {
            self.check.area = area;
        }
        let variants: Vec<RefOption> = self
            .variants
            .iter()
            .map(|row| crate::catalog::icon_option(&row.name, &row.name, None, row.images.clone()))
            .collect();
        let shown = |row: &&VariantRow| Some(row.id) == self.selected_variant;
        let current = self.variants.iter().find(shown);
        let current = current.map_or("", |row| row.name.as_str());
        let picked = cx.sharing(names, |cx| cx.choice("Icon variant", current, &variants));
        if let Some(name) = picked {
            if let Some(row) = self.variants.iter().find(|row| row.name == name) {
                cx.intent(Intent::Select(row.path.clone()));
            }
        }
        let halted = self.check.paused || self.check.error.is_some();
        let (icon, label, field) = if halted {
            (glyph::PLAY, "Look again", "resume")
        } else {
            (glyph::PAUSE, "Hold the picture", "pause")
        };
        cx.horizontal(|cx| {
            if cx.icon_button(ActionIconSpec::Glyph(icon), label) {
                let path = match_check_path().child(Segment::Field(field));
                cx.intent(Intent::Edited(path));
            }
            if self.check.first_look() {
                cx.loading("Looking for matches…");
            }
        });
        cx.scroll_vertical(|cx| {
            if self.variants.is_empty() {
                cx.text("Select an item with an icon");
            } else if self.check.area.is_empty() {
                cx.text("Choose the search area to look in");
            }
            if let Some(error) = &self.check.error {
                cx.text(error);
            }
            if let Some(checked) = &self.check.checked {
                let settings = checked.settings();
                let (width, height) = (checked.region.width(), checked.region.height());
                let mut view = MatchCheckView {
                    map: &checked.output.map,
                    hits: &checked.output.hits,
                    template_size: checked.output.template_size,
                    scoring: Scoring {
                        method: settings.match_method,
                        tolerance: settings.tolerance as f32,
                    },
                    stamp: HeatmapStampMap {
                        match_scale: settings.match_scale_percent.0 as f32 / 100.0,
                        ..HeatmapStampMap::display_space(width as usize, height as usize)
                    },
                    underlay: Some(&checked.region),
                    zoom: &mut self.check.zoom,
                    state: &mut self.check.state,
                };
                view.show(cx);
            }
            cx.sharing(names, |cx| cx.form(&mut self.check.settings));
        });
    }
}

/// The name field of the item form's selected icon variant.
pub const VARIANT_NAME: &str = "Variant name";

/// One icon variant of the item form's grid.
#[derive(Clone, Debug)]
pub struct VariantRow {
    pub id: EntityId<kind::Variant>,
    pub name: String,
    pub path: Path,
    /// Its image, for its tooltip.
    pub images: sqyre_ui::ItemVariants,
}

/// Right, Items tab: the item's name row and form over its draft,
/// its icon variants (a grid of cells with their own menus, the selected
/// one's name under it), and the Update strip.
pub struct ItemFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: &'a mut Draft<Item>,
    pub dirty: bool,
    pub variants: &'a [VariantRow],
    pub selected_variant: Option<EntityId<kind::Variant>>,
    /// The selected variant's name.
    pub variant_name: Option<NameRowView<'a>>,
    /// Whether picking a new variant's image may run.
    pub pick_enabled: bool,
    /// Whether a picked image is on its way.
    pub picking: bool,
    /// A variant delete awaiting confirmation: its path and prompt.
    pub confirm_delete: Option<(Path, String)>,
}

impl View for ItemFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let beside = [self.name.label, VARIANT_NAME];
        let names = cx.shared_names(&beside, &self.draft.value, FormPart::Whole);
        cx.sharing(names, |cx| self.name.show(cx));
        draft_form(cx, &self.name.path, "item", self.dirty, |cx| {
            cx.sharing(names, |cx| cx.form(&mut self.draft.value));
            if self.variants.is_empty() {
                cx.text("No icon variants");
            }
            let rows = self.variants;
            let shown = |row: &VariantRow| Some(row.id) == self.selected_variant;
            let selected = rows.iter().position(shown);
            let (picked, away) = cx.cell_grid(EntityKind::Variant, rows.len(), selected, |index| {
                let row = &rows[index];
                let cell = sqyre_ui::TargetCell {
                    name: row.name.clone(),
                    tint: sqyre_ui::TargetTint::None,
                    variants: row.images.clone(),
                };
                (&row.path, cell)
            });
            if let Some(index) = picked {
                cx.intent(Intent::Select(rows[index].path.clone()));
            } else if away {
                cx.intent(Intent::Deselect(self.name.path.clone()));
            }
            if let Some(name) = &mut self.variant_name {
                cx.sharing(names, |cx| name.show(cx));
            }
            cx.horizontal(|cx| {
                if cx.icon_button_kind(
                    ActionIconSpec::Glyph(glyph::PLUS),
                    "Pick variant image",
                    sqyre_ui::ButtonKind::Create,
                    self.pick_enabled,
                    CHANGE_BLOCKED,
                ) {
                    let path = cx.child_path(Segment::Field("variant-pick"));
                    cx.intent(Intent::Edited(path));
                }
                if self.picking {
                    cx.loading("Picking an image…");
                }
            });
            if let Some((path, message)) = &self.confirm_delete {
                if matches!(path.segments().last(), Some(Segment::Variant(_))) {
                    cx.delete_prompt(path, message);
                }
            }
        });
    }
}

/// Right, Points and Search Areas tabs: the place's name row, its
/// `editor` (a monitor canvas and numeric fields), and the Update strip.
pub struct PlaceFormView<'a, E> {
    pub name: NameRowView<'a>,
    pub editor: E,
    /// The value whose form `editor` shows, for its names.
    pub form: fn(&E) -> &dyn Visit,
    /// What the place is, for the strip.
    pub what: &'static str,
    pub dirty: bool,
}

impl<E: View> View for PlaceFormView<'_, E> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let form = (self.form)(&self.editor);
        let names = cx.shared_names(&[self.name.label], form, FormPart::Whole);
        cx.sharing(names, |cx| self.name.show(cx));
        draft_form(cx, &self.name.path, self.what, self.dirty, |cx| {
            cx.sharing(names, |cx| self.editor.show(cx));
        });
    }
}

/// Right, Mouse Paths tab: the path's name row, its drawing and the button
/// that records it.
pub struct MousePathFormView<'a> {
    pub name: NameRowView<'a>,
    pub track: &'a Track,
}

impl View for MousePathFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        match self.track {
            Ok(steps) if steps.is_empty() => cx.text("Nothing is recorded yet"),
            Ok(steps) => {
                cx.text(&sqyre_ui::path_words(steps));
                sqyre_ui::path_canvas(cx, steps, "Mouse path");
            }
            Err(why) => cx.text(&why.to_string()),
        }
        let tip = "Move the mouse, then press Esc";
        if cx.record_button("Record path", true, tip) {
            let path = self.name.path.child(Segment::Field("record-path"));
            cx.intent(Intent::Edited(path));
        }
    }
}

/// Right, Masks tab: the mask's name row, its editor (shape fields and
/// the live preview scrim), and the Update strip.
pub struct MaskFormView<'a> {
    pub name: NameRowView<'a>,
    pub editor: MaskEditor<'a>,
    pub dirty: bool,
}

impl View for MaskFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let names = cx.shared_names(&[self.name.label], &*self.editor.mask, FormPart::Whole);
        cx.sharing(names, |cx| self.name.show(cx));
        draft_form(cx, &self.name.path, "mask", self.dirty, |cx| {
            cx.sharing(names, |cx| self.editor.show(cx));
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
    /// What it is, for its tooltip.
    pub place: Option<PlaceRef>,
}

/// One atlas member's entity path (its Edit target), `None` when it
/// resolves to nothing here, and what it is, for its tooltip.
#[derive(Clone, Debug)]
pub struct AtlasMemberRow {
    pub entity_path: Option<Path>,
    pub place: Option<PlaceRef>,
}

/// Right, Atlases tab: the atlas's name row, its members (toggle,
/// edit, remove — editing the collection only; what it refers to
/// stays in the catalog, data-editor-forms.md), the add list of
/// the active bucket's non-members, and the Update strip.
pub struct AtlasFormView<'a> {
    pub name: NameRowView<'a>,
    pub draft: &'a mut Draft<Atlas>,
    pub dirty: bool,
    /// Parallel to the draft's members.
    pub members: &'a [AtlasMemberRow],
    pub candidates: &'a [AtlasCandidateRow],
}

impl View for AtlasFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        self.name.show(cx);
        draft_form(cx, &self.name.path, "atlas", self.dirty, |cx| {
            let draft = &mut *self.draft;
            cx.text("Members");
            if draft.value.members.is_empty() {
                cx.text("No members");
            }
            let mut remove_at = None;
            cx.list(|cx| {
                for (index, member) in draft.value.members.iter_mut().enumerate() {
                    let state = if member.enabled { "" } else { " (off)" };
                    let label = format!("{}{state}", member.target);
                    let row = self.members.get(index);
                    let edit_path = row.and_then(|row| row.entity_path.clone());
                    let place = row.and_then(|row| row.place.as_ref());
                    let line = |cx: &mut ShowCx<'_>| {
                        cx.row_text(&label, 2 + usize::from(edit_path.is_some()), place);
                        let toggle = if member.enabled { "Disable" } else { "Enable" };
                        if cx.icon_button(ActionIconSpec::Glyph(glyph::CHECK), toggle) {
                            member.enabled = !member.enabled;
                            let path = cx.child_path(Segment::Field("atlas-toggle"));
                            cx.intent(Intent::Edited(path));
                        }
                        if let Some(path) = &edit_path {
                            if cx.icon_button(
                                ActionIconSpec::Glyph(glyph::PENCIL),
                                &format!("Edit {label}"),
                            ) {
                                cx.intent(Intent::Select(path.clone()));
                            }
                        }
                        if cx.icon_button_kind(
                            ActionIconSpec::Glyph(glyph::TRASH),
                            &format!("Remove {label}"),
                            sqyre_ui::ButtonKind::Danger,
                            true,
                            "",
                        ) {
                            remove_at = Some(index);
                        }
                    };
                    cx.row(|cx| cx.horizontal(line));
                }
            });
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
            cx.list(|cx| {
                for candidate in self.candidates {
                    let line = |cx: &mut ShowCx<'_>| {
                        cx.row_text(&candidate.label, 2, candidate.place.as_ref());
                        if cx.add_button(&format!("Add {}", candidate.label)) {
                            added = Some(candidate.target.clone());
                        }
                        if cx.icon_button(
                            ActionIconSpec::Glyph(glyph::PENCIL),
                            &format!("Edit {}", candidate.label),
                        ) {
                            cx.intent(Intent::Select(candidate.entity_path.clone()));
                        }
                    };
                    cx.row(|cx| cx.horizontal(line));
                }
            });
            if let Some(target) = added {
                draft.value.members.push(sqyre_domain::AtlasMember {
                    target,
                    ..Default::default()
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
    pub draft: &'a mut Draft<OverlayButton>,
    pub dirty: bool,
    pub path: Path,
    /// The button's current macro, as spelled.
    pub current_macro: String,
    /// The macro picked this frame, for the app to rename to.
    pub macro_pick: &'a mut Option<String>,
}

impl View for OverlayButtonFormView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        draft_form(cx, &self.path, "overlay button", self.dirty, |cx| {
            let names = cx.shared_names(&["Macro"], &self.draft.value, FormPart::Whole);
            cx.sharing(names, |cx| {
                if let Some(wire) = cx.ref_choice("Macro", &self.current_macro, EntityKind::Macro) {
                    *self.macro_pick = Some(wire);
                    let path = cx.child_path(Segment::Field("overlay-macro"));
                    cx.intent(Intent::Edited(path));
                }
                cx.form(&mut self.draft.value);
            });
        });
    }
}
