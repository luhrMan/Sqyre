//! The walk's vocabulary: [`View`], [`ShowCx`], [`FrameCx`], the
//! app-facing [`App`]/[`Frame`] pair, and reference-picker options.
//!
//! A view type's fields say their [`Place`](crate::Place); the walk
//! reads derived data (through `Root`, built by the app) and never
//! computes it. Intents emitted during a frame are applied by the app
//! after the frame.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use sqyre_domain::{kind, CoordRef, EntityKind, MonitorSlot, NameKey, NewValues};
use sqyre_ports::Monitor;
use sqyre_theme::Theme;

mod bar;

use crate::intent::{Command, Intent, Place, Room};
use crate::jobs::Jobs;
use crate::layout;
use crate::path::{Path, Segment};
use crate::problem::Problem;
use crate::widgets;
use crate::widgets::icon::{glyph, ActionIconSpec};
use crate::widgets::stripe::{self, RowCount};

pub use bar::{BarIcon, Submenu};

/// One view in the walk. Derived for view-state types
/// (`#[derive(View)]`), written by hand only where drawing is the
/// content, and provided for saved types by the form walk in
/// `walk.rs` (`ShowCx::form`).
pub trait View {
    fn show(&mut self, cx: &mut ShowCx<'_>);
}

/// The picture on the strip of the closed right panel (`layout.md`).
#[derive(Clone, Debug, PartialEq)]
pub enum StripPicture {
    Icon(ActionIconSpec),
    /// Saved image bytes, as an item's.
    Saved(std::sync::Arc<[u8]>),
    /// An overlay button's face.
    Face(sqyre_ports::RgbaIcon),
}

impl StripPicture {
    /// What paints it: its image, or the shield that stands for one that
    /// does not decode.
    fn shown(&self, ui: &egui::Ui, rest: &mut Rest<'_>) -> widgets::RowIcon {
        let icon = match self {
            Self::Icon(icon) => return widgets::RowIcon::Spec(icon.clone()),
            Self::Saved(bytes) => IconView::Bytes(bytes),
            Self::Face(face) => IconView::Rgba(face),
        };
        let decoded = rest.textures.icon(ui.ctx(), icon);
        widgets::icon_grid::fallback_icon(ui, rest.textures, rest.theme, decoded, false).into()
    }
}

/// A view that shows in the right panel, through [`ShowCx::side`]: it
/// says what the panel's strip shows while the panel is closed.
pub trait SideView: View {
    fn strip(&self) -> StripPicture;
}

/// How a tag filter tints an item, or the group of its items
/// (`action-tree.md`): included by a `+` filter, excluded by a
/// `-` filter, or neither (a picked item a filter does not
/// mention).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TargetTint {
    #[default]
    None,
    Include,
    Exclude,
}

/// Close the right panel when it is open, open it when it is closed.
pub fn toggle_right_panel() -> Intent {
    Intent::Edited(Path::root().child(Segment::Field("right-panel-toggle")))
}

/// What opens the closed right panel from its strip (`layout.md`). A click or
/// tap opens it either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelOpening {
    /// Resting the pointer there for a moment opens it until the pointer
    /// leaves, or a click keeps it open.
    #[default]
    Hover,
    /// Only a click or tap opens it.
    Click,
}

/// One pickable reference: its label and its wire text, and the
/// saved icon of the item it names, or else of the program it names
/// or reaches into, when the app stamped one (pickers paint it
/// beside the label, or in its place when `icon_only`).
#[derive(Clone, Debug, PartialEq)]
pub struct RefOption {
    pub label: String,
    pub wire: String,
    pub saved_icon: Option<std::sync::Arc<[u8]>>,
    /// The saved images of what it names, for its tooltip.
    pub images: crate::ItemVariants,
    /// What those images are of.
    pub image_kind: crate::ImageKind,
    /// The point or search area it names, which its tooltip pictures.
    pub place: Option<crate::PlaceRef>,
    /// Show only the icon; the name is the accessible name and the tooltip.
    pub icon_only: bool,
    /// A program: with no saved icon it shows the Programs glyph, not the shield.
    pub program: bool,
}

impl RefOption {
    pub fn new(label: impl Into<String>, wire: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            wire: wire.into(),
            saved_icon: None,
            images: Default::default(),
            image_kind: Default::default(),
            place: None,
            icon_only: false,
            program: false,
        }
    }

    /// This option's saved icon is `icon`.
    pub fn with_saved_icon(mut self, icon: std::sync::Arc<[u8]>) -> Self {
        self.saved_icon = Some(icon);
        self
    }

    /// What this option names has the saved `images`.
    pub fn with_images(mut self, images: crate::ItemVariants) -> Self {
        self.images = images;
        self
    }

    /// This option names `place`.
    pub fn with_place(mut self, place: Option<crate::PlaceRef>) -> Self {
        self.place = place;
        self
    }

    /// This option's images are of `kind`.
    pub fn with_image_kind(mut self, kind: crate::ImageKind) -> Self {
        self.image_kind = kind;
        self
    }

    /// Show this option as its icon alone (`lists.md`).
    pub fn with_icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// This option is a program (`lists.md`).
    pub fn with_program(mut self) -> Self {
        self.program = true;
        self
    }

    /// The images that stand for this option: its own, or its saved icon
    /// when it has none (`lists.md`).
    pub fn shown_images(&self) -> crate::ItemVariants {
        crate::images_or_icon(self.images.clone(), self.saved_icon.as_ref())
    }
}

/// An icon a row leads with: raw RGBA (an OS window's icon, an overlay
/// button's face) or saved image bytes (a program's or process's PNG).
#[derive(Clone, Copy, Debug)]
pub enum IconView<'a> {
    Rgba(&'a sqyre_ports::RgbaIcon),
    Bytes(&'a [u8]),
}

/// One window the picker offers, in the focuser's own order
/// (`lists.md`): its list label, its index into the app's window
/// list, and whether it is the binding the draft already holds.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowPickerRow {
    pub label: String,
    pub window: usize,
    pub current: bool,
    /// What a search finds it by: its title, its process name and path.
    pub words: [String; 3],
    /// The window's OS icon, when it carried one: painted beside
    /// its label like a program's saved icon beside its name.
    pub icon: Option<sqyre_ports::RgbaIcon>,
}

/// The window picker's content while it shows: the windows in
/// their own order, and the list job's state (loading spinner, or
/// its error).
pub struct WindowPickerView<'a> {
    pub rows: &'a [WindowPickerRow],
    pub loading: bool,
    pub error: Option<&'a str>,
}

/// What the running-program row did this frame
/// (`data-editor-forms.md`): the leading icon asked to open the
/// picker, Clear emptied the binding, the folder asked to reveal
/// the path, or the picker took a pick or closed (Esc or a press
/// outside).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunningProgramOutcome {
    pub pick_clicked: bool,
    pub clear_clicked: bool,
    pub reveal_clicked: bool,
    pub picked: Option<usize>,
    pub picker_closed: bool,
}

/// The window picker's contents: the window picked, by its index.
fn window_options(
    ui: &mut egui::Ui,
    textures: &mut widgets::texture::TextureStore,
    theme: &Theme,
    id: egui::Id,
    picker: &WindowPickerView<'_>,
) -> Option<usize> {
    let waiting = picker.loading || picker.error.is_some();
    let of = widgets::Searched {
        id,
        list: "windows",
        empty: (!waiting).then_some("No windows yet"),
        add: None,
    };
    let find = |query: &str, sort: sqyre_domain::OwnSort| -> Vec<&WindowPickerRow> {
        let found = |row: &&WindowPickerRow| {
            let mut words = row.words.iter();
            words.any(|word| crate::name_matches(query, word))
        };
        let mut found: Vec<&WindowPickerRow> = picker.rows.iter().filter(found).collect();
        sort.sort(&mut found, |row| &row.label);
        found
    };
    let current = |row: &&WindowPickerRow| row.current;
    let picked = widgets::searched_rows(ui, theme, &of, find, current, |ui, row, current| {
        let icon = row.icon.as_ref().map(IconView::Rgba);
        let icon = icon.and_then(|icon| textures.icon(ui.ctx(), icon));
        let lead = Some(widgets::list::RowLead::Textures(icon.as_slice()));
        widgets::list::list_row_icon_response(ui, &row.label, current, lead, None)
    });
    if picker.loading {
        widgets::spinner::loading_row(ui, textures, theme, "Loading windows…");
    }
    if let Some(error) = picker.error {
        ui.label(error);
    }
    picked.map(|row| row.window)
}

/// Reference options by kind, precomputed by the app when its source
/// changes (derived data reaches the walk already made).
#[derive(Clone, Debug, Default)]
pub struct RefOptions {
    by_kind: Vec<(EntityKind, std::sync::Arc<[RefOption]>)>,
}

impl RefOptions {
    pub fn new(by_kind: Vec<(EntityKind, Vec<RefOption>)>) -> Self {
        let shared = by_kind.into_iter().map(|(kind, all)| (kind, all.into()));
        Self {
            by_kind: shared.collect(),
        }
    }

    pub fn for_kind(&self, kind: EntityKind) -> std::sync::Arc<[RefOption]> {
        self.by_kind
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, options)| std::sync::Arc::clone(options))
            .unwrap_or_default()
    }
}

/// What the pickers' `+` may make now, and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    /// Why nothing may be made.
    pub blocked: Option<&'static str>,
    /// The program that what is made for the open form goes in, or why
    /// none can be told.
    pub program: Result<String, String>,
}

impl Default for Making {
    fn default() -> Self {
        Self {
            blocked: None,
            program: Err(String::from("There is no program to put it in")),
        }
    }
}

/// What the shell hands the walk each frame: the session problems, what the
/// app derived from its library and selection, and what app and shell
/// tell each other about the window. The app keeps one for its whole
/// life, so a library change replaces only [`LibraryCx`].
pub struct FrameCx {
    /// The font of the colour emojis, while they are installed.
    emoji_font: Option<crate::EmojiFont>,
    problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>,
    library: LibraryCx,
    /// Whether the right panel shows: the app saves it in settings, the walk
    /// reads it here.
    right_open: bool,
    /// What opens it while it is closed, from the same settings.
    panel_opening: PanelOpening,
    /// The open submenu of the left bar, and whether a name being typed in it
    /// keeps the pointer from passing on to another.
    submenu: Option<Submenu>,
    submenu_held: bool,
    /// Where the form on show is walked, and the path of what it edits,
    /// which its problems are reported at.
    form_scope: Option<(Path, Path)>,
    /// The problem a GoTo is still taking the user to: open what hides
    /// it, then put the keyboard in its field.
    cue: parking_lot::Mutex<Option<Path>>,
    /// What is wrong with what the form on show edits, as it is there: the
    /// app's checks, not reported in `problems`.
    form_problems: Vec<Problem>,
    /// The selected macro's known variable spellings, for completion.
    variables: Vec<String>,
    reference_variables: Vec<String>,
    /// The items of the open form's items field, as they are grouped.
    target_groups: std::sync::Arc<[crate::TargetGroup]>,
    /// What new values start with, as the settings say.
    new_values: NewValues,
    making: Making,
    /// The app's looks at monitors, for the canvases drawn over them.
    monitor_looks: Vec<(MonitorSlot, crate::widgets::coord::MonitorLook)>,
    /// The connected monitors, for the fields that name one.
    monitors: Vec<Monitor>,
    /// Locked, not borrowed: the shell takes requests from it through
    /// the `&FrameCx` a frame lends out.
    window: parking_lot::Mutex<WindowCx>,
}

/// What the walk reads that comes from the library alone: rebuilt
/// whole when the library changes.
#[derive(Default)]
pub struct LibraryCx {
    /// The reference pickers' options.
    pub options: RefOptions,
    /// The recorded points and search areas, for the canvases.
    pub geometries: crate::widgets::coord::CoordGeometries,
    /// Every tag an item has, in name order.
    pub item_tags: Vec<String>,
    /// Every tag a macro has, in name order.
    pub macro_tags: Vec<String>,
    /// Every bound program's saved process icon by name key.
    pub program_icons: std::collections::HashMap<NameKey, std::sync::Arc<[u8]>>,
}

/// What app and shell tell each other about the main window: how it
/// stands, and requests that wait until the other side takes them. No
/// library change touches it.
#[derive(Default)]
struct WindowCx {
    /// The window hides for an armed capture.
    hidden_for_recording: bool,
    /// The window hides in the system tray.
    tray_hidden: bool,
    /// The window shows and has the keyboard.
    focused: bool,
    /// Closing the window hides it in the tray.
    close_to_tray: bool,
    /// The app has something to ask before its window closes.
    ask_before_close: bool,
    /// The window was closed and stayed, for the app to take.
    closed: bool,
    focus_requested: bool,
    close_popups_requested: bool,
    quit_requested: bool,
    /// What was made for a field, by its path, and its reference text.
    made: Option<(Path, String)>,
    /// Text waiting to go to the clipboard.
    copied_text: Option<String>,
    /// The layer that held keyboard focus at this frame's
    /// start, snapshotted by the root `ShowCx` (`snapshot_focus`).
    focus_layer: Option<egui::LayerId>,
    /// Since when the newest place marker on show has blinked.
    marker_since: Option<Instant>,
}

