//! The Data Editor page: its lists, its centre and one form per entity.

use sqyre_domain::{
    kind, Atlas, AtlasTarget, EntityId, EntityKind, Item, NameKey, OverlayButton,
    ProgramEntityKind, ProgramMeta,
};
use sqyre_persist::Draft;
use sqyre_ui::{
    glyph, ButtonIcon, Command, HeatmapStampMap, ImageView, ImageViewState, Intent, MaskEditor,
    MatchCheckView, Path, PointEditor, ProblemMark, ProcessIconView, RefOption, Scoring,
    SearchAreaEditor, Segment, ShowCx, SortDir, View, WindowPickerView,
};

use crate::data::tools::{match_check_path, screen_cap_path, MatchCheck, ScreenCap};
use crate::unsaved::NameEdit;

/// One Data Editor tab (`shell.md`): Programs, one tab per
/// program-entity kind, then the two tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTab {
    Programs,
    Items,
    Points,
    SearchAreas,
    Masks,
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
        DataTab::Points,
        DataTab::SearchAreas,
        DataTab::Masks,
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
            DataTab::Masks => ProgramEntityKind::Mask.spec().title_plural,
            DataTab::Atlases => ProgramEntityKind::Atlas.spec().title_plural,
            DataTab::OverlayButtons => ProgramEntityKind::OverlayButton.spec().title_plural,
            DataTab::ScreenCap => "Screen Cap",
            DataTab::MatchCheck => "Match Check",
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
            DataTab::ScreenCap => ButtonIcon::Glyph(glyph::CAMERA),
            DataTab::MatchCheck => ButtonIcon::Glyph(glyph::CROSSHAIR),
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
            DataTab::ScreenCap => "data-tab-screen-cap",
            DataTab::MatchCheck => "data-tab-match-check",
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
            "data-tab-screen-cap" => Some(DataTab::ScreenCap),
            "data-tab-match-check" => Some(DataTab::MatchCheck),
            _ => None,
        }
    }

    /// Whether this tab uses what it lists without changing it.
    pub fn is_tool(self) -> bool {
        matches!(self, DataTab::ScreenCap | DataTab::MatchCheck)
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
            ProgramListRow::Broken { name, .. } => selected_broken == Some(name.as_str()),
        });
        let step = cx.virtual_rows(total, selected_index, |cx, index| match &programs[index] {
            ProgramListRow::Loaded { id, name, problem } => {
                let path = program_path(*id);
                // The program's saved icon leads its row when it
                // has one (`lists.md`).
                let icon = cx.program_icon(&NameKey::of(name));
                let outcome = cx.marked_row(problem.as_ref(), |cx| {
                    cx.menu_row_with_icon(
                        &path,
                        name,
                        Some(*id) == selected,
                        EntityKind::Program,
                        icon.as_deref(),
                    )
                });
                if outcome.clicked {
                    cx.intent(Intent::Select(path));
                }
                outcome.focused
            }
            ProgramListRow::Broken { name, problem } => {
                let is_selected = selected_broken == Some(name.as_str());
                let outcome = cx.marked_row(Some(problem), |cx| {
                    cx.selectable_row_outcome(name, is_selected)
                });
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
    /// The entity row under the pointer.
    pub hovered: &'a mut Option<Path>,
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
            (!self.tab.is_tool()).then_some(Command::New),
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
        if self.tab.entity_kind() == Some(ProgramEntityKind::Item) {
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
        let mut hovered = None;
        let step = cx.virtual_rows(total, selected_index, |cx, index| {
            let row = &rows[index];
            let is_selected = selected.as_ref() == Some(&row.path);
            let outcome = cx.marked_row(row.problem.as_ref(), |cx| {
                cx.menu_row(&row.path, &row.label, is_selected, kind)
            });
            if outcome.clicked {
                cx.intent(Intent::Select(row.path.clone()));
            }
            if outcome.hovered {
                hovered = Some(row.path.clone());
            }
            outcome.focused
        });
        cx.track_hover(self.hovered, hovered);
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
        let help = super::rename_help(self.rename_enabled);
        cx.text_edit("Name", help, &mut *self.text, 0, |cx, entry| {
            if entry.changed {
                let path = cx.child_path(Segment::Field("entity-name"));
                cx.intent(Intent::Edited(path));
            }
            if entry.submitted && self.rename_enabled {
                cx.intent(Intent::Run(self.path.clone(), Command::Rename));
            }
        });
    }
}

/// Centre on the Programs tab: the selected program's name row,
/// its running-program row and tags over its meta draft, with the
/// Save strip. The binding itself is the row's picker and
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
    ScreenCap(ScreenCapView<'a>),
    MatchCheck(MatchCheckToolView<'a>),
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
        let button = |cx: &mut ShowCx<'_>, icon, label, enabled, tip, field| {
            if cx.icon_button_enabled(ButtonIcon::Glyph(icon), label, enabled, tip) {
                let path = screen_cap_path().child(Segment::Field(field));
                cx.intent(Intent::Edited(path));
            }
        };
        let busy = "A macro is running, or the library is read-only";
        cx.panel_foot(Segment::Field("actions"), |cx| {
            cx.horizontal(|cx| {
                let pick = "Pick two corners on the screen";
                button(cx, glyph::CROSSHAIR, pick, self.may_change, busy, "pick");
                let none = "Select a search area";
                button(cx, glyph::CAMERA, "Take again", self.area, none, "take");
                let taken = self.cap.shot.is_some();
                let none = "There is no picture yet";
                let icon = ButtonIcon::Glyph(glyph::FLOPPY_DISK);
                if cx.save_button(icon, "Save picture", taken, none) {
                    let path = screen_cap_path().child(Segment::Field("save"));
                    cx.intent(Intent::Edited(path));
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
        cx.text_edit("Picture name", "", &mut self.cap.name, 0, |_, _| {});
        if !self.area {
            cx.text("Select a search area, or pick two corners on the screen");
        }
        if !self.cap.said.is_empty() {
            cx.text(&self.cap.said);
        }
        if let Some(shot) = &self.cap.shot {
            let mut image = ImageView {
                bytes: &shot.png,
                alt: "Search area picture",
                state: &mut self.cap.zoom,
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
        if let Some(area) = cx.ref_choice("Search area", &self.check.area, areas) {
            self.check.area = area;
        }
        let variants: Vec<RefOption> = self
            .variants
            .iter()
            .map(|row| RefOption::new(&row.name, &row.name))
            .collect();
        let shown = |row: &&VariantRow| Some(row.id) == self.selected_variant;
        let current = self.variants.iter().find(shown);
        let current = current.map_or("", |row| row.name.as_str());
        if let Some(name) = cx.choice("Icon variant", current, &variants) {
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
        if cx.icon_button(ButtonIcon::Glyph(icon), label) {
            let path = match_check_path().child(Segment::Field(field));
            cx.intent(Intent::Edited(path));
        }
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
                if checked.output.mask_missing {
                    cx.text("The item's mask could not be read, so it was not used");
                }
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
            cx.form(&mut self.check.settings);
        });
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
    pub renaming: &'a mut NameEdit<EntityId<kind::Variant>>,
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
                if self.renaming.of() == Some(row.id) {
                    let mut cancelled = false;
                    let help = super::rename_help(self.variant_rename_enabled);
                    cx.text_edit(
                        "Variant name",
                        help,
                        &mut self.renaming.text,
                        1,
                        |cx, entry| {
                            if entry.changed {
                                let path = cx.child_path(Segment::Field("variant-name"));
                                cx.intent(Intent::Edited(path));
                            }
                            if entry.submitted && self.variant_rename_enabled {
                                cx.intent(Intent::Run(row.path.clone(), Command::Rename));
                            }
                            if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel rename") {
                                cancelled = true;
                            }
                        },
                    );
                    if cancelled {
                        self.renaming.close();
                    }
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