impl FrameCx {
    /// The right panel open, and nothing derived yet.
    pub fn new(problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>) -> Self {
        Self {
            problems,
            library: LibraryCx::default(),
            right_open: true,
            panel_opening: PanelOpening::default(),
            submenu: None,
            submenu_held: false,
            form_scope: None,
            cue: parking_lot::Mutex::new(None),
            form_problems: Vec::new(),
            variables: Vec::new(),
            reference_variables: Vec::new(),
            target_groups: std::sync::Arc::default(),
            new_values: NewValues::default(),
            making: Making::default(),
            monitor_looks: Vec::new(),
            monitors: Vec::new(),
            window: parking_lot::Mutex::default(),
            emoji_font: None,
        }
    }

    /// Set the font that draws emojis in colour; without one they are drawn
    /// like the text around them.
    pub fn set_emoji_font(&mut self, font: Option<crate::EmojiFont>) {
        self.emoji_font = font;
    }

    pub fn emoji_font(&self) -> Option<&crate::EmojiFont> {
        self.emoji_font.as_ref()
    }

    /// Replace what comes from the library, and nothing else.
    pub fn set_library(&mut self, library: LibraryCx) {
        self.library = library;
    }

    /// Set (or freshen) one program's saved icon.
    pub fn set_program_icon(&mut self, program: &NameKey, icon: std::sync::Arc<[u8]>) {
        self.library.program_icons.insert(program.clone(), icon);
    }

    /// Set whether the right panel shows, and what opens it while it is
    /// closed (the app's saved settings, kept in step on every change).
    pub fn set_right_panel(&mut self, open: bool, opening: PanelOpening) {
        self.right_open = open;
        self.panel_opening = opening;
    }

    /// Set the open submenu of the left bar, if any. One that is `held` has
    /// a name being typed in it: the pointer passing over another icon leaves
    /// it open.
    pub fn set_submenu(&mut self, open: Option<Submenu>, held: bool) {
        self.submenu = open;
        self.submenu_held = held;
    }

    /// Set the form that edits something with a path of its own: the
    /// form's path and that one. Each field of the form then shows the
    /// problems reported at the same field of what it edits.
    pub fn set_form_scope(&mut self, scope: Option<(Path, Path)>) {
        self.form_scope = scope;
    }

    /// Set what is wrong with what that form edits, each at the field it
    /// edits.
    pub fn set_form_problems(&mut self, problems: Vec<Problem>) {
        self.form_problems = problems;
    }

    /// Take the user to the problem at `path` on the frames that follow:
    /// open what hides it, and put the keyboard in its field.
    pub fn cue_problem(&self, path: Path) {
        *self.cue.lock() = Some(path);
    }

    /// The path a form field at `path` edits, when a form is scoped.
    fn form_edited(&self, path: &Path) -> Option<Path> {
        let (form, edited) = self.form_scope.as_ref()?;
        let field = path.segments().strip_prefix(form.segments())?;
        Some(edited.join(field.iter().copied()))
    }

    /// Set the selected macro's known variable spellings (the
    /// app's derived data, rebuilt at commit and selection), and those of
    /// them that may name an item or a place, `for_references`.
    pub fn set_variable_names(&mut self, names: Vec<String>, for_references: Vec<String>) {
        self.variables = names;
        self.reference_variables = for_references;
    }

    /// Set the app's looks at monitors.
    pub fn set_monitor_looks(
        &mut self,
        looks: Vec<(MonitorSlot, crate::widgets::coord::MonitorLook)>,
    ) {
        self.monitor_looks = looks;
    }

    /// Set the connected monitors.
    pub fn set_monitors(&mut self, monitors: Vec<Monitor>) {
        self.monitors = monitors;
    }

    /// Set the items of the open form's items field, as they are
    /// grouped (the app's derived data).
    pub fn set_target_groups(&mut self, groups: std::sync::Arc<[crate::TargetGroup]>) {
        self.target_groups = groups;
    }

    /// Set what the pickers' `+` may make.
    pub fn set_making(&mut self, making: Making) {
        self.making = making;
    }

    /// Give the field at `path` what was made for it, by its reference
    /// text, as if it were picked there in the next frame. `None` takes
    /// back what no field took.
    pub fn set_made(&self, made: Option<(Path, String)>) {
        self.window.lock().made = made;
    }

    /// Set what new values start with.
    pub fn set_new_values(&mut self, new: NewValues) {
        self.new_values = new;
    }

    /// Set whether the window hides for an armed capture.
    pub fn set_hidden_for_recording(&self, hidden: bool) {
        self.window.lock().hidden_for_recording = hidden;
    }

    /// Set whether the window shows and has the keyboard.
    pub(crate) fn set_window_focused(&self, focused: bool) {
        self.window.lock().focused = focused;
    }

    /// Set whether the window hides in the system tray.
    pub fn set_tray_hidden(&self, hidden: bool) {
        self.window.lock().tray_hidden = hidden;
    }

    /// Set whether closing the window hides it in the tray.
    pub fn set_close_to_tray(&self, on: bool) {
        self.window.lock().close_to_tray = on;
    }

    /// Set whether the app has something to ask before its window closes.
    pub fn set_ask_before_close(&self, on: bool) {
        self.window.lock().ask_before_close = on;
    }

    /// Whether the user closed the window, and it stayed for the app to
    /// say what happens, since last asked.
    pub fn take_closed(&self) -> bool {
        std::mem::take(&mut self.window.lock().closed)
    }

    /// Take since when the place marker that came last, of those drawn
    /// since this was last asked, has blinked.
    pub fn take_marker_since(&self) -> Option<Instant> {
        self.window.lock().marker_since.take()
    }

    /// Ask the shell to focus the main window on its next frame.
    pub fn request_focus(&self) {
        self.window.lock().focus_requested = true;
    }

    /// Close every row menu and choice list at the next frame's
    /// start, before anything paints.
    pub fn request_close_popups(&self) {
        self.window.lock().close_popups_requested = true;
    }

    /// Put `text` on the clipboard on the next frame.
    pub fn copy_text(&self, text: String) {
        self.window.lock().copied_text = Some(text);
    }

    /// Ask the shell to quit on its next frame, without showing
    /// the window first.
    pub fn request_quit(&self) {
        self.window.lock().quit_requested = true;
    }

    /// The problems reported at `path`, or at what the open form edits there.
    pub(crate) fn problems_at(&self, path: &Path) -> Vec<Problem> {
        let edited = self.form_edited(path);
        let problems = self.problems.lock();
        problems
            .iter()
            .chain(&self.form_problems)
            .filter(|p| p.scope == *path || Some(&p.scope) == edited.as_ref())
            .cloned()
            .collect()
    }

    /// Every problem reported at `path` or below it, the form's edited
    /// thing's too when the form is there.
    pub(crate) fn problems_within(&self, path: &Path) -> Vec<Problem> {
        let edited = self
            .form_scope
            .as_ref()
            .filter(|(form, _)| form.is_within(path))
            .map(|(_, edited)| edited);
        let problems = self.problems.lock();
        problems
            .iter()
            .chain(&self.form_problems)
            .filter(|p| p.scope.is_within(path) || edited.is_some_and(|e| p.scope.is_within(e)))
            .cloned()
            .collect()
    }

    /// The problem a GoTo is still taking the user to.
    pub(crate) fn problem_cue(&self) -> Option<Path> {
        self.cue.lock().clone()
    }

    /// Whether a GoTo asked for the field shown at `path`.
    pub(crate) fn cue_matches(&self, path: &Path) -> bool {
        let Some(want) = self.problem_cue() else {
            return false;
        };
        *path == want || self.form_edited(path).as_ref() == Some(&want)
    }

    /// The GoTo reached what it asked for.
    pub(crate) fn cue_arrived(&self) {
        *self.cue.lock() = None;
    }

    /// The references a picker of `kind` may offer.
    pub fn ref_options(&self, kind: EntityKind) -> std::sync::Arc<[RefOption]> {
        self.library.options.for_kind(kind)
    }

    /// What opens the closed right panel, as the settings say.
    pub fn panel_opening(&self) -> PanelOpening {
        self.panel_opening
    }

    /// The selected macro's known variable names, spelled as
    /// declared, for `{variable}` and `@` completion (`fields.md`).
    pub fn variable_names(&self) -> Vec<String> {
        self.variables.clone()
    }

    /// Those of [`Self::variable_names`] that may name an item or a place: the
    /// macro's own, but for numbers, for their pickers (`fields.md`).
    pub(crate) fn reference_variable_names(&self) -> Vec<String> {
        self.reference_variables.clone()
    }

    /// Whether the main window hides for an armed capture
    /// (`recording-input.md`): while true the shell shows no
    /// panels and keeps polling the app.
    pub fn hidden_for_recording(&self) -> bool {
        self.window.lock().hidden_for_recording
    }

    /// Whether the main window shows and has the keyboard, as of its last
    /// frame.
    pub fn window_focused(&self) -> bool {
        self.window.lock().focused
    }

    /// Whether the main window hides in the system tray (the tray
    /// menu's Hide item): like [`Self::hidden_for_recording`] the
    /// shell unmaps the window and keeps polling the app, so the
    /// tray's Focus can bring it back while hidden.
    pub fn tray_hidden(&self) -> bool {
        self.window.lock().tray_hidden
    }

    /// The user closed the window: `true` when it stays for the app to
    /// say what happens (hide in the tray, or ask first).
    pub fn window_closed(&self) -> bool {
        let mut window = self.window.lock();
        let stays = window.close_to_tray || window.ask_before_close;
        window.closed |= stays;
        stays
    }

    /// Take a pending request to focus the main window (a tray
    /// Focus while shown): `true` once, then cleared.
    pub fn take_focus_request(&self) -> bool {
        std::mem::take(&mut self.window.lock().focus_requested)
    }

    /// Take a pending request to close every row menu and choice
    /// list: another surface opened (`surfaces.md`). `true` once,
    /// then cleared.
    pub(crate) fn take_close_popups_request(&self) -> bool {
        std::mem::take(&mut self.window.lock().close_popups_requested)
    }

    /// What the pickers' `+` may make now (`lists.md`).
    pub(crate) fn making(&self) -> Making {
        self.making.clone()
    }

    /// Take the reference text of what was made for the field at `path`
    /// ([`Intent::Make`]): once, then cleared.
    pub(crate) fn take_made(&self, path: &Path) -> Option<String> {
        let made = &mut self.window.lock().made;
        made.take_if(|(at, _)| at == path).map(|(_, wire)| wire)
    }

    /// Take text waiting to go to the clipboard: once, then cleared.
    pub(crate) fn take_copied_text(&self) -> Option<String> {
        self.window.lock().copied_text.take()
    }

    /// Take a pending request to quit (the tray's Quit): `true`
    /// once, then cleared. The shell closes without showing the
    /// window first.
    pub fn take_quit_request(&self) -> bool {
        std::mem::take(&mut self.window.lock().quit_requested)
    }

    /// Snapshot the layer holding keyboard focus at this
    /// frame's start (the root `ShowCx` creation, before
    /// anything paints): a focused field surrenders its focus
    /// while painting the very key press a later widget asks
    /// about, so frame-start is the last moment the focus
    /// still answers truthfully.
    pub(crate) fn snapshot_focus(&self, ctx: &egui::Context) {
        let layer = layout::focus_layer(ctx);
        self.window.lock().focus_layer = layer;
    }

    /// The layer that held keyboard focus at this frame's
    /// start, if the snapshot has one.
    pub(crate) fn focus_layer_at_frame_start(&self) -> Option<egui::LayerId> {
        self.window.lock().focus_layer
    }

    /// Take note that a place's marker shows this frame and has blinked
    /// since `since`, for its outline on the desktop to blink with it.
    pub(crate) fn marker_blinks(&self, since: Instant) {
        let newest = &mut self.window.lock().marker_since;
        *newest = (*newest).max(Some(since));
    }

    /// The items of the open form's items field, as they are grouped
    /// (`fields.md`).
    pub fn target_groups(&self) -> std::sync::Arc<[crate::TargetGroup]> {
        self.target_groups.clone()
    }

    /// What new values start with, which a form's Advanced group counts
    /// its changed fields against (`layout.md`).
    pub(crate) fn new_values(&self) -> &NewValues {
        &self.new_values
    }

    /// Every tag that something of `kind` has, for the completion of a
    /// field that holds such tags.
    pub fn known_tags(&self, kind: EntityKind) -> &[String] {
        match kind {
            EntityKind::Macro => &self.library.macro_tags,
            EntityKind::Of(sqyre_domain::ProgramEntityKind::Item) => &self.library.item_tags,
            EntityKind::Program
            | EntityKind::Action
            | EntityKind::Variable
            | EntityKind::Variant
            | EntityKind::Of(_) => &[],
        }
    }

    /// The recorded geometry of the search area `coord` names, when
    /// the app derived it (its cell canvas draws over it).
    pub fn area_geometry(
        &self,
        coord: &CoordRef<kind::SearchArea>,
    ) -> Option<crate::widgets::coord::AreaGeometry> {
        match coord {
            CoordRef::Entity(target) => self
                .library
                .geometries
                .area(target.area.program.key(), target.area.name.key())
                .cloned(),
            _ => None,
        }
    }

    /// The steps of the mouse path `coord` names, when its file was read.
    pub(crate) fn path_steps(
        &self,
        coord: &CoordRef<kind::MousePath>,
    ) -> Option<std::sync::Arc<[sqyre_domain::PathStep]>> {
        match coord {
            CoordRef::Entity(path) => self
                .library
                .geometries
                .path(path.program.key(), path.name.key())
                .cloned(),
            CoordRef::Unset | CoordRef::Var(_) | CoordRef::Malformed(_) => None,
        }
    }

    /// The recorded geometry of the point `coord` names.
    pub fn point_geometry(
        &self,
        coord: &CoordRef<kind::Point>,
    ) -> Option<crate::widgets::coord::PointGeometry> {
        match coord {
            CoordRef::Entity(sqyre_domain::PointTarget::Point(point)) => self
                .library
                .geometries
                .point(point.program.key(), point.name.key())
                .copied(),
            _ => None,
        }
    }

    /// What the app's look at `monitor` came to; `None` until one is
    /// asked for ([`Intent::Look`]).
    pub fn monitor_look(&self, monitor: MonitorSlot) -> Option<crate::widgets::coord::MonitorLook> {
        let look = self.monitor_looks.iter().find(|(slot, _)| *slot == monitor);
        look.map(|(_, look)| look.clone())
    }

    /// The monitors connected now, in the desktop's order.
    pub(crate) fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// The saved process icon of the program `program` names, when
    /// the app derived one: rows and fields naming that program (or
    /// a reference into it) paint it beside the name.
    pub fn program_icon(&self, program: &NameKey) -> Option<std::sync::Arc<[u8]>> {
        self.library.program_icons.get(program).cloned()
    }
}

/// One frame's rendering context: the egui `Ui`, this node's path,
/// the [`FrameCx`], the theme, and the intents collected so far.
pub struct ShowCx<'a> {
    ui: &'a mut egui::Ui,
    path: Path,
    cx: &'a FrameCx,
    intents: &'a mut Vec<Intent>,
    theme: &'a Theme,
    place: Place,
    textures: &'a mut crate::widgets::texture::TextureStore,
    pub(crate) names: crate::walk::FieldNames,
    /// The tooltip of the form field this is inside of.
    pub(crate) tip: Option<Rc<str>>,
    pub(crate) rows: RowCount,
}

/// What a [`ShowCx`] holds beside its `Ui` and path: this frame's
/// services, theme, textures and intent sink.
pub(crate) struct Rest<'a> {
    pub(crate) cx: &'a FrameCx,
    pub(crate) intents: &'a mut Vec<Intent>,
    pub(crate) theme: &'a Theme,
    pub(crate) place: Place,
    pub(crate) textures: &'a mut crate::widgets::texture::TextureStore,
    pub(crate) names: crate::walk::FieldNames,
    /// The tooltip of the form field this is inside of.
    pub(crate) tip: Option<Rc<str>>,
    pub(crate) rows: RowCount,
    /// The path of the node this rest belongs to.
    pub(crate) path: Path,
}

impl Rest<'_> {
    /// A context for the node at `path`, on a child `Ui`.
    pub(crate) fn at<'b>(&'b mut self, ui: &'b mut egui::Ui, path: Path) -> ShowCx<'b> {
        ShowCx {
            ui,
            path,
            cx: self.cx,
            intents: self.intents,
            theme: self.theme,
            place: self.place,
            textures: self.textures,
            names: self.names,
            tip: self.tip.clone(),
            rows: self.rows.clone(),
        }
    }

    /// `response` is the control that a field's value is edited in: it
    /// takes the keyboard when a GoTo asked for the field, and has the
    /// field's tooltip (`layout.md`).
    pub(crate) fn field_control(&self, ui: &mut egui::Ui, response: &egui::Response) {
        offer_focus(self.cx, &self.path, response);
        self.field_tip(ui, response);
    }

    /// The tooltip of the field this is inside of, on `response`, a part
    /// of it.
    pub(crate) fn field_tip(&self, ui: &mut egui::Ui, response: &egui::Response) {
        if let Some(tip) = &self.tip {
            crate::surface::tip(ui, response, tip.as_ref());
        }
    }
}

/// The rows of a grouped list as the one tree view takes them.
fn shell_rows<Id: Clone>(
    rows: &[widgets::list::GroupedListRow<Id>],
    theme: &Theme,
) -> Vec<widgets::tree::ShellRow<Id>> {
    let tint = theme.palette().accent_wash;
    let row = |row: &widgets::list::GroupedListRow<Id>| widgets::tree::ShellRow {
        id: row.id.clone(),
        depth: row.depth,
        is_dir: row.group,
        selectable: !row.group,
        open: row.group.then_some(row.open),
        hidden: false,
        continues: false,
        nesting: widgets::tree::Nesting::Block(tint),
    };
    rows.iter().map(row).collect()
}

/// The id of a list, grid or type list's empty-space sense.
fn away_id(ui: &mut egui::Ui, path: &Path) -> egui::Id {
    ui.make_persistent_id((path, "away"))
}

impl<'a> ShowCx<'a> {
    pub(crate) fn new(
        ui: &'a mut egui::Ui,
        path: Path,
        cx: &'a FrameCx,
        intents: &'a mut Vec<Intent>,
        theme: &'a Theme,
        textures: &'a mut crate::widgets::texture::TextureStore,
    ) -> Self {
        // The frame's one root context: snapshot the keyboard
        // focus before anything paints (see `focused_in_layer`).
        cx.snapshot_focus(ui.ctx());
        if cx.take_close_popups_request() {
            crate::surface::close_popups(ui.ctx());
        }
        if let Some(text) = cx.take_copied_text() {
            ui.ctx().copy_text(text);
        }
        Self {
            ui,
            path,
            cx,
            intents,
            theme,
            place: Place::Center,
            textures,
            names: crate::walk::FieldNames::Own,
            tip: None,
            rows: RowCount::start(),
        }
    }

    pub const fn theme(&self) -> &'a Theme {
        self.theme
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn child_path(&self, segment: Segment) -> Path {
        self.path.child(segment)
    }

    pub(crate) fn ui(&mut self) -> &mut egui::Ui {
        self.ui
    }

    /// The `Ui`, and the rest of the context beside it: a container
    /// runs on the one while [`Rest::at`] opens a context on the child
    /// `Ui` it gives.
    pub(crate) fn split(&mut self) -> (&mut egui::Ui, Rest<'_>) {
        let rest = Rest {
            cx: self.cx,
            intents: self.intents,
            theme: self.theme,
            place: self.place,
            textures: self.textures,
            names: self.names,
            tip: self.tip.clone(),
            rows: self.rows.clone(),
            path: self.path.clone(),
        };
        (self.ui, rest)
    }

    /// Run `f` on a context wrapping a horizontal row's child `Ui`.
    pub fn horizontal<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        crate::layout::centred_row(ui, |ui| f(&mut rest.at(ui, path)))
    }

    /// [`Self::horizontal`] that wraps onto the next line when the
    /// row is full.
    pub fn horizontal_wrapped<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        crate::layout::centred_wrapped_row(ui, |ui| f(&mut rest.at(ui, path)))
    }

    /// The rest of a row, filled from its right end. Text in it is cut
    /// short to fit.
    pub fn trailing<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let mut inner = rest.at(ui, path);
            f(&mut inner)
        })
        .inner
    }

    /// Run `f` on a context wrapping a vertical stack's child `Ui`.
    pub fn vertical<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        ui.vertical(|ui| f(&mut rest.at(ui, path))).inner
    }

    /// One row of a list or form, whatever `f` shows in it: every other
    /// one stands on a darker stripe (`layout.md`). The controls that are
    /// a row by themselves already are one.
    pub fn row<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        match std::mem::replace(&mut rest.rows, RowCount::InRow).take() {
            Some(index) => stripe::striped(ui, index, |ui| f(&mut rest.at(ui, path))),
            None => f(&mut rest.at(ui, path)),
        }
    }

    /// Run `f`, whose rows are a list or form of their own.
    pub fn list<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        rest.rows = RowCount::start();
        f(&mut rest.at(ui, path))
    }

    /// [`Self::list`], and whether a click or tap landed on empty space of
    /// it (`lists.md`). `f` returns whether a row took the click.
    pub fn list_away(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> bool) -> bool {
        let area = self.ui.available_rect_before_wrap();
        let id = away_id(self.ui, &self.path);
        let empty = widgets::list::sense_empty(self.ui, area, id);
        let took = self.list(f);
        empty.clicked_empty(self.ui, area, took)
    }

    /// Queue an intent for the app to apply after this frame.
    pub fn intent(&mut self, intent: Intent) {
        self.intents.push(intent);
    }

    /// Ask for another frame: a ticking widget (spinner) asks
    /// [`Repaint::Tick`](crate::Repaint::Tick) while it shows, a
    /// paced one [`Repaint::At`](crate::Repaint::At).
    pub fn repaint(&self, repaint: crate::Repaint) {
        repaint.apply(self.ui.ctx());
    }

    /// The mark that the field at `path` shows beside it, for the problems
    /// exactly there.
    pub(crate) fn field_problem(&self, path: &Path) -> Option<crate::ProblemMark> {
        crate::ProblemMark::of(&self.cx.problems_at(path))
    }

    /// What the pickers' `+` may make now.
    pub(crate) fn making(&self) -> Making {
        self.cx.making()
    }

    /// What was made for the field at `path`, once.
    pub(crate) fn take_made(&self, path: &Path) -> Option<String> {
        self.cx.take_made(path)
    }

    /// Reference options of `kind` for a picker.
    pub fn ref_options(&self, kind: EntityKind) -> std::sync::Arc<[RefOption]> {
        self.cx.ref_options(kind)
    }

    /// The saved process icon of the program `program` names,
    /// when the app derived one.
    pub fn program_icon(&self, program: &NameKey) -> Option<std::sync::Arc<[u8]>> {
        self.cx.program_icon(program)
    }

    /// The recorded geometry of the search area `coord` names.
    pub fn area_geometry(
        &self,
        coord: &CoordRef<kind::SearchArea>,
    ) -> Option<crate::widgets::coord::AreaGeometry> {
        self.cx.area_geometry(coord)
    }

    /// The recorded geometry of the point `coord` names.
    pub fn point_geometry(
        &self,
        coord: &CoordRef<kind::Point>,
    ) -> Option<crate::widgets::coord::PointGeometry> {
        self.cx.point_geometry(coord)
    }

    /// What the app's look at `monitor` came to.
    pub fn monitor_look(&self, monitor: MonitorSlot) -> Option<crate::widgets::coord::MonitorLook> {
        self.cx.monitor_look(monitor)
    }

    /// The monitors connected now, in the desktop's order.
    pub fn monitors(&self) -> &[Monitor] {
        self.cx.monitors()
    }

    /// Show a child view in the container `room` picks, under its
    /// path segment. The left bar's and the right panel's views show through
    /// [`Self::bar`] and [`Self::side`].
    pub fn place<V: View>(&mut self, room: Room, segment: Segment, view: &mut V) {
        let path = self.path.child(segment);
        let (ui, mut rest) = self.split();
        rest.place = Place::from(room);
        rest.rows = RowCount::start();
        layout::show_place(ui, room, &path, |ui| {
            ui.push_id(path.clone(), |ui| {
                let mut child = rest.at(ui, path.clone());
                view.show(&mut child);
            });
        });
    }

    /// Show a child view in the left bar, beside the middle, under its path
    /// segment (`layout.md`).
    pub fn bar<V: View>(&mut self, segment: Segment, view: &mut V) {
        let path = self.path.child(segment);
        let (ui, mut rest) = self.split();
        // Before anything that could take the touch is shown.
        layout::swipe::watch(ui.ctx(), rest.cx.right_open);
        rest.place = Place::Left;
        rest.rows = RowCount::start();
        layout::show_bar(ui, |ui| {
            ui.push_id(path.clone(), |ui| view.show(&mut rest.at(ui, path)));
        });
        // Closing a submenu ends its search, which other intents may name
        // rows of by their place.
        rest.intents
            .sort_by_key(|intent| matches!(intent, Intent::Submenu(_)));
    }

    /// Show a child view in the right panel, under its path segment;
    /// closed, the panel's strip shows what the view says of itself.
    pub fn side<V: SideView>(&mut self, segment: Segment, view: &mut V) {
        let was_open = self.cx.right_open;
        let mut open = was_open;
        let path = self.path.child(segment);
        let mark = crate::ProblemMark::of(&self.cx.problems_within(&path));
        let (ui, mut rest) = self.split();
        let picture = view.strip().shown(ui, &mut rest);
        rest.place = Place::Right;
        rest.rows = RowCount::start();
        let drawn = layout::Side {
            theme: rest.theme,
            opening: rest.cx.panel_opening(),
            strip: &layout::StripFace { picture, mark },
        };
        layout::show_side(ui, &drawn, &mut open, |ui| {
            ui.push_id(path.clone(), |ui| view.show(&mut rest.at(ui, path)));
        });
        if open != was_open {
            rest.intents.push(toggle_right_panel());
        }
    }

    /// Show a child view in the current container, under its segment.
    pub fn show_child<V: View>(&mut self, segment: Segment, view: &mut V) {
        let path = self.path.child(segment);
        let (ui, mut rest) = self.split();
        ui.push_id(path.clone(), |ui| view.show(&mut rest.at(ui, path)));
    }

    /// A plain text label.
    pub fn text(&mut self, text: &str) {
        self.ui.label(text);
    }

    /// `text` as a button: a click returns `true`.
    pub fn text_button(&mut self, text: &str) -> bool {
        let response = self
            .ui
            .add(egui::Label::new(text).sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        widgets::labeled(&response, egui::Role::Button, true, text);
        response.clicked()
    }

    /// The text of a row with `buttons` icon buttons after it, cut short
    /// where the row has no room for all of it (`layout.md`). Its tooltip
    /// pictures the `place` it names, else holds what was cut.
    pub fn row_text(&mut self, text: &str, buttons: usize, place: Option<&crate::PlaceRef>) {
        let (ui, mut rest) = self.split();
        let room = widgets::elide::room_before(ui, buttons);
        let body = egui::TextStyle::Body;
        let (label, cut) = widgets::elide::elided_label(ui, text, body, room, egui::Label::new);
        let pictured = widgets::place_tip::place_tip(ui, &mut rest, &label, place);
        if cut && !pictured {
            crate::surface::tip(ui, &label, text);
        }
    }

    /// The row `contents` show, naming `place`: wherever the pointer is on
    /// it, the place is outlined on the desktop and pictured in a tooltip,
    /// unless a control there has its own.
    pub fn place_row(&mut self, place: &crate::PlaceRef, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        let row = ui.scope(|ui| contents(&mut rest.at(ui, path))).response;
        widgets::place_tip::place_tip(ui, &mut rest, &row, Some(place));
    }

    /// The header that opens and closes the section named `label`, holding
    /// `count`: its arrow and name are one button. `true` when it is to
    /// open or close, by a click or by ← and →.
    pub fn section_toggle(&mut self, label: &str, count: usize, open: bool) -> bool {
        let arrow = ActionIconSpec::Glyph(if open {
            glyph::CARET_DOWN
        } else {
            glyph::CARET_RIGHT
        });
        let lead = widgets::list::glyph_lead(&arrow);
        let count = widgets::count::CountBubble::new(self.ui, self.theme, count);
        let header =
            widgets::list::list_row_icon_response(self.ui, label, false, Some(lead), Some(count));
        header.clicked() || widgets::list::header_keys_toggle(self.ui, &header, open)
    }

    /// Pop a new problem's tooltip once (I17): when `newest_since`
    /// passes the `seen_since` watermark, show `message` as a forced
    /// tooltip and raise the mark. egui 0.38 popups run an invisible
    /// sizing pass on their first frame, so the pop is shown on the
    /// fresh frame and the one after — visible exactly once.
    pub fn show_problem_once(&mut self, newest_since: u64, seen_since: &mut u64, message: &str) {
        let response = self.ui.label("");
        let pop_id = response.id.with("problem-pop");
        let popping: bool = crate::widgets::temp::temp_state(&response.ctx, pop_id);
        let fresh = newest_since > 0 && newest_since > *seen_since;
        if fresh {
            *seen_since = newest_since;
        }
        if fresh || popping {
            response.show_tooltip_text(message.to_string());
        }
        crate::widgets::temp::set_temp_state(&response.ctx, pop_id, fresh);
    }

    /// The brand loading spinner beside `message`, which says what is under
    /// way. While it shows it keeps asking for frames at its pace.
    pub fn loading(&mut self, message: &str) {
        widgets::spinner::loading_row(self.ui, self.textures, self.theme, message);
    }

    /// The brand button at the toolbar's left end: the Sqyre
    /// shield, opening the command palette (its accessible name
    /// is the app's). While the macro named `running` runs, it is the
    /// button that stops it, and the shield's S animates as the trace
    /// spinner. `true` when clicked.
    pub fn brand_button(&mut self, running: Option<&str>) -> bool {
        widgets::brand_button(self.ui, self.textures, self.theme, running)
    }

    /// The one button (`layout.md`): icon-only, so `label` is
    /// required as its accessible name and hover tip — never
    /// unnamed, and never drawn. `true` when clicked.
    pub fn icon_button(&mut self, icon: ActionIconSpec, label: &str) -> bool {
        widgets::icon_button(self.ui, &icon, label)
    }

    /// An icon-only button tinted by what it does
    /// ([`ButtonKind`]: red deletes/clears, green adds/creates).
    pub fn icon_button_kind(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        kind: crate::widgets::ButtonKind,
        enabled: bool,
        tip: &str,
    ) -> bool {
        widgets::icon_button_kind(self.ui, &icon, label, kind, self.theme, enabled, tip)
    }

    /// The green `+` that adds to a list, named `label`.
    pub fn add_button(&mut self, label: &str) -> bool {
        widgets::list::add_button(self.ui, self.theme, label, Ok(label))
    }

    /// An icon-only toggle tab (a page tab): keeps its frame while
    /// `selected`, and its accessible name says so. `true` when clicked.
    pub fn tab_button(&mut self, icon: ActionIconSpec, label: &str, selected: bool) -> bool {
        widgets::tab_button(self.ui, &icon, label, selected)
    }

    /// [`Self::tab_button`] in [`Self::foot_tabs`], which
    /// scrolls to it when it becomes the selected one. A `count`
    /// of what it holds stands in a bubble on its corner.
    pub fn scrolled_tab_button(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        selected: bool,
        count: Option<usize>,
    ) -> bool {
        widgets::button::scrolled_tab_button(self.ui, self.theme, &icon, label, selected, count)
    }

    /// An icon-only button with an enabled state; `tip` is the
    /// disabled reason, or the label itself when empty.
    pub fn icon_button_enabled(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        enabled: bool,
        tip: &str,
    ) -> bool {
        widgets::icon_button_enabled(self.ui, &icon, label, enabled, tip)
    }

    /// A neutral icon-only button named `label` whose hover tip, enabled or not,
    /// is `tip`: for one that says more than its name.
    pub fn icon_button_tipped(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        enabled: bool,
        tip: &str,
    ) -> bool {
        let kind = widgets::ButtonKind::Neutral;
        widgets::icon_button_tipped(self.ui, &icon, label, kind, self.theme, enabled, tip).clicked()
    }

    /// Run: green while it can be pressed. `tip` says why it is off, or is empty.
    pub fn run_button(&mut self, enabled: bool, tip: &str) -> bool {
        widgets::run_button(self.ui, self.theme, enabled, tip)
    }

    /// A button that saves: it glows while there is something to save.
    /// `tip` says why it is off, or is empty.
    pub fn save_button(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        enabled: bool,
        tip: &str,
    ) -> bool {
        widgets::save_button(self.ui, self.theme, &icon, label, enabled, tip)
    }

    /// Let the bar being shown move the window, while the desktop's
    /// title bar is off. Call it before the bar's controls.
    pub fn window_drag_bar(&mut self) {
        crate::window_frame::drag_bar(self.ui, self.theme);
    }

    /// The rest of the window's top row: the window's buttons at its right
    /// end, while the desktop's title bar is off, and the title's `parts` in
    /// the window's middle, the one that `rename` names as a field.
    pub fn title_row<Id: PartialEq + Clone>(
        &mut self,
        parts: &[widgets::title::TitlePart<Id>],
        rename: Option<widgets::list::RowRename<'_, Id>>,
    ) -> widgets::title::TitleOutcome<Id> {
        let path = self.path.child(Segment::Field("title"));
        let from = self.ui.cursor().left();
        let to = crate::window_frame::window_buttons(self.ui, self.theme);
        widgets::title::title(
            self.ui,
            self.theme,
            self.textures,
            &path,
            from..=to,
            parts,
            rename,
        )
    }

    /// The one record button (`layout.md`): a filled red circle.
    pub fn record_button(&mut self, label: &str, enabled: bool, tip: &str) -> bool {
        widgets::record_button(self.ui, label, enabled, tip)
    }

    /// A button with a popup hanging from it at `path`, holding what
    /// `contents` shows (`surfaces.md`). A click toggles `open`, the
    /// caller's view state; a press outside or Esc clears it.
    pub fn popup_button(
        &mut self,
        path: &Path,
        icon: ActionIconSpec,
        label: &str,
        kind: crate::widgets::ButtonKind,
        open: &mut bool,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let color = kind.color(self.ui, self.theme);
        let icon = widgets::RowIcon::Spec(icon);
        let anchor = widgets::toggle_response(self.ui, icon, label, color, *open);
        self.popup_from(&anchor, path, open, contents);
    }

    /// The popup at `path` of the button `anchor`, a click on which toggles
    /// `open`.
    fn popup_from(
        &mut self,
        anchor: &egui::Response,
        path: &Path,
        open: &mut bool,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        if anchor.clicked() {
            *open = !*open;
        }
        let (ui, mut rest) = self.split();
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::form(id, anchor, open).show(ui, |ui| {
            let path = path.clone();
            contents(&mut rest.at(ui, path));
        });
    }

    /// The search of `list`, which keeps the one order it has
    /// (`action-tree.md`), with a [`Self::popup_button`] that adds to it at
    /// the field's right end.
    /// Returns whether the query changed.
    pub fn search_with_popup(
        &mut self,
        list: &str,
        query: &mut String,
        (path, icon, label): (&Path, ActionIconSpec, &str),
        open: &mut bool,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) -> bool {
        let (ui, rest) = self.split();
        let color = crate::widgets::ButtonKind::Create.color(ui, rest.theme);
        let is_open = *open;
        let mut anchor = None;
        let mut add = |ui: &mut egui::Ui, _: &str| {
            let icon = widgets::RowIcon::Spec(icon.clone());
            anchor = Some(widgets::toggle_response(ui, icon, label, color, is_open));
        };
        let changed = layout::centred_row(ui, |ui| {
            let width = ui.available_width();
            let add: Option<&mut widgets::list::ShowAdd<'_>> = Some(&mut add);
            widgets::list::page_search_field(ui, rest.theme, list, query, None, add, width).changed
        });
        if let Some(anchor) = anchor {
            self.popup_from(&anchor, path, open, contents);
        }
        changed
    }

    /// Horizontal space between button clusters (a toolbar's
    /// groups, `layout.md`): one theme step, never a raw number.
    pub fn space(&mut self, step: sqyre_theme::Space) {
        self.ui.add_space(self.theme.space(step));
    }

    /// Space that pushes the next `buttons` icon buttons to the row's right
    /// end; none in a row with no room to spare.
    pub fn space_before_last(&mut self, buttons: usize) {
        widgets::space_before_last(self.ui, buttons);
    }

    /// The line between two groups of buttons in a row (`layout.md`).
    pub fn row_separator(&mut self) {
        widgets::row_separator(self.ui, self.theme);
    }

    /// Pinned foot space for this panel (`layout.md`): a button
    /// area (view switches, the tree's Record) that stays
    /// visible while the panel's content scrolls above it. Show
    /// it before the scrolling content; egui's bottom panel
    /// reserves its height first.
    pub fn panel_foot(&mut self, segment: Segment, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let path = self.child_path(segment);
        let (ui, mut rest) = self.split();
        layout::foot(ui, &ui.make_persistent_id(path.clone()), |ui| {
            contents(&mut rest.at(ui, path))
        });
    }

    /// A page's view tabs, as `tabs` shows them, in the panel's pinned foot:
    /// one under the other in the left bar, where they scroll when they would
    /// take more than half of it (`layout.md`).
    pub fn foot_tabs(&mut self, segment: Segment, tabs: impl FnOnce(&mut ShowCx<'_>)) {
        let half = self.ui.available_height() / 2.0;
        self.panel_foot(segment, |cx| {
            let path = cx.path.clone();
            let (ui, mut rest) = cx.split();
            // The foot has the room of its last frame only: let it grow.
            ui.set_max_height(half);
            crate::surface::scroll_within(ui, half, |ui| {
                layout::bar_column(ui, |ui| tabs(&mut rest.at(ui, path)));
            });
        });
    }

    /// Run `f` inside a vertical scroll area in this node's scope.
    pub fn scroll_vertical<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        widgets::list::scroll_vertical(ui, |ui| f(&mut rest.at(ui, path)))
    }

    /// Run `f` in a prompt's or popup's vertical scroll area: as tall as
    /// what it holds, where [`Self::scroll_vertical`] fills its panel.
    pub fn scroll_to_fit(&mut self, f: impl FnOnce(&mut ShowCx<'_>)) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        crate::surface::scroll_to_fit(ui, |ui| f(&mut rest.at(ui, path)));
    }

    /// [`Self::horizontal`] that scrolls sideways when the row is wider
    /// than the panel.
    pub fn horizontal_scrolled<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        widgets::list::scroll_horizontal(ui, |ui| rest.at(ui, path).horizontal(f))
    }

    /// A name's pair (`layout.md`): the icon of the field named `label`, a
    /// one-line entry bound to `value` and the button that adds an emoji to
    /// it. Returns
    /// whether the text changed (callers emit `Edited`) or was
    /// submitted with Enter. `help` joins the name on the field's
    /// tooltip. With `take_keys` it takes the keyboard this frame, the
    /// whole text selected.
    pub fn name_edit(
        &mut self,
        label: &str,
        help: &str,
        value: &mut String,
        take_keys: bool,
    ) -> widgets::text_edit::TextEntry {
        self.field_pair(label, help, |cx| {
            widgets::name_entry(cx.ui, cx.theme, label, value, take_keys)
        })
    }

    /// A checkbox carrying `label`. Returns whether it was toggled.
    pub fn checkbox(&mut self, label: &str, value: &mut bool) -> bool {
        widgets::checkbox(self.ui, label, value, "")
    }

    /// A field of the tags of `kind`, led by its icon and named by `label`
    /// (`fields.md`). Returns whether the tags changed (callers emit
    /// `Edited`).
    pub fn tags_edit(
        &mut self,
        label: &str,
        kind: EntityKind,
        tags: &mut Vec<sqyre_domain::TagName>,
    ) -> bool {
        crate::walk::tags_edit(self, label, "", None, kind, tags)
    }

    /// A bare one-line text entry for the answer to a question the
    /// user wrote, shown under that question's own text. It takes the
    /// keyboard focus when `focus` (a surface whose content was just
    /// replaced focuses its first field again, surfaces.md).
    pub fn focused_text_edit(&mut self, label: &str, value: &mut String, focus: bool) -> bool {
        let response = widgets::singleline_response(self.ui, label, value);
        if focus {
            response.request_focus();
        }
        response.changed()
    }

    /// A multi-line text editor bound to `value`, named by `label`.
    /// Returns whether the text changed (callers emit `Edited`).
    pub fn multiline_edit(&mut self, label: &str, value: &mut String, rows: usize) -> bool {
        widgets::multiline(self.ui, self.theme, label, value, rows)
    }

    /// The selected macro's known variable names, for
    /// `{variable}` completion in editors (`fields.md`).
    pub fn variable_names(&self) -> Vec<String> {
        self.cx.variable_names()
    }

    /// Those of [`Self::variable_names`] that may name an item or a place.
    pub(crate) fn reference_variable_names(&self) -> Vec<String> {
        self.cx.reference_variable_names()
    }

    /// The selected macro's known variables, for chips (`fields.md`):
    /// derived by the app, read here.
    pub(crate) fn known_variables(&self) -> sqyre_domain::KnownVariableNames {
        let names = self.variable_names().into_iter();
        sqyre_domain::known_variable_set(names.map(sqyre_domain::EntityName::new))
    }

    /// A line that names the variable `name`, as a chip between
    /// `before` and `after` (`fields.md`).
    pub fn variable_line(&mut self, before: &str, name: &str, after: &str) {
        use widgets::pill::PillRun;
        let text = |text: &str| (!text.is_empty()).then(|| PillRun::Text(text.to_string()));
        let chip = PillRun::Reference {
            name: name.to_string(),
            known: true,
        };
        let runs: Vec<PillRun> = text(before)
            .into_iter()
            .chain([chip])
            .chain(text(after))
            .collect();
        widgets::pill::chip_line(self.ui, self.theme, &runs);
    }

    /// A multi-line builder editor with `@` completion
    /// (`fields.md`): while an unfinished `@…` is typed, its
    /// matching known names show by the box; picking one replaces
    /// just that token. Returns whether it changed.
    pub fn multiline_at_completion(
        &mut self,
        label: &str,
        value: &mut String,
        rows: usize,
    ) -> bool {
        let known = self.cx.variable_names();
        widgets::multiline_with_at_completion(self.ui, self.theme, label, value, rows, &known)
    }

    /// The editor of a macro's YAML (`fields.md`), which fills the room
    /// that is left. A problem at entry `n` under `path` is marked at the
    /// text's line `n`, counted from 0, and a GoTo to it or to `path` puts
    /// the text cursor there. Returns whether the text changed.
    pub fn yaml_edit(&mut self, label: &str, value: &mut String, path: &Path) -> bool {
        let line_at = |place: &Path| match *place.segments().strip_prefix(path.segments())? {
            [Segment::Index(line)] => Some(line),
            _ => None,
        };
        let found = self.cx.problems_within(path);
        let marks: Vec<_> = found
            .iter()
            .filter_map(|problem| {
                let line = line_at(&problem.scope)?;
                let mark = crate::ProblemMark::of([problem])?;
                Some(widgets::LineMark { line, mark })
            })
            .collect();
        let cue = self.cx.problem_cue().filter(|cue| cue.is_within(path));
        let goes_to = cue.and_then(|cue| {
            self.cx.cue_arrived();
            line_at(&cue).or(marks.first().map(|marked| marked.line))
        });
        let lines = widgets::LineMarks {
            marks: &marks,
            goes_to,
        };
        let names = self.cx.variable_names();
        let variables = widgets::Variables {
            names: &names,
            theme: self.theme,
        };
        let named = |kind| self.cx.ref_options(kind);
        widgets::yaml_edit(self.ui, label, value, variables, &named, lines)
    }

    /// A read-only multi-line text display named by `label`.
    pub fn multiline_view(&mut self, label: &str, value: &str, rows: usize) {
        widgets::multiline_view(self.ui, self.theme, label, value, rows)
    }

    /// [`crate::repaint::track_hover`], for a view's own `slot`.
    pub fn track_hover<T: PartialEq>(&mut self, slot: &mut Option<T>, now: Option<T>) {
        crate::repaint::track_hover(self.ui.ctx(), slot, now);
    }

    /// The problem mark (`layout.md`), its tooltip saying why. A click
    /// asks to go to the problem it stands for.
    pub fn problem_mark(&mut self, mark: &crate::ProblemMark) {
        widgets::problem_mark::problem_mark(self.ui, self.theme, mark, self.intents);
    }

    /// Whether a GoTo is waiting to put the keyboard in this field.
    pub(crate) fn cue_matches(&self) -> bool {
        self.cx.cue_matches(&self.path)
    }

    /// [`Rest::field_control`].
    pub(crate) fn field_control(&mut self, response: &egui::Response) {
        let (ui, rest) = self.split();
        rest.field_control(ui, response);
    }

    /// Scroll this field into view and finish the GoTo, when no editor
    /// took the keyboard.
    pub(crate) fn settle_cue(&mut self) {
        if !self.cue_matches() {
            return;
        }
        self.ui
            .scroll_to_rect(self.ui.min_rect(), Some(egui::Align::Center));
        self.cx.cue_arrived();
    }

    /// A list row with its problem mark, if any, after it: outside
    /// the row's own text and highlight (`lists.md`).
    pub fn marked_row<R>(
        &mut self,
        mark: Option<&crate::ProblemMark>,
        row: impl FnOnce(&mut ShowCx<'_>) -> R,
    ) -> R {
        self.row(|cx| cx.marked(mark, row))
    }

    /// Run `f` with `mark` beside what it shows, which is no row of its own,
    /// as a title is not.
    pub(crate) fn marked<R>(
        &mut self,
        mark: Option<&crate::ProblemMark>,
        f: impl FnOnce(&mut ShowCx<'_>) -> R,
    ) -> R {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        let mut intents = Vec::new();
        let shown = widgets::problem_mark::marked_row(ui, rest.theme, mark, &mut intents, |ui| {
            f(&mut rest.at(ui, path))
        });
        rest.intents.extend(intents);
        shown
    }

    /// One selectable list row; `true` when clicked.
    pub fn selectable_row(&mut self, label: &str, selected: bool) -> bool {
        self.selectable_row_outcome(label, selected).clicked
    }

    /// [`Self::selectable_row`] with its focus outcome (a
    /// virtual list's rows report whether they hold the
    /// keyboard, `lists.md`).
    pub(crate) fn selectable_row_outcome(&mut self, label: &str, selected: bool) -> RowOutcome {
        self.row(|cx| {
            let response = widgets::list::list_row_response(cx.ui, label, selected);
            RowOutcome::of(&response, None)
        })
    }

    /// [`Self::selectable_row_outcome`] led by `icon`, which is all it shows
    /// in the left bar (`layout.md`).
    pub fn icon_row_outcome(
        &mut self,
        icon: &ActionIconSpec,
        label: &str,
        selected: bool,
    ) -> RowOutcome {
        self.row(|cx| {
            let lead = Some(widgets::list::glyph_lead(icon));
            let response = widgets::list::panel_row(cx.ui, label, selected, lead, None);
            RowOutcome::of(&response, None)
        })
    }

    /// Every action type in its category's section, under a search, for a
    /// popup (`action-tree.md`). Returns the type picked; closing the
    /// popup is the caller's.
    pub fn action_type_picker(&mut self) -> Option<sqyre_domain::ActionType> {
        let id = self.ui.make_persistent_id((&self.path, "action-types"));
        widgets::action_types::action_type_picker(self.ui, self.theme, id)
    }

    /// The action types of `rows`, those of a category together, as
    /// [`Self::action_type_picker`] shows them, one of them selected. A
    /// click or an arrow key returns the type to select. Empty space of
    /// the list unselects (`lists.md`).
    pub fn action_type_list(
        &mut self,
        rows: &[widgets::action_types::ActionTypeRow],
    ) -> (Option<sqyre_domain::ActionType>, bool) {
        let id = away_id(self.ui, &self.path);
        widgets::action_types::action_type_list(self.ui, self.theme, rows, id)
    }

    /// The `options` with what each is for, in their sections under a search,
    /// for a popup (`lists.md`). `list` names them. Returns the place of the
    /// one picked; closing the popup is the caller's.
    pub fn described_picker(
        &mut self,
        list: &str,
        options: &[widgets::described::DescribedOption],
    ) -> Option<usize> {
        let id = self.ui.make_persistent_id((&self.path, list));
        widgets::described::described_picker(self.ui, self.theme, id, list, options)
    }

    /// A section's title row (`layout.md`): bold heading-size title,
    /// a count in a bubble when given, its `help` as a tooltip on
    /// the title, and `actions` at the right end of the row.
    pub fn section_heading(
        &mut self,
        title: &str,
        count: Option<usize>,
        help: &str,
        actions: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        widgets::heading::section_heading(ui, rest.theme, title, count, help, |ui| {
            actions(&mut rest.at(ui, path))
        });
    }

    /// A group's title inside a section (`layout.md`): bold body size.
    pub fn group_heading(&mut self, title: &str) {
        let (ui, rest) = self.split();
        widgets::heading::group_heading(ui, rest.theme, title);
    }

    /// A list's search row (lists.md): filter field, whose magnifier
    /// offers the orders that `sort` may hold and which ends in the
    /// list's `New` command button when `new` is given.
    /// Emits `Edited` at the search path when the query or sort
    /// changes and `Run(new)` on `New`.
    pub fn search_row(
        &mut self,
        list: &str,
        new: Option<Command>,
        query: &mut String,
        sort: &mut dyn sqyre_domain::WireEnum,
    ) -> SearchOutcome {
        let (ui, rest) = self.split();
        let outcome = widgets::list::search_row(ui, rest.theme, list, query, sort, new.is_some());
        if outcome.changed {
            let path = self.child_path(Segment::Field("search"));
            self.intent(Intent::Edited(path));
        }
        if outcome.new_clicked {
            if let Some(command) = new {
                let path = self.path.clone();
                self.intent(Intent::Run(path, command));
            }
        }
        SearchOutcome {
            changed: outcome.changed,
        }
    }

    /// One selectable row with its row menu (the commands its kind
    /// allows there, built by the renderer): a secondary click or
    /// Shift+F10 on the focused row opens it; a pick emits
    /// `Run(path, command)`. It shows what `picture` holds.
    pub fn menu_row(
        &mut self,
        path: &Path,
        label: &str,
        selected: bool,
        kind: EntityKind,
        picture: RowPicture<'_>,
    ) -> RowOutcome {
        let kind = (kind, kind.icon_only());
        self.picture_row(path, label, selected, kind, picture, None)
    }

    /// The [`Self::menu_row`] of a program: its saved `icon` (`lists.md`), or
    /// the Programs glyph when it has none, and the `count` of what it holds,
    /// if that is given. In the left bar that is all, and the name is the
    /// accessible name and the tooltip.
    pub fn program_row(
        &mut self,
        path: &Path,
        label: &str,
        selected: bool,
        icon: Option<&std::sync::Arc<[u8]>>,
        count: Option<usize>,
    ) -> RowOutcome {
        let picture = RowPicture {
            icon: icon.map(|bytes| IconView::Bytes(bytes)),
            images: icon.map_or(&[][..], std::slice::from_ref),
            place: None,
        };
        let icon_only = layout::in_bar(self.ui);
        let kind = (EntityKind::Program, icon_only);
        self.picture_row(path, label, selected, kind, picture, count)
    }

    /// A menu row led by its `picture`'s icon, else by a small picture of
    /// its place (`lists.md`), with the tooltip of its place or images. It
    /// shows its name too unless it is `icon_only`.
    fn picture_row(
        &mut self,
        path: &Path,
        label: &str,
        selected: bool,
        (kind, icon_only): (EntityKind, bool),
        picture: RowPicture<'_>,
        count: Option<usize>,
    ) -> RowOutcome {
        let items = widgets::list::row_menu_items(kind);
        let theme = self.theme;
        let (ui, mut rest) = self.split();
        let tex = picture
            .icon
            .and_then(|icon| rest.textures.icon(ui.ctx(), icon));
        let place_icon = match tex {
            Some(_) => None,
            None => picture
                .place
                .and_then(|place| widgets::place_tip::PlaceIcon::of(rest.cx, place)),
        };
        // A program without an icon has the glyph beside its name too.
        let stands_in = icon_only || kind == EntityKind::Program;
        let shown = stands_in.then(|| match picture.icon {
            Some(IconView::Rgba(_)) => widgets::icon_grid::fallback_icon(
                ui,
                rest.textures,
                theme,
                tex,
                kind == EntityKind::Program,
            ),
            Some(IconView::Bytes(bytes)) => widgets::icon_grid::shown_icon(
                ui,
                rest.textures,
                theme,
                picture.images.iter(),
                Some(bytes),
                kind == EntityKind::Program,
            ),
            None => widgets::icon_grid::shown_icon(
                ui,
                rest.textures,
                theme,
                picture.images.iter(),
                None,
                kind == EntityKind::Program,
            ),
        });
        let held = shown.map(widgets::icon_grid::ShownLead::of);
        let lead = match (&tex, &place_icon, &held) {
            (Some(_), _, _) if !icon_only => Some(widgets::list::RowLead::Textures(tex.as_slice())),
            (_, Some(icon), _) => Some(widgets::list::RowLead::Painted(Box::new(
                |ui: &egui::Ui, rect: egui::Rect| icon.paint(ui, &mut rest, rect),
            ))),
            (_, _, Some(held)) => Some(held.lead()),
            _ => tex
                .is_some()
                .then_some(widgets::list::RowLead::Textures(tex.as_slice())),
        };
        let count = count.map(|count| widgets::count::CountBubble::new(ui, theme, count));
        let row = if icon_only {
            widgets::list::list_row_icon_only(ui, label, selected, lead, count)
        } else {
            widgets::list::list_row_icon_response(ui, label, selected, lead, count)
        };
        if !widgets::place_tip::picture_tip(ui, &mut rest, &row, picture.place) {
            let of = crate::ImageKind::of(kind);
            let images = picture.images;
            widgets::icon_grid::named_image_tip(
                ui,
                rest.textures,
                rest.theme,
                &row,
                (icon_only, label),
                images,
                of,
            );
        }
        let outcome = widgets::list::with_row_menu(ui, rest.theme, path, &row, &items);
        if let Some(command) = outcome.command {
            rest.intents.push(Intent::Run(path.clone(), command));
        }
        outcome
    }

    /// What a list with no rows says: `empty`, or that nothing
    /// matches a typed `query` (`lists.md`).
    pub fn empty_list(&mut self, query: &str, empty: &str) {
        self.text(&widgets::list::empty_text(query, empty));
    }

    /// The row ↑/↓ moves the selection to in a short list of `len`
    /// rows, one of which holds the focus (`lists.md`).
    pub fn step_row(&mut self, selected: Option<usize>, len: usize) -> Option<usize> {
        widgets::list::stepped(selected, widgets::list::take_arrow(self.ui)?, len)
    }

    /// A long list over cached rows: only the visible window is
    /// laid out, each row scoped by its index segment. `render`
    /// returns the row's outcome, including whether it holds the
    /// keyboard focus and whether it was clicked.
    /// `selected` is the selected row's index, for
    /// scroll-into-view (`lists.md`). Returns the row ↑/↓ moves the
    /// selection to while a row holds focus. Enter opens the
    /// focused row by egui's own activation. Empty space of the
    /// list is the second value (`lists.md`).
    pub fn virtual_rows(
        &mut self,
        total: usize,
        selected: Option<usize>,
        mut render: impl FnMut(&mut ShowCx<'_>, usize) -> RowOutcome,
    ) -> (Option<usize>, bool) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        rest.rows = RowCount::InRow;
        let row_height = ui.spacing().interact_size.y;
        let (step, away) = widgets::list::virtual_list(
            ui,
            total,
            widgets::drawn::Points::measured(row_height),
            selected,
            |ui, index| {
                let outcome = stripe::striped(ui, index, |ui| {
                    render(&mut rest.at(ui, path.child(Segment::Index(index))), index)
                });
                (outcome.focused, outcome.clicked)
            },
        );
        let next = step.and_then(|step| widgets::list::stepped(selected, step, total));
        (next, away)
    }

    /// A long grid of `len` item cells (`lists.md`), each with its
    /// path and what it shows: only the visible rows are laid out.
    /// A menu pick emits `Run(path, command)`; a click or an arrow
    /// key returns the cell to select. Empty space of the grid is
    /// the second value (`lists.md`).
    pub fn item_grid<'p>(
        &mut self,
        len: usize,
        selected: Option<usize>,
        cell: impl Fn(usize) -> (&'p Path, widgets::icon_grid::TargetCell),
    ) -> (Option<usize>, bool) {
        use widgets::icon_grid;
        let kind = EntityKind::Of(sqyre_domain::ProgramEntityKind::Item);
        let (ui, mut rest) = self.split();
        let side = sqyre_theme::Size::GridCell.points();
        let cols = icon_grid::cell_columns(ui);
        let mut did = icon_grid::GridDid::default();
        let (rows, away) = widgets::list::virtual_list(
            ui,
            len.div_ceil(cols),
            widgets::drawn::Points::measured(side),
            selected.map(|index| index / cols),
            |ui, row| {
                let shown = row * cols..((row + 1) * cols).min(len);
                let row = icon_grid::menu_cells(ui, &mut rest, kind, shown, selected, &cell);
                did.picked = did.picked.or(row.picked);
                did.focused |= row.focused;
                (row.focused, row.picked.is_some())
            },
        );
        let section = icon_grid::Section { len, columns: cols };
        (did.next(ui, selected, rows, [section], len), away)
    }

    /// The [`Self::item_grid`] of a few entities of `kind` in a form: as
    /// tall as its cells, it scrolls with what it stands in.
    pub fn cell_grid<'p>(
        &mut self,
        kind: EntityKind,
        len: usize,
        selected: Option<usize>,
        cell: impl Fn(usize) -> (&'p Path, widgets::icon_grid::TargetCell),
    ) -> (Option<usize>, bool) {
        use widgets::icon_grid;
        let (ui, mut rest) = self.split();
        let cols = icon_grid::cell_columns(ui);
        let mut did = icon_grid::GridDid::default();
        let id = away_id(ui, &rest.path);
        let empty = widgets::list::sense_empty(ui, ui.available_rect_before_wrap(), id);
        let top = ui.next_widget_position();
        let width = ui.available_width();
        for start in (0..len).step_by(cols) {
            let shown = start..(start + cols).min(len);
            let row = icon_grid::menu_cells(ui, &mut rest, kind, shown, selected, &cell);
            did.picked = did.picked.or(row.picked);
            did.focused |= row.focused;
        }
        let area = widgets::list::laid_out(ui, top, width);
        let away = empty.clicked_empty(ui, area, did.picked.is_some());
        let section = icon_grid::Section { len, columns: cols };
        let Some(next) = did.next_by_keys(ui, selected, [section], len) else {
            return (None, away);
        };
        // An arrow key may reach one that is scrolled out of sight.
        let side = egui::Vec2::splat(sqyre_theme::Size::GridCell.points());
        let row = (next / cols) as f32 * (side.y + ui.spacing().item_spacing.y);
        let at = egui::Rect::from_min_size(top + egui::vec2(0.0, row), side);
        ui.scroll_to_rect(at, None);
        (Some(next), false)
    }

    /// How many lines [`Self::grouped_rows`] shows of `rows`: those in no
    /// closed group.
    pub fn grouped_lines<Id>(&self, rows: &[widgets::list::GroupedListRow<Id>]) -> usize
    where
        Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
    {
        widgets::tree::shown_lines(&shell_rows(rows, self.theme))
    }

    /// A grouped tree list (`lists.md`: the one tree view, shared
    /// with the action tree): rows in pre-order, groups as
    /// non-selectable dirs whose openness the caller syncs, leaves
    /// as the one list's selectable rows. A leaf's row-menu pick
    /// emits `Run(row path, command)`, as a double click does with
    /// Rename; the outcome reports the selected leaf and the groups
    /// toggled or to be renamed, and what the row shown as a name field
    /// by `rename` did.
    pub fn grouped_rows<Id>(
        &mut self,
        rows: &[widgets::list::GroupedListRow<Id>],
        selected: Option<Id>,
        rename: Option<widgets::list::RowRename<'_, Id>>,
    ) -> widgets::list::GroupedListOutcome<Id>
    where
        Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
    {
        let path = self.path.clone();
        let (ui, rest) = self.split();
        let row_height = ui.spacing().interact_size.y;
        let shell_rows = shell_rows(rows, rest.theme);
        // Rows' stamped program icons, decoded once for the
        // painter (aligned by index with `rows`).
        let icons: Vec<Vec<egui::TextureId>> = rows
            .iter()
            .map(|row| {
                row.icons
                    .iter()
                    .filter_map(|bytes| rest.textures.saved_icon(ui.ctx(), bytes))
                    .collect()
            })
            .collect();
        let clicked = Rc::new(RefCell::new(None));
        let toggled = Rc::new(RefCell::new(Vec::new()));
        let switched = Rc::new(RefCell::new(None));
        let menu_pick = Rc::new(RefCell::new(None));
        let rename_asked = Rc::new(RefCell::new(None));
        let mark_intents = Rc::new(RefCell::new(Vec::new()));
        let mark_clicked = Rc::new(Cell::new(false));
        let focused = Rc::new(Cell::new(false));
        let renamed = Rc::new(Cell::new(None));
        let list_id = ui.make_persistent_id(&path);
        let painter = widgets::list::GroupedRows {
            switched: switched.clone(),
            rows,
            icons: &icons,
            theme: rest.theme,
            selected: selected.as_ref(),
            clicked: clicked.clone(),
            toggled: toggled.clone(),
            menu_pick: menu_pick.clone(),
            rename_asked: rename_asked.clone(),
            mark_intents: mark_intents.clone(),
            mark_clicked: mark_clicked.clone(),
            focused: focused.clone(),
            rename: RefCell::new(rename),
            list_id,
            renamed: renamed.clone(),
        };
        let shell = ui
            .push_id(path.clone(), |ui| {
                widgets::tree::tree_shell(
                    ui,
                    &path,
                    widgets::tree::ShellRows {
                        rows: &shell_rows,
                        selected: selected.as_slice(),
                        follow: None,
                        widths: None,
                    },
                    widgets::tree::ShellConfig {
                        allow_drag_and_drop: false,
                        multi_select: false,
                        space_below: false,
                        keep_selection: true,
                        arrows: false,
                        row_height,
                    },
                    &focused,
                    |index, tree_focused, ui| painter.paint(index, tree_focused, ui),
                )
            })
            .inner;
        rest.intents.extend(mark_intents.borrow_mut().drain(..));
        if let Some((menu_path, command)) = menu_pick.borrow_mut().take() {
            rest.intents.push(Intent::Run(menu_path, command));
        }
        let mark_clicked = mark_clicked.get();
        let mut all_toggled = if mark_clicked {
            Vec::new()
        } else {
            shell.toggled
        };
        if !mark_clicked {
            all_toggled.extend(toggled.borrow_mut().iter().cloned());
        }
        all_toggled.retain(|id| !rows.iter().any(|row| row.stays_open && row.id == *id));
        let clicked_selected = clicked.borrow_mut().take();
        let pressed_switch = switched.borrow_mut().take();
        let rename_asked = rename_asked.borrow_mut().take();
        let selected = if mark_clicked {
            None
        } else {
            clicked_selected.or(shell.selected.into_iter().next())
        };
        widgets::list::GroupedListOutcome {
            selected,
            toggled: all_toggled,
            switched: pressed_switch,
            rename_asked,
            renamed: renamed.get(),
        }
    }

    /// The Update strip of what a draft shows (`fields.md`): a Save
    /// button naming what it saves ("Save action"), enabled only
    /// while `dirty`. Emits `Run(path, Save)`.
    pub fn update_strip(&mut self, path: &Path, what: &str, dirty: bool) {
        self.horizontal(|cx| {
            let save_label = format!("Save {what}");
            // Enter saves (surfaces.md): only while dirty, no
            // surface stands above this one, and no widget here
            // holds the keyboard.
            let covered = surface_above(cx.ui.ctx(), cx.ui.layer_id());
            let enter_saves = dirty && !covered && cx.take_enter();
            if enter_saves
                || cx.save_button(
                    ActionIconSpec::Glyph(glyph::FLOPPY_DISK),
                    &save_label,
                    dirty,
                    "No changes to save",
                )
            {
                cx.intent(Intent::Run(path.clone(), Command::Save));
            }
        });
    }

    /// Take this frame's Enter press for this surface's default
    /// button (surfaces.md): only while no widget in this layer
    /// (or a sublayer) holds the keyboard — a focused field
    /// keeps its Enter, and a focused button activates itself.
    /// Consumed when taken, so the press reaches nothing else.
    pub fn take_enter(&mut self) -> bool {
        take_enter_for_layer(self.ui, self.cx, self.ui.layer_id())
    }

    /// The recorder's prompt (the Prompt surface that takes every
    /// key): `message` and a Stop button. Returns whether Stop was
    /// clicked this frame; Esc ends the recording in the bridges
    /// before it reaches here.
    pub fn recorder_prompt(&mut self, message: &str) -> bool {
        let mut stopped = false;
        self.recorder_dialog(&Path::named("recorder"), |cx| {
            cx.text(message);
            stopped = cx.icon_button(ActionIconSpec::Glyph(glyph::STOP), "Stop recording");
        });
        stopped
    }

    /// The button that leaves without doing what is asked.
    pub fn cancel_button(&mut self) -> bool {
        self.icon_button(ActionIconSpec::Glyph(glyph::X), "Cancel")
    }

    /// A blocking confirm prompt for `path` (the Prompt surface):
    /// `message`, then the confirm button (`icon`, `confirm_label`)
    /// and Cancel. Confirming emits `Intent::Confirm(path)`;
    /// cancelling emits `Intent::Close(path)`. The caller owns
    /// whether the prompt is showing at all — it renders while this
    /// is called. Enter presses the confirm button and Esc Cancel.
    pub fn confirm_prompt(
        &mut self,
        path: &Path,
        message: &str,
        confirm_label: &str,
        icon: ActionIconSpec,
        kind: crate::widgets::ButtonKind,
    ) {
        self.prompt_dialog(path, |cx| {
            cx.confirm_body(path, message, confirm_label, icon, kind);
        });
    }

    /// The prompt that asks before `path` is deleted.
    pub fn delete_prompt(&mut self, path: &Path, message: &str) {
        let icon = ActionIconSpec::Glyph(glyph::TRASH);
        let danger = crate::widgets::ButtonKind::Danger;
        self.confirm_prompt(path, message, "Delete", icon, danger);
    }

    /// What [`Self::confirm_prompt`] shows, for a dialog that is
    /// closed another way.
    pub fn confirm_body(
        &mut self,
        path: &Path,
        message: &str,
        confirm_label: &str,
        icon: ActionIconSpec,
        kind: crate::widgets::ButtonKind,
    ) {
        self.text(message);
        // Enter confirms (surfaces.md) while no widget in
        // the prompt holds the keyboard.
        if self.take_enter() {
            self.intent(Intent::Confirm(path.clone()));
        }
        self.horizontal(|cx| {
            if cx.icon_button_kind(icon, confirm_label, kind, true, "") {
                cx.intent(Intent::Confirm(path.clone()));
            }
            if cx.cancel_button() {
                cx.intent(Intent::Close(path.clone()));
            }
        });
    }

    /// Whether a text field holds the keyboard focus: a shell
    /// shortcut acts only when it does not (surfaces.md).
    pub fn text_focused(&self) -> bool {
        self.ui.ctx().text_edit_focused()
    }

    /// The key presses this frame offered, raw (the caller gates
    /// them: surfaces.md's shortcut rule). Chords match their
    /// event's own modifiers, as the tree's Alt+Arrow does.
    pub fn key_presses(&self) -> KeyPresses {
        let mut presses = KeyPresses::default();
        self.ui.input(|i| {
            for event in &i.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                let command = modifiers.command;
                match key {
                    egui::Key::K if command && !modifiers.shift && !modifiers.alt => {
                        presses.palette = true;
                    }
                    egui::Key::Plus | egui::Key::Equals if command => {
                        presses.zoom = Some(ZoomPress::In);
                    }
                    egui::Key::Minus if command => presses.zoom = Some(ZoomPress::Out),
                    egui::Key::Num0 if command => presses.zoom = Some(ZoomPress::Reset),
                    egui::Key::Z if command && !modifiers.shift => presses.undo = true,
                    egui::Key::Y if command && !modifiers.shift => presses.redo = true,
                    egui::Key::Z if command && modifiers.shift => presses.redo = true,
                    egui::Key::A if command => presses.add_action = true,
                    egui::Key::Delete => presses.delete = true,
                    egui::Key::Escape => presses.escape = true,
                    _ => {}
                }
            }
        });
        presses
    }

    /// What this frame's keys ask of the clipboard: the platform's Copy,
    /// Cut and Paste chords arrive as these, never as key presses.
    pub fn clipboard_press(&self) -> Option<ClipboardPress> {
        self.ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Copy => Some(ClipboardPress::Copy),
                egui::Event::Cut => Some(ClipboardPress::Cut),
                egui::Event::Paste(text) => Some(ClipboardPress::Paste(text.clone())),
                _ => None,
            })
        })
    }

    /// Ask for the clipboard's text, as the Paste chord does: it comes
    /// as a [`ClipboardPress::Paste`] in a later frame.
    pub fn request_paste(&self) {
        self.ui
            .ctx()
            .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }

    /// Whether a row menu, choice list or suggestion list opened
    /// from the page's own panels, not from inside another surface,
    /// shows this frame. Ask after the page has shown.
    pub fn menu_over_page(&self) -> bool {
        crate::surface::menu_over_page(self.ui.ctx())
    }

    /// Copy `text` to the clipboard (a permission row's shell
    /// command). The text is the caller's, already on screen.
    pub fn copy_text(&self, text: &str) {
        self.ui.ctx().copy_text(text.to_string());
    }

    /// A blocking prompt surface at `path` (the Prompt kind)
    /// whose body `contents` paints, buttons included. Opening and
    /// closing are the caller's state; a lone Esc is its Cancel
    /// (surfaces.md) and emits `Intent::Close(path)`.
    pub fn prompt_dialog(&mut self, path: &Path, contents: impl FnOnce(&mut ShowCx<'_>)) {
        self.recorder_dialog(path, |cx| {
            // Esc belongs to a popup open over the prompt, which it closes
            // as it shows.
            let covered = crate::surface::popup_open(cx.ui.ctx());
            contents(cx);
            if !covered && cx.ui.input_mut(take_lone_escape) {
                cx.intent(Intent::Close(path.clone()));
            }
        });
    }

    /// A prompt that leaves Esc alone: a recorder's, where Esc is a
    /// key to record or what ends the recording
    /// (recording-input.md).
    pub fn recorder_dialog(&mut self, path: &Path, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let (ui, mut rest) = self.split();
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::recorder(id)
            .show(ui, |ui| contents(&mut rest.at(ui, path.clone())));
    }

    /// A closable window surface at `path` (the Window kind):
    /// `open` is the caller's view state, written false by egui's
    /// close button. Returns whether it showed this frame.
    pub fn window_surface<V: View>(
        &mut self,
        path: &Path,
        title: &str,
        open: &mut bool,
        view: &mut V,
    ) -> bool {
        let (ui, mut rest) = self.split();
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::window_open(id, title, open).show(ui, |ui| {
            view.show(&mut rest.at(ui, path.clone()));
        })
    }

    /// The command palette (Popup kind, anchored top-centre):
    /// its search field (focused when it appears), the rows the
    /// app derived, and the keys Sqyre decides (surfaces.md: Esc
    /// clears a typed query, then closes). `selected` is the
    /// keyboard selection, adjusted here in place. While the menu of
    /// the orders of `sort` is open, the keys are that menu's.
    pub fn palette(
        &mut self,
        path: &Path,
        (query, sort): (&mut String, &mut dyn sqyre_domain::WireEnum),
        rows: &[PaletteRowView],
        selected: &mut usize,
        open_now: bool,
    ) -> PaletteOutcome {
        // Esc is consumed before the popup sees it, so it can
        // clear the query first and keep the palette open. The
        // popup still shows this frame (forced open): skipping
        // a frame of showing would let it close itself.
        let ctx = self.ui.ctx();
        let id = self.ui.make_persistent_id(path);
        let covered = crate::surface::menu_over(ctx, id);
        // A button the keyboard is on is pressed with Enter.
        let typing = ctx.text_edit_focused() || ctx.memory(|memory| memory.focused().is_none());
        let escape = !covered && ctx.input_mut(|i| take_key(&mut i.events, egui::Key::Escape));
        let mut escape_clear = false;
        if escape {
            if query.is_empty() {
                return PaletteOutcome::EscapeClose;
            }
            query.clear();
            *selected = 0;
            escape_clear = true;
        }
        let mut outcome = PaletteOutcome::Open;
        let keys = !covered && typing;
        if let Some(step) = keys.then(|| widgets::list::take_arrow(self.ui)).flatten() {
            *selected = widgets::list::stepped(Some(*selected), step, rows.len()).unwrap_or(0);
            outcome = PaletteOutcome::Moved;
        } else if keys
            && self
                .ui
                .input_mut(|i| take_key(&mut i.events, egui::Key::Enter))
        {
            if rows.is_empty() {
                return PaletteOutcome::Open;
            }
            return PaletteOutcome::Picked((*selected).min(rows.len() - 1));
        }
        let content = self.ui.ctx().content_rect();
        let width = content.width() * 0.5;
        let top = content.top() + sqyre_theme::Size::EditorMin.points();
        let anchor = egui::Rect::from_min_size(
            egui::pos2(content.center().x - width / 2.0, top),
            egui::vec2(width, 0.0),
        );
        let (ui, mut rest) = self.split();
        let mut picked = None;
        let mut changed = false;
        let shown = crate::surface::Surface::context_menu(
            id,
            egui::PopupAnchor::ParentRect(anchor),
            open_now || escape_clear,
        )
        .show(ui, |ui| {
            let field =
                widgets::list::search_field(ui, rest.theme, "commands", query, Some(sort), None);
            let editor = field.editor;
            if open_now || field.sorted || ui.memory(|memory| memory.focused().is_none()) {
                editor.request_focus();
            }
            changed = editor.changed() || field.cleared || field.sorted;
            if rows.is_empty() {
                rest.at(ui, path.clone()).empty_list(query, "No commands");
            } else {
                picked = widgets::palette::palette_rows(ui, &mut rest, rows, *selected);
            }
        });
        if let Some(index) = picked {
            return PaletteOutcome::Picked(index);
        }
        if escape_clear {
            return PaletteOutcome::EscapeClear;
        }
        if changed {
            return PaletteOutcome::QueryChanged;
        }
        if !shown {
            return PaletteOutcome::Closed;
        }
        outcome
    }

    /// The program form's running-program row
    /// (`data-editor-forms.md`): a pair whose value, the bound name
    /// (the title, else the path, else "(none)") led by the loaded
    /// process icon when `icon` is given, otherwise the window glyph,
    /// opens the window picker as a Popup surface. After it stand the
    /// eraser that clears the binding and the folder glyph shown only
    /// while a process path stands, its tooltip and accessible name
    /// that path, then a problem mark for problems at `row_path`.
    /// While `picker` is given, its Popup hangs from the value: the
    /// search takes focus when it appears, Esc closes it, and a
    /// row click picks that window and closes it. The caller
    /// turns the outcome into intents.
    pub fn running_program_row(
        &mut self,
        row_path: &Path,
        process_path: &str,
        window_title: &str,
        icon: Option<IconView<'_>>,
        picker: Option<&WindowPickerView<'_>>,
    ) -> RunningProgramOutcome {
        let problem = self.field_problem(row_path);
        let path = process_path.trim();
        let title = window_title.trim();
        let name = if path.is_empty() {
            sqyre_domain::EMPTY_NONE.to_string()
        } else if title.is_empty() {
            path.to_string()
        } else {
            title.to_string()
        };
        let (ui, rest) = self.split();
        let tex = icon.and_then(|icon| rest.textures.icon(ui.ctx(), icon));
        let mut outcome = RunningProgramOutcome::default();
        let value = widgets::Value {
            text: &name,
            lead: Some(tex.map_or(
                widgets::icon_grid::ShownIcon::ProgramsGlyph,
                widgets::icon_grid::ShownIcon::Texture,
            )),
            ..widgets::Value::default()
        };
        let contents = |ui: &mut egui::Ui| {
            let room = widgets::elide::room_before(ui, 1 + usize::from(!path.is_empty()));
            let (anchor, cut) =
                widgets::picker_button(ui, "Pick window", &value, false, room..=room);
            outcome.pick_clicked = anchor.clicked();
            let help = "Process and window title that must own focus for this \
                        program's overlay buttons to show.";
            let whole = cut.then(|| format!("{name}\n\n"));
            crate::surface::tip(ui, &anchor, whole.unwrap_or_default() + help);
            // Clear sits next to the picker it empties.
            let has_binding = !path.is_empty() || !title.is_empty();
            if widgets::icon_button_kind(
                ui,
                &ActionIconSpec::Glyph(glyph::ERASER),
                "Clear",
                widgets::ButtonKind::Danger,
                rest.theme,
                has_binding,
                "",
            ) {
                outcome.clear_clicked = true;
            }
            if !path.is_empty() {
                let icon = glyph::FOLDER.into();
                let folder = widgets::icon_response(ui, icon, path);
                if folder.clicked() {
                    outcome.reveal_clicked = true;
                }
            }
            anchor
        };
        let width = ui.available_width();
        let (theme, mark) = (rest.theme, problem.as_ref());
        let anchor = widgets::form_pair_frame(ui, theme, width, mark, rest.intents, |ui| {
            crate::layout::centred_row(ui, contents)
        });
        if let Some(picker) = picker {
            // Esc closes the picker (taken here, before the popup
            // and any other surface sees it),
            // unless its sort menu is open over it.
            let mut open = crate::surface::popup_open(ui.ctx())
                || !ui.input_mut(|i| take_key(&mut i.events, egui::Key::Escape));
            let id = ui.make_persistent_id(row_path);
            crate::surface::Surface::form(id, &anchor, &mut open).show(ui, |ui| {
                outcome.picked = window_options(ui, rest.textures, rest.theme, id, picker);
            });
            outcome.picker_closed = !open;
        }
        outcome
    }

    /// One run-log frame (`image`) with its marks outlined:
    /// fitted, zoomable, expanded to its zoom view when
    /// `expanded`; the hovered or pinned find's rect (`hot`)
    /// strokes on top of its marks in the zoom view
    /// (`action-logs.md`). Returns whether it was clicked.
    pub fn log_image(
        &mut self,
        image: &sqyre_ports::LogImage,
        state: &mut crate::widgets::image_view::ImageViewState,
        expanded: bool,
        marks: &[sqyre_ports::DesktopRect],
        hot: Option<&sqyre_ports::DesktopRect>,
    ) -> bool {
        let (ui, rest) = self.split();
        let available = ui.available_width();
        let picture = if expanded {
            sqyre_theme::Picture::Expanded
        } else {
            sqyre_theme::Picture::Form
        };
        let box_size = picture.size(available).into();
        let (clicked, response) = widgets::image_view::log_image_view(
            ui,
            rest.textures,
            state,
            image,
            widgets::image_view::LogImageMarks { marks, hot },
            box_size,
            rest.theme,
        );
        if response.hovered() && !expanded {
            // Hovering a thumbnail shows it larger in its tooltip,
            // marks drawn (`action-logs.md`) — the shared preview
            // `log_find_row` uses for a find's context.
            crate::surface::Surface::tooltip(&response).show(ui, |ui| {
                widgets::image_view::paint_hover_image(
                    ui,
                    rest.textures,
                    rest.theme,
                    image,
                    marks,
                    &[],
                );
                ui.label(&image.label);
            });
        }
        clicked
    }

    /// One Logs-window find row (`action-logs.md`): a selectable
    /// row that pins on click. Hovering it shows its tooltip: the
    /// find's context image (when it has one) with its `others`
    /// marks and its own `hot` rect stroked on top, and its screen
    /// rect in words. The outcome reports the click (pin) and
    /// the hover (its desktop outline, the caller's to sync).
    pub fn log_find_row(
        &mut self,
        label: &str,
        pinned: bool,
        image: Option<&sqyre_ports::LogImage>,
        others: &[sqyre_ports::DesktopRect],
        hot: Option<&sqyre_ports::DesktopRect>,
        screen_text: &str,
    ) -> LogFindOutcome {
        let (ui, rest) = self.split();
        let response = widgets::list::list_row_response(ui, label, pinned);
        let hovered = crate::layout::pointer_on(&response);
        if hovered {
            crate::surface::Surface::tooltip(&response).show(ui, |ui| {
                if let Some(image) = image {
                    let hot: &[sqyre_ports::DesktopRect] = hot.map_or(&[], std::slice::from_ref);
                    widgets::image_view::paint_hover_image(
                        ui,
                        rest.textures,
                        rest.theme,
                        image,
                        others,
                        hot,
                    );
                }
                ui.label(screen_text);
            });
        }
        LogFindOutcome {
            clicked: response.clicked(),
            hovered,
        }
    }

    /// The action tree over `rows` (app-cached, in pre-order),
    /// scrolled in its own area and keyed by this node's path.
    /// `commands` is what its menus may do to the macro shown; none
    /// while there is no macro. `searched` says that `rows` are only what a
    /// search found: they are all open, and none moves.
    pub fn tree_view(
        &mut self,
        rows: &[widgets::tree::TreeRow],
        searched: bool,
        selected: &[widgets::tree::TreeNode],
        run: &sqyre_ports::HighlightSnapshot,
        commands: Option<&widgets::tree::TreeCommands>,
    ) -> widgets::tree::TreeOutcome {
        // Which rows are open in the whole tree outlasts a search.
        let path = if searched {
            self.child_path(Segment::Field("found"))
        } else {
            self.path.clone()
        };
        let known = self.known_variables();
        let (ui, mut rest) = self.split();
        ui.push_id(path.clone(), |ui| {
            let tree = widgets::tree::TreeShown {
                rows,
                searched,
                selected,
                known: &known,
                run,
                commands,
            };
            widgets::tree_view(ui, &mut rest, &path, tree)
        })
        .inner
    }
}

/// Which way a zoom shortcut goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomPress {
    In,
    Out,
    Reset,
}

/// The key presses one frame offered (see
/// [`ShowCx::key_presses`]): shell chords and the palette's own
/// navigation, raw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyPresses {
    /// Ctrl/Cmd+K: the command palette toggle.
    pub palette: bool,
    /// Ctrl/Cmd+Z.
    pub undo: bool,
    /// Ctrl/Cmd+Shift+Z or Ctrl/Cmd+Y.
    pub redo: bool,
    /// Ctrl/Cmd with + (or =), - or 0.
    pub zoom: Option<ZoomPress>,
    /// Ctrl/Cmd+A: open the Add Action picker.
    pub add_action: bool,
    /// The Delete key, on a selection.
    pub delete: bool,
    pub escape: bool,
}

/// A Copy, Cut or Paste press ([`ShowCx::clipboard_press`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardPress {
    Copy,
    Cut,
    /// With the clipboard's text.
    Paste(String),
}

/// Take one pressed `key` event out of this frame's input, if it
/// is there (the palette consumes its own keys before the popup
/// and the text field see them).
/// Whether a widget in `layer` (or a sublayer of it) held the
/// keyboard focus at this frame's start — the snapshot
/// [`ShowCx::new`] takes, because a focused field surrenders
/// its focus while painting the very Enter press being asked
/// about — so its Enter stays its own (surfaces.md). A focus
/// with no widget record from the last frame owns nothing this
/// frame and does not count. The panels share the background
/// order: a field focused in any panel is in the same surface
/// as a panel-layer caller.
fn focused_in_layer(ctx: &egui::Context, cx: &FrameCx, layer: egui::LayerId) -> bool {
    let Some(focused_layer) = cx.focus_layer_at_frame_start() else {
        return false;
    };
    focused_layer == layer
        || (focused_layer.order == egui::Order::Background
            && layer.order == egui::Order::Background)
        || ctx.memory(|m| m.areas().parent_layer(focused_layer)) == Some(layer)
}

/// Whether a window, prompt or popup stands in its own layer
/// above `base` (surfaces.md), a panel's layer or a surface's: a
/// Save there must not take Enter then. Sublayers belong to their
/// own surface and do not count.
fn surface_above(ctx: &egui::Context, base: egui::LayerId) -> bool {
    ctx.memory(|m| {
        let from = m.layer_ids().position(|layer| layer == base);
        // Layers come back to front.
        m.layer_ids()
            .skip(from.map_or(0, |at| at + 1))
            .any(|layer| {
                matches!(layer.order, egui::Order::Middle | egui::Order::Foreground)
                    && m.areas().visible_last_frame(&layer)
                    && m.areas().parent_layer(layer).is_none()
            })
    })
}

/// Enter meant for `layer`'s default button: no widget in the
/// layer held the keyboard at the frame's start. Consumed when
/// taken.
fn take_enter_for_layer(ui: &mut egui::Ui, cx: &FrameCx, layer: egui::LayerId) -> bool {
    if focused_in_layer(ui.ctx(), cx, layer) {
        return false;
    }
    ui.input_mut(|i| take_key(&mut i.events, egui::Key::Enter))
}

/// Take an Esc pressed on its own: with another key it belongs to a
/// chord (the failsafe), and one held from before is not a press.
fn take_lone_escape(input: &mut egui::InputState) -> bool {
    let lone = input.keys_down.iter().all(|key| *key == egui::Key::Escape)
        && input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if modifiers.is_none()
            )
        });
    lone && take_key(&mut input.events, egui::Key::Escape)
}

/// Put the keyboard in `response` and scroll it into view, when a GoTo
/// asked for the field at `path`.
fn offer_focus(cx: &FrameCx, path: &Path, response: &egui::Response) {
    if cx.cue_matches(path) {
        response.request_focus();
        response.scroll_to_me(None);
        cx.cue_arrived();
    }
}

pub(crate) fn take_key(events: &mut Vec<egui::Event>, key: egui::Key) -> bool {
    if let Some(pos) = events.iter().position(|event| {
        matches!(
            event,
            egui::Event::Key {
                key: pressed,
                pressed: true,
                ..
            } if *pressed == key
        )
    }) {
        events.remove(pos);
        true
    } else {
        false
    }
}

/// One palette row, as the app derived it (lists.md: A–Z, no
/// ranking): its label, its hint, its leading icon.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteRowView {
    pub label: String,
    pub hint: String,
    pub icon: ActionIconSpec,
    /// The saved icon of the item this jump names, or else of the
    /// program it names or reaches into: painted in place of the
    /// glyph icon.
    pub saved_icon: Option<std::sync::Arc<[u8]>>,
    /// The point or search area it jumps to, which its tooltip pictures.
    pub place: Option<crate::PlaceRef>,
    /// Show only the icon; the name is the accessible name and the tooltip.
    pub icon_only: bool,
}

/// What the palette did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteOutcome {
    /// The row at this index into the shown rows was picked.
    Picked(usize),
    /// The search text or the order changed: the app refilters its rows.
    QueryChanged,
    /// Arrow keys moved the keyboard selection.
    Moved,
    /// Esc cleared the typed query; the palette stays open.
    EscapeClear,
    /// Esc on an empty query: the palette closes.
    EscapeClose,
    /// The popup closed itself (a press outside it).
    Closed,
    /// Still open, nothing happened.
    Open,
}

/// What a search row did this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOutcome {
    /// The query or the sort changed (`Edited` already emitted).
    pub changed: bool,
}

/// What a Logs-window find row did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogFindOutcome {
    /// The row was clicked (pin it).
    pub clicked: bool,
    /// The row is hovered (outline it on the desktop).
    pub hovered: bool,
}

/// What a [`ShowCx::menu_row`] shows besides its label: the `icon` it
/// leads with, else a small picture of its `place`, and in its tooltip its
/// `place` pictured, or else its saved `images`.
#[derive(Clone, Copy, Debug, Default)]
pub struct RowPicture<'a> {
    pub icon: Option<IconView<'a>>,
    pub images: &'a [std::sync::Arc<[u8]>],
    pub place: Option<&'a crate::PlaceRef>,
}

/// What a menu row did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowOutcome {
    /// The row itself was clicked.
    pub clicked: bool,
    /// A row-menu command was picked (`Run` already emitted).
    pub command: Option<Command>,
    /// The row holds the keyboard focus (the list's arrow keys,
    /// `lists.md`).
    pub focused: bool,
    /// The pointer is on the row.
    pub hovered: bool,
}

impl RowOutcome {
    pub(crate) fn of(response: &egui::Response, command: Option<Command>) -> Self {
        Self {
            clicked: response.clicked(),
            command,
            focused: response.has_focus(),
            hovered: crate::layout::pointer_on(response),
        }
    }
}

/// One frame of the app: its root value and the context it renders
/// against, in a single borrow (a `root()` beside a `cx()` cannot both
/// be held).
pub struct Frame<'a, R> {
    pub root: R,
    pub cx: &'a FrameCx,
    /// The app's look this frame. The shell installs it (the one
    /// `egui::Style` and font definitions) when it differs from the
    /// installed one, so a settings change lands on the next frame.
    pub theme: Theme,
}

/// The app the shell drives: builds the root value each frame and
/// applies the intents the walk emitted.
pub trait App {
    type Root<'a>: View
    where
        Self: 'a;

    /// Take what arrived from outside the window (keys, the tray, a
    /// finished job). Runs before every frame, and also while the
    /// window is hidden and nothing is drawn.
    fn poll(&mut self) {}
    fn frame(&mut self) -> Frame<'_, Self::Root<'_>>;
    fn apply(&mut self, intents: Vec<Intent>);
    fn jobs(&self) -> &Jobs;
    /// The window has closed for good: finish what must not be lost.
    fn exit(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ref_options_lookup_by_kind() {
        let options = RefOptions::new(vec![(
            EntityKind::Macro,
            vec![RefOption::new("Farm", "Farm")],
        )]);
        let macros = options.for_kind(EntityKind::Macro);
        assert_eq!(macros.len(), 1);
        assert!(
            std::sync::Arc::ptr_eq(&macros, &options.for_kind(EntityKind::Macro)),
            "asking again copies nothing"
        );
        assert!(options.for_kind(EntityKind::Program).is_empty());
    }

    #[test]
    fn program_icons_answer_by_name_key_and_freshen() {
        let mut icons = std::collections::HashMap::new();
        icons.insert(NameKey::of("Game"), std::sync::Arc::from(&b"icon"[..]));
        let mut cx = FrameCx::new(std::sync::Arc::new(parking_lot::Mutex::new(
            crate::problem::Problems::new(),
        )));
        cx.set_library(LibraryCx {
            program_icons: icons,
            ..LibraryCx::default()
        });
        assert_eq!(
            cx.program_icon(&NameKey::of("game")).as_deref(),
            Some(&b"icon"[..]),
            "spelled any case, the same program answers"
        );
        assert!(cx.program_icon(&NameKey::of("Other")).is_none());
        cx.set_program_icon(&NameKey::of("Game"), std::sync::Arc::from(&b"new"[..]));
        assert_eq!(
            cx.program_icon(&NameKey::of("Game")).as_deref(),
            Some(&b"new"[..]),
            "a freshened entry replaces the old bytes"
        );
        cx.set_library(LibraryCx::default());
        assert!(cx.program_icon(&NameKey::of("Game")).is_none());
    }
}
