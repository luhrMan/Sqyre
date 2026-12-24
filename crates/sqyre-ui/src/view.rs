//! The walk's vocabulary: [`View`], [`ShowCx`], [`ViewCx`], the
//! app-facing [`App`]/[`Frame`] pair, and reference-picker options.
//!
//! A view type's fields say their [`Place`](crate::Place); the walk
//! reads derived data (through `Root`, built by the app) and never
//! computes it. Intents emitted during a frame are applied by the app
//! after the frame.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use sqyre_domain::{kind, CoordRef, EntityKind, MonitorSlot, NameKey};
use sqyre_theme::Theme;

use crate::intent::{Command, Intent, Place};
use crate::jobs::Jobs;
use crate::layout;
use crate::path::{Path, Segment};
use crate::problem::Problem;
use crate::services::{Capability, Services};
use crate::widgets;
use crate::widgets::icon::{glyph, ButtonIcon};
use crate::widgets::list::SortDir;

/// One view in the walk. Derived for view-state types
/// (`#[derive(View)]`), written by hand only where drawing is the
/// content, and provided for saved types by the form walk in
/// `walk.rs` (`ShowCx::form`).
pub trait View {
    fn show(&mut self, cx: &mut ShowCx<'_>);
}

/// What one frame's rendering may ask: which capabilities exist, what
/// problems sit at a path, and which references a picker may offer.
/// How a tag filter tints one Image Search target row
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

/// How one picked Image Search target's form row looks: its tint
/// (`action-tree.md`) and its saved icon (`fields.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetLook {
    pub tint: TargetTint,
    pub saved_icon: Option<std::sync::Arc<[u8]>>,
}

/// Which side panel a `panel_open` question asks about
/// (`shell.md`: the side panels can be closed; whether each is
/// open is saved, nothing else about them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePanel {
    Left,
    Right,
}

impl SidePanel {
    /// Close this panel when it is open, open it when it is closed.
    pub fn toggle(self) -> Intent {
        Intent::Edited(Path::root().child(Segment::Field(match self {
            Self::Left => "left-panel-toggle",
            Self::Right => "right-panel-toggle",
        })))
    }
}

pub trait ViewCx: Send + Sync {
    fn unavailable(&self, capability: Capability) -> Option<&'static str> {
        let _ = capability;
        None
    }

    /// Whether `side`'s panel shows this frame. The default (both
    /// show) is for fixtures; the app answers from saved settings.
    fn panel_open(&self, side: SidePanel) -> bool {
        let _ = side;
        true
    }

    fn problems_at(&self, path: &Path) -> Vec<Problem> {
        let _ = path;
        Vec::new()
    }

    fn ref_options(&self, kind: EntityKind) -> Vec<RefOption> {
        let _ = kind;
        Vec::new()
    }

    /// The selected macro's known variable names, spelled as
    /// declared, for `{variable}` and `@` completion (`fields.md`).
    /// The default (no macro in context) offers none.
    fn variable_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether the main window hides for an armed capture
    /// (`recording-input.md`): while true the shell shows no
    /// panels and keeps polling the app. Default: never.
    fn hidden_for_recording(&self) -> bool {
        false
    }

    /// Whether the main window hides in the system tray (the tray
    /// menu's Hide item): like [`Self::hidden_for_recording`] the
    /// shell unmaps the window and keeps polling the app, so the
    /// tray's Focus can bring it back while hidden. Default: shown.
    fn tray_hidden(&self) -> bool {
        false
    }

    /// The user closed the window: `true` when it stays for the app to
    /// say what happens (hide in the tray, or ask first). Default: the
    /// app ends.
    fn window_closed(&self) -> bool {
        false
    }

    /// Take a pending request to focus the main window (a tray
    /// Focus while shown): `true` once, then cleared. Default: none.
    fn take_focus_request(&self) -> bool {
        false
    }

    /// Take a pending request to close every row menu and choice
    /// list: another surface opened (`surfaces.md`). `true` once,
    /// then cleared. Default: none.
    fn take_close_popups_request(&self) -> bool {
        false
    }

    /// Take text waiting to go to the clipboard: once, then cleared.
    /// Default: none.
    fn take_copied_text(&self) -> Option<String> {
        None
    }

    /// Take a pending request to quit (the tray's Quit): `true`
    /// once, then cleared. The shell closes without showing the
    /// window first. Default: none.
    fn take_quit_request(&self) -> bool {
        false
    }

    /// Snapshot the layer holding keyboard focus at this
    /// frame's start (the root `ShowCx` creation, before
    /// anything paints): a focused field surrenders its focus
    /// while painting the very key press a later widget asks
    /// about, so frame-start is the last moment the focus
    /// still answers truthfully. Default: no snapshot.
    fn snapshot_focus(&self, _ctx: &egui::Context) {}

    /// The layer that held keyboard focus at this frame's
    /// start, if the snapshot has one.
    fn focus_layer_at_frame_start(&self) -> Option<egui::LayerId> {
        None
    }

    /// How the selected Image Search action's picked targets look,
    /// aligned by index with its targets list. Default: plain.
    fn target_looks(&self) -> Vec<TargetLook> {
        Vec::new()
    }

    /// The recorded geometry of the search area `coord` names, when
    /// the app derived it (its cell canvas draws over it).
    fn area_geometry(
        &self,
        coord: &CoordRef<kind::SearchArea>,
    ) -> Option<crate::widgets::coord::AreaGeometry> {
        let _ = coord;
        None
    }

    /// The recorded geometry of the point `coord` names.
    fn point_geometry(
        &self,
        coord: &CoordRef<kind::Point>,
    ) -> Option<crate::widgets::coord::PointGeometry> {
        let _ = coord;
        None
    }

    /// What the app's look at `monitor` came to; `None` until one is
    /// asked for ([`Intent::Look`]).
    fn monitor_look(&self, monitor: MonitorSlot) -> Option<crate::widgets::coord::MonitorLook> {
        let _ = monitor;
        None
    }

    /// The saved process icon of the program `program` names, when
    /// the app derived one: rows and fields naming that program (or
    /// a reference into it) paint it beside the name. Default: no
    /// program has an icon.
    fn program_icon(&self, program: &NameKey) -> Option<std::sync::Arc<[u8]>> {
        let _ = program;
        None
    }
}

/// One pickable reference: its label and its wire text, and the
/// saved icon of the item it names, or else of the program it names
/// or reaches into, when the app stamped one (pickers paint it
/// beside the label).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefOption {
    pub label: String,
    pub wire: String,
    pub saved_icon: Option<std::sync::Arc<[u8]>>,
}

impl RefOption {
    pub fn new(label: impl Into<String>, wire: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            wire: wire.into(),
            saved_icon: None,
        }
    }

    /// This option's saved icon is `icon`.
    pub fn with_saved_icon(mut self, icon: std::sync::Arc<[u8]>) -> Self {
        self.saved_icon = Some(icon);
        self
    }
}

/// A running program's loaded process icon, as the row paints it:
/// the OS icon a listed window carried (raw RGBA), or the saved
/// process icon's PNG bytes. `None` at the row is the window glyph.
#[derive(Clone, Copy, Debug)]
pub enum ProcessIconView<'a> {
    Rgba(&'a sqyre_ports::ProcessIcon),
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
    /// The window's OS icon, when it carried one: painted beside
    /// its label like a program's saved icon beside its name.
    pub icon: Option<sqyre_ports::ProcessIcon>,
}

/// The window picker's content while it shows: the filter query
/// (focused when `fresh`, as every type-to-filter surface is,
/// `surfaces.md`), the already-filtered rows in own order, and
/// the list job's state (loading spinner, or its error).
pub struct WindowPickerView<'a> {
    pub query: &'a mut String,
    pub rows: &'a [WindowPickerRow],
    pub loading: bool,
    pub error: Option<&'a str>,
    pub fresh: bool,
}

/// What the running-program row did this frame
/// (`data-editor-forms.md`): the leading icon asked to open the
/// picker, Clear emptied the binding, the folder asked to reveal
/// the path, or the picker took a pick, closed (Esc or a press
/// outside), or changed its filter query.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunningProgramOutcome {
    pub pick_clicked: bool,
    pub clear_clicked: bool,
    pub reveal_clicked: bool,
    pub picked: Option<usize>,
    pub picker_closed: bool,
    pub query_changed: bool,
}

/// Reference options by kind, precomputed by the app when its source
/// changes (derived data reaches the walk already made).
#[derive(Clone, Debug, Default)]
pub struct RefOptions {
    by_kind: Vec<(EntityKind, Vec<RefOption>)>,
}

impl RefOptions {
    pub fn new(by_kind: Vec<(EntityKind, Vec<RefOption>)>) -> Self {
        Self { by_kind }
    }

    pub fn for_kind(&self, kind: EntityKind) -> &[RefOption] {
        self.by_kind
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(&[], |(_, options)| options)
    }
}

/// The `ViewCx` the shell hands the walk: services capability answers,
/// the session problems, and the app's reference options. Owned
/// `Arc`s, so the app can store it by value and `frame()` can hand
/// out `&dyn ViewCx` into itself; the problems sit behind a mutex the
/// app reports through.
pub struct FrameCx {
    services: std::sync::Arc<Services>,
    problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>,
    options: std::sync::Arc<RefOptions>,
    geometries: std::sync::Arc<crate::widgets::coord::CoordGeometries>,
    /// `(left, right)` panel open state, shared with the app
    /// behind a mutex like the problems: the app saves it in
    /// settings, the walk reads it here.
    panels: std::sync::Arc<parking_lot::Mutex<(bool, bool)>>,
    /// Where the form on show is walked, and the path of what it edits,
    /// which its problems are reported at.
    form_scope: std::sync::Arc<parking_lot::Mutex<Option<(Path, Path)>>>,
    /// The selected macro's known variable spellings, for
    /// completion; the app refreshes it with its derived data.
    variables: std::sync::Arc<parking_lot::Mutex<Vec<String>>>,
    /// Whether the window hides for an armed capture; the app
    /// sets it from its settings and bridge states each batch.
    hidden: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// Whether the window hides in the system tray; the app sets it
    /// from the tray menu's picks, the shell unmaps and remaps.
    tray_hidden: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// Whether closing the window hides it in the tray.
    close_to_tray: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// Whether the app has something to ask before its window closes.
    ask_before_close: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// The window was closed to the tray, for the app to take.
    closed: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// A focus request waiting for the shell to take it.
    focus_request: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// A request to close egui's popups, waiting for the next frame.
    close_popups_request: std::sync::Arc<parking_lot::Mutex<bool>>,
    /// A quit request waiting for the shell to take it.
    quit_request: std::sync::Arc<parking_lot::Mutex<bool>>,
    copied_text: std::sync::Arc<parking_lot::Mutex<Option<String>>>,
    /// The selected Image Search action's picked targets'
    /// looks, aligned by index; the app refreshes it with its
    /// derived data.
    looks: std::sync::Arc<parking_lot::Mutex<Vec<TargetLook>>>,
    /// The app's looks at monitors, for the canvases drawn over them.
    monitor_looks:
        std::sync::Arc<parking_lot::Mutex<Vec<(MonitorSlot, crate::widgets::coord::MonitorLook)>>>,
    /// The layer that held keyboard focus at this frame's
    /// start, snapshotted by the root `ShowCx` (`snapshot_focus`).
    focus_layer: std::sync::Arc<parking_lot::Mutex<Option<egui::LayerId>>>,
    /// Every bound program's saved process icon by name key (the
    /// app's derived data, rebuilt at commit; the selected
    /// program's entry may freshen between commits when its file
    /// derivation runs, like the variables above).
    program_icons: std::sync::Arc<
        parking_lot::Mutex<std::collections::HashMap<NameKey, std::sync::Arc<[u8]>>>,
    >,
}

impl FrameCx {
    pub fn new(
        services: std::sync::Arc<Services>,
        problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>,
        options: std::sync::Arc<RefOptions>,
    ) -> Self {
        Self::with_geometries(
            services,
            problems,
            options,
            std::sync::Arc::new(crate::widgets::coord::CoordGeometries::new()),
        )
    }

    /// As [`FrameCx::new`], with the app's derived coordinate
    /// geometries (rebuilt at commit).
    pub fn with_geometries(
        services: std::sync::Arc<Services>,
        problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>,
        options: std::sync::Arc<RefOptions>,
        geometries: std::sync::Arc<crate::widgets::coord::CoordGeometries>,
    ) -> Self {
        Self::with_geometries_and_program_icons(
            services,
            problems,
            options,
            geometries,
            std::collections::HashMap::new(),
        )
    }

    /// As [`FrameCx::with_geometries`], with the app's derived
    /// saved program icons (rebuilt at commit).
    pub fn with_geometries_and_program_icons(
        services: std::sync::Arc<Services>,
        problems: std::sync::Arc<parking_lot::Mutex<crate::problem::Problems>>,
        options: std::sync::Arc<RefOptions>,
        geometries: std::sync::Arc<crate::widgets::coord::CoordGeometries>,
        program_icons: std::collections::HashMap<NameKey, std::sync::Arc<[u8]>>,
    ) -> Self {
        Self {
            services,
            problems,
            options,
            geometries,
            panels: std::sync::Arc::new(parking_lot::Mutex::new((true, true))),
            form_scope: std::sync::Arc::default(),
            variables: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            hidden: std::sync::Arc::new(parking_lot::Mutex::new(false)),
            tray_hidden: std::sync::Arc::new(parking_lot::Mutex::new(false)),
            close_to_tray: std::sync::Arc::default(),
            ask_before_close: std::sync::Arc::default(),
            closed: std::sync::Arc::default(),
            focus_request: std::sync::Arc::new(parking_lot::Mutex::new(false)),
            close_popups_request: std::sync::Arc::new(parking_lot::Mutex::new(false)),
            quit_request: std::sync::Arc::new(parking_lot::Mutex::new(false)),
            copied_text: std::sync::Arc::default(),
            looks: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            monitor_looks: std::sync::Arc::default(),
            focus_layer: std::sync::Arc::new(parking_lot::Mutex::new(None)),
            program_icons: std::sync::Arc::new(parking_lot::Mutex::new(program_icons)),
        }
    }

    /// Replace every saved program icon (the app's derived data,
    /// rebuilt at commit).
    pub fn set_program_icons(
        &self,
        icons: std::collections::HashMap<NameKey, std::sync::Arc<[u8]>>,
    ) {
        *self.program_icons.lock() = icons;
    }

    /// Set (or freshen) one program's saved icon.
    pub fn set_program_icon(&self, program: &NameKey, icon: std::sync::Arc<[u8]>) {
        self.program_icons.lock().insert(program.clone(), icon);
    }

    /// Set whether the left and right panels show (the app's
    /// saved settings, kept in step on every toggle).
    pub fn set_panels(&self, left: bool, right: bool) {
        *self.panels.lock() = (left, right);
    }

    /// Set the form that edits something with a path of its own: the
    /// form's path and that one. Each field of the form then shows the
    /// problems reported at the same field of what it edits.
    pub fn set_form_scope(&self, scope: Option<(Path, Path)>) {
        *self.form_scope.lock() = scope;
    }

    /// Set the selected macro's known variable spellings (the
    /// app's derived data, rebuilt at commit and selection).
    pub fn set_variable_names(&self, names: Vec<String>) {
        *self.variables.lock() = names;
    }

    /// Set whether the window hides for an armed capture.
    pub fn set_hidden_for_recording(&self, hidden: bool) {
        *self.hidden.lock() = hidden;
    }

    /// Set whether the window hides in the system tray.
    pub fn set_tray_hidden(&self, hidden: bool) {
        *self.tray_hidden.lock() = hidden;
    }

    /// Set whether closing the window hides it in the tray.
    pub fn set_close_to_tray(&self, on: bool) {
        *self.close_to_tray.lock() = on;
    }

    /// Set whether the app has something to ask before its window closes.
    pub fn set_ask_before_close(&self, on: bool) {
        *self.ask_before_close.lock() = on;
    }

    /// Whether the user closed the window, and it stayed for the app to
    /// say what happens, since last asked.
    pub fn take_closed(&self) -> bool {
        std::mem::take(&mut *self.closed.lock())
    }

    /// Ask the shell to focus the main window on its next frame.
    pub fn request_focus(&self) {
        *self.focus_request.lock() = true;
    }

    /// Close every row menu and choice list at the next frame's
    /// start, before anything paints.
    pub fn request_close_popups(&self) {
        *self.close_popups_request.lock() = true;
    }

    /// Put `text` on the clipboard on the next frame.
    pub fn copy_text(&self, text: String) {
        *self.copied_text.lock() = Some(text);
    }

    /// Ask the shell to quit on its next frame, without showing
    /// the window first.
    pub fn request_quit(&self) {
        *self.quit_request.lock() = true;
    }

    /// Set the app's looks at monitors.
    pub fn set_monitor_looks(&self, looks: Vec<(MonitorSlot, crate::widgets::coord::MonitorLook)>) {
        *self.monitor_looks.lock() = looks;
    }

    /// Set the selected Image Search action's picked targets'
    /// looks, aligned by index (the app's derived data).
    pub fn set_target_looks(&self, looks: Vec<TargetLook>) {
        *self.looks.lock() = looks;
    }
}

impl ViewCx for FrameCx {
    fn unavailable(&self, capability: Capability) -> Option<&'static str> {
        self.services.unavailable_reason(capability)
    }

    fn problems_at(&self, path: &Path) -> Vec<Problem> {
        let edited = self.form_scope.lock().as_ref().and_then(|(form, edited)| {
            let field = path.segments().strip_prefix(form.segments())?;
            Some(
                field
                    .iter()
                    .fold(edited.clone(), |at, segment| at.child(*segment)),
            )
        });
        let problems = self.problems.lock();
        problems
            .iter()
            .filter(|p| p.scope == *path || Some(&p.scope) == edited.as_ref())
            .cloned()
            .collect()
    }

    fn ref_options(&self, kind: EntityKind) -> Vec<RefOption> {
        self.options.for_kind(kind).to_vec()
    }

    fn panel_open(&self, side: SidePanel) -> bool {
        let (left, right) = *self.panels.lock();
        match side {
            SidePanel::Left => left,
            SidePanel::Right => right,
        }
    }

    fn variable_names(&self) -> Vec<String> {
        self.variables.lock().clone()
    }

    fn hidden_for_recording(&self) -> bool {
        *self.hidden.lock()
    }

    fn tray_hidden(&self) -> bool {
        *self.tray_hidden.lock()
    }

    fn window_closed(&self) -> bool {
        let stays = *self.close_to_tray.lock() || *self.ask_before_close.lock();
        *self.closed.lock() |= stays;
        stays
    }

    fn take_focus_request(&self) -> bool {
        std::mem::take(&mut *self.focus_request.lock())
    }

    fn take_close_popups_request(&self) -> bool {
        std::mem::take(&mut *self.close_popups_request.lock())
    }

    fn take_copied_text(&self) -> Option<String> {
        self.copied_text.lock().take()
    }

    fn take_quit_request(&self) -> bool {
        std::mem::take(&mut *self.quit_request.lock())
    }

    fn snapshot_focus(&self, ctx: &egui::Context) {
        let layer = ctx.memory(|m| m.focused()).and_then(|focused| {
            ctx.viewport(|v| v.prev_pass.widgets.get(focused).map(|w| w.layer_id))
        });
        *self.focus_layer.lock() = layer;
    }

    fn focus_layer_at_frame_start(&self) -> Option<egui::LayerId> {
        *self.focus_layer.lock()
    }

    fn target_looks(&self) -> Vec<TargetLook> {
        self.looks.lock().clone()
    }

    fn area_geometry(
        &self,
        coord: &CoordRef<kind::SearchArea>,
    ) -> Option<crate::widgets::coord::AreaGeometry> {
        match coord {
            CoordRef::Entity(target) => self
                .geometries
                .area(target.area.program.key(), target.area.name.key())
                .cloned(),
            _ => None,
        }
    }

    fn point_geometry(
        &self,
        coord: &CoordRef<kind::Point>,
    ) -> Option<crate::widgets::coord::PointGeometry> {
        match coord {
            CoordRef::Entity(sqyre_domain::PointTarget::Point(point)) => self
                .geometries
                .point(point.program.key(), point.name.key())
                .copied(),
            _ => None,
        }
    }

    fn monitor_look(&self, monitor: MonitorSlot) -> Option<crate::widgets::coord::MonitorLook> {
        let looks = self.monitor_looks.lock();
        let look = looks.iter().find(|(slot, _)| *slot == monitor);
        look.map(|(_, look)| look.clone())
    }

    fn program_icon(&self, program: &NameKey) -> Option<std::sync::Arc<[u8]>> {
        self.program_icons.lock().get(program).cloned()
    }
}

/// One frame's rendering context: the egui `Ui`, this node's path,
/// the `ViewCx`, the theme, and the intents collected so far.
pub struct ShowCx<'a> {
    ui: &'a mut egui::Ui,
    path: Path,
    cx: &'a dyn ViewCx,
    intents: &'a mut Vec<Intent>,
    theme: &'a Theme,
    place: Place,
    textures: &'a mut crate::widgets::texture::TextureStore,
}

impl<'a> ShowCx<'a> {
    pub(crate) fn new(
        ui: &'a mut egui::Ui,
        path: Path,
        cx: &'a dyn ViewCx,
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
        }
    }

    pub const fn theme(&self) -> &'a Theme {
        self.theme
    }

    /// A context on an existing `Ui` (a panel body or a pushed scope),
    /// sharing this frame's services, theme and intent sink.
    pub(crate) fn new_for_walk(
        ui: &'a mut egui::Ui,
        path: Path,
        cx: &'a dyn ViewCx,
        intents: &'a mut Vec<Intent>,
        theme: &'a Theme,
        place: Place,
        textures: &'a mut crate::widgets::texture::TextureStore,
    ) -> Self {
        Self {
            ui,
            path,
            cx,
            intents,
            theme,
            place,
            textures,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn child_path(&self, segment: Segment) -> Path {
        self.path.child(segment)
    }

    pub const fn place_now(&self) -> Place {
        self.place
    }

    pub(crate) fn ui(&mut self) -> &mut egui::Ui {
        self.ui
    }

    /// The pieces a descendant context needs, so callers can build one
    /// on a child `Ui` without holding a borrow of this context.
    pub(crate) fn parts(
        &mut self,
    ) -> (
        &mut egui::Ui,
        &'a dyn ViewCx,
        &mut Vec<Intent>,
        &'a Theme,
        Place,
        &mut crate::widgets::texture::TextureStore,
    ) {
        (
            &mut *self.ui,
            self.cx,
            &mut *self.intents,
            self.theme,
            self.place,
            &mut *self.textures,
        )
    }

    /// Run `f` on a context wrapping a horizontal row's child `Ui`.
    pub fn horizontal<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, cx, intents, theme, place, textures) = self.parts();
        crate::layout::centred_row(ui, |ui| {
            let mut inner = ShowCx::new_for_walk(ui, path, cx, intents, theme, place, textures);
            f(&mut inner)
        })
    }

    /// [`Self::horizontal`] that wraps onto the next line when the
    /// row is full.
    pub fn horizontal_wrapped<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, cx, intents, theme, place, textures) = self.parts();
        crate::layout::centred_wrapped_row(ui, |ui| {
            let mut inner = ShowCx::new_for_walk(ui, path, cx, intents, theme, place, textures);
            f(&mut inner)
        })
    }

    /// The rest of a row, filled from its right end. Text in it is cut
    /// short to fit.
    pub fn trailing<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, cx, intents, theme, place, textures) = self.parts();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let mut inner = ShowCx::new_for_walk(ui, path, cx, intents, theme, place, textures);
            f(&mut inner)
        })
        .inner
    }

    /// Run `f` on a context wrapping a vertical stack's child `Ui`.
    pub fn vertical<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, cx, intents, theme, place, textures) = self.parts();
        ui.vertical(|ui| {
            let mut inner = ShowCx::new_for_walk(ui, path, cx, intents, theme, place, textures);
            f(&mut inner)
        })
        .inner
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

    /// Whether `capability` is missing, and why (the field then shows
    /// read-only with its reason).
    pub fn unavailable(&self, capability: Capability) -> Option<&'static str> {
        self.cx.unavailable(capability)
    }

    /// Problems reported exactly at `path`.
    pub fn problems_at(&self, path: &Path) -> Vec<Problem> {
        self.cx.problems_at(path)
    }

    /// Reference options of `kind` for a picker.
    pub fn ref_options(&self, kind: EntityKind) -> Vec<RefOption> {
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

    /// Show a child view in the container `place` picks, under its
    /// path segment.
    pub fn place<V: View>(&mut self, place: Place, segment: Segment, view: &mut V) {
        let side = match place {
            Place::Left => Some(SidePanel::Left),
            Place::Right => Some(SidePanel::Right),
            Place::Toolbar | Place::Center | Place::Window => None,
        };
        let was_open = side.is_none_or(|side| self.cx.panel_open(side));
        let mut open = was_open;
        let path = self.path.child(segment);
        let (ui, cx, intents, theme, _current, textures) = self.parts();
        layout::show_place(ui, place, &path, &mut open, |ui| {
            ui.push_id(path.clone(), |ui| {
                let mut child =
                    ShowCx::new_for_walk(ui, path.clone(), cx, intents, theme, place, textures);
                view.show(&mut child);
            });
        });
        if let Some(side) = side.filter(|_| open != was_open) {
            intents.push(side.toggle());
        }
    }

    /// Show a child view in the current container, under its segment.
    pub fn show_child<V: View>(&mut self, segment: Segment, view: &mut V) {
        let path = self.path.child(segment);
        let cx = self.cx;
        let intents = &mut *self.intents;
        let theme = self.theme;
        let place = self.place;
        let textures = &mut *self.textures;
        self.ui.push_id(path.clone(), |ui| {
            let mut child = ShowCx {
                ui,
                path,
                cx,
                intents,
                theme,
                place,
                textures,
            };
            view.show(&mut child);
        });
    }

    /// A plain text label.
    pub fn text(&mut self, text: &str) {
        self.ui.label(text);
    }

    /// Text painted with no accessible node of its own, beside
    /// the button that already names the row (a group header's
    /// caret): the header is heard once, from its button.
    pub fn painted_text(&mut self, text: &str) {
        widgets::painted_text(self.ui, text);
    }

    /// Pop a new problem's tooltip once (I17): when `newest_since`
    /// passes the `seen_since` watermark, show `message` as a forced
    /// tooltip and raise the mark. egui 0.38 popups run an invisible
    /// sizing pass on their first frame, so the pop is shown on the
    /// fresh frame and the one after — visible exactly once.
    pub fn show_problem_once(&mut self, newest_since: u64, seen_since: &mut u64, message: &str) {
        let response = self.ui.label("");
        let pop_id = response.id.with("problem-pop");
        let popping: bool = crate::widgets::coord::temp_state(&response.ctx, pop_id);
        let fresh = newest_since > 0 && newest_since > *seen_since;
        if fresh {
            *seen_since = newest_since;
        }
        if fresh || popping {
            response.show_tooltip_text(message.to_string());
        }
        crate::widgets::coord::set_temp_state(&response.ctx, pop_id, fresh);
    }

    /// The brand loading spinner at icon size, in the theme accent:
    /// busy chrome (a running macro, a loading list). While it
    /// shows it keeps asking for frames at its pace.
    pub fn spinner(&mut self) {
        let accent = crate::shell::to_egui_color(self.theme.palette().accent);
        widgets::spinner::spinner(
            self.ui,
            self.textures,
            widgets::drawn::Points::from(sqyre_theme::Size::Icon),
            accent,
        );
    }

    /// The brand button at the toolbar's left end: the Sqyre
    /// shield, opening the command palette (its accessible name
    /// is the app's). While `running` a macro runs, the shield's
    /// S animates as the trace spinner. `true` when clicked.
    pub fn brand_button(&mut self, running: bool) -> bool {
        widgets::brand_button(self.ui, self.textures, self.theme, running)
    }

    /// The one button (`layout.md`): icon-only, so `label` is
    /// required as its accessible name and hover tip — never
    /// unnamed, and never drawn. `true` when clicked.
    pub fn icon_button(&mut self, icon: ButtonIcon, label: &str) -> bool {
        widgets::icon_button(self.ui, &icon, label)
    }

    /// An icon-only button with its focus outcome (a list's group
    /// header caret reports whether it holds the keyboard,
    /// `lists.md`).
    pub fn icon_button_outcome(&mut self, icon: ButtonIcon, label: &str) -> RowOutcome {
        let response = widgets::icon_only_response(self.ui, &icon, label, true);
        RowOutcome::of(&response, None)
    }

    /// An icon-only button tinted by what it does
    /// ([`ButtonKind`]: red deletes/clears, green adds/creates).
    pub fn icon_button_kind(
        &mut self,
        icon: ButtonIcon,
        label: &str,
        kind: crate::widgets::ButtonKind,
        enabled: bool,
        tip: &str,
    ) -> bool {
        widgets::icon_button_kind(self.ui, &icon, label, kind, self.theme, enabled, tip)
    }

    /// An icon-only toggle tab (a page tab): keeps its frame while
    /// `selected`, and its accessible name says so. `true` when clicked.
    pub fn tab_button(&mut self, icon: ButtonIcon, label: &str, selected: bool) -> bool {
        widgets::tab_button(self.ui, &icon, label, selected)
    }

    /// An icon-only button with an enabled state; `tip` is the
    /// disabled reason, or the label itself when empty.
    pub fn icon_button_enabled(
        &mut self,
        icon: ButtonIcon,
        label: &str,
        enabled: bool,
        tip: &str,
    ) -> bool {
        widgets::icon_button_enabled(self.ui, &icon, label, enabled, tip)
    }

    /// Run, with a halo behind it while it can be pressed and `glow`.
    pub fn run_button(&mut self, enabled: bool, glow: bool, tip: &str) -> bool {
        widgets::run_button(self.ui, self.theme, enabled, glow, tip)
    }

    /// A button that saves: it glows while there is something to save.
    /// `tip` says why it is off, or is empty.
    pub fn save_button(&mut self, icon: ButtonIcon, label: &str, enabled: bool, tip: &str) -> bool {
        widgets::save_button(self.ui, self.theme, &icon, label, enabled, tip)
    }

    /// Let the bar being shown move the window, while the desktop's
    /// title bar is off. Call it before the bar's controls.
    pub fn window_drag_bar(&mut self) {
        crate::window_frame::drag_bar(self.ui, self.theme);
    }

    /// The window's buttons at the row's right end, while the desktop's
    /// title bar is off.
    pub fn window_buttons(&mut self) {
        crate::window_frame::window_buttons(self.ui, self.theme);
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
        icon: ButtonIcon,
        label: &str,
        kind: crate::widgets::ButtonKind,
        open: &mut bool,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        let anchor = widgets::popup_button(ui, &icon, label, kind, theme, *open);
        if anchor.clicked() {
            *open = !*open;
        }
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::form(id, &anchor, open).show(ui, |ui| {
            let path = path.clone();
            contents(&mut ShowCx::new_for_walk(
                ui, path, view_cx, intents, theme, place, textures,
            ));
        });
    }

    /// Horizontal space between button clusters (a toolbar's
    /// groups, `layout.md`): one theme step, never a raw number.
    pub fn space(&mut self, step: sqyre_theme::Space) {
        self.ui.add_space(self.theme.space(step));
    }

    /// Pinned foot space for this panel (`layout.md`): a button
    /// area (view switches, the tree's add/record) that stays
    /// visible while the panel's content scrolls above it. Show
    /// it before the scrolling content; egui's bottom panel
    /// reserves its height first.
    pub fn panel_foot(&mut self, segment: Segment, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let path = self.child_path(segment);
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        layout::foot(ui, &ui.make_persistent_id(path.clone()), |ui| {
            let mut inner =
                ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            contents(&mut inner);
        });
    }

    /// Run `f` inside a vertical scroll area in this node's scope.
    pub fn scroll_vertical<R>(&mut self, f: impl FnOnce(&mut ShowCx<'_>) -> R) -> R {
        let path = self.path.clone();
        let (ui, cx, intents, theme, place, textures) = self.parts();
        widgets::list::scroll_vertical(ui, |ui| {
            let mut inner = ShowCx::new_for_walk(ui, path, cx, intents, theme, place, textures);
            f(&mut inner)
        })
    }

    /// A text field's pair (`layout.md`): the icon of the field
    /// named `label`, a one-line entry bound to `value`, then `rest`,
    /// which draws the pair's `trailing` icon buttons and is told
    /// whether the text changed (callers emit `Edited`) or was
    /// submitted with Enter. `help` joins the name on the icon's
    /// tooltip.
    pub fn text_edit(
        &mut self,
        label: &str,
        help: &str,
        value: &mut String,
        trailing: usize,
        rest: impl FnOnce(&mut ShowCx<'_>, widgets::text_edit::TextEntry),
    ) {
        self.field_pair(label, help, |cx| {
            let reserve = widgets::bare_icon_width(cx.ui) * trailing as f32;
            let entry = widgets::singleline_bounded_frameless_entry(cx.ui, label, value, reserve);
            rest(cx, entry);
        });
    }

    /// A checkbox carrying `label`. Returns whether it was toggled.
    pub fn checkbox(&mut self, label: &str, value: &mut bool) -> bool {
        widgets::checkbox(self.ui, label, value, "")
    }

    /// A tags field led by its icon, named by `label` (`fields.md`).
    /// Returns whether the tags changed (callers emit `Edited`).
    pub fn tags_edit(&mut self, label: &str, tags: &mut Vec<sqyre_domain::TagName>) -> bool {
        crate::walk::tags_edit(self, label, "", None, tags)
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
        widgets::multiline(self.ui, label, value, rows)
    }

    /// The selected macro's known variable names, for
    /// `{variable}` completion in editors (`fields.md`).
    pub fn variable_names(&self) -> Vec<String> {
        self.cx.variable_names()
    }

    /// The selected Image Search action's picked targets'
    /// looks, aligned by index (`action-tree.md`).
    pub fn target_looks(&self) -> Vec<TargetLook> {
        self.cx.target_looks()
    }

    /// A multi-line builder editor with `@` completion
    /// (`fields.md`): while `value` ends in an unfinished `@…`,
    /// its matching known names hang below the editor; picking
    /// one replaces just that token. Returns whether it changed.
    pub fn multiline_at_completion(
        &mut self,
        label: &str,
        value: &mut String,
        rows: usize,
    ) -> bool {
        let known = self.cx.variable_names();
        widgets::multiline_with_at_completion(self.ui, label, value, rows, &known)
    }

    /// A read-only multi-line text display named by `label`.
    pub fn multiline_view(&mut self, label: &str, value: &str, rows: usize) {
        widgets::multiline_view(self.ui, label, value, rows)
    }

    /// Keep in `slot` what the pointer is on `now`, and show another
    /// frame when it moved on, for what the app shows about it.
    pub fn track_hover<T: PartialEq>(&mut self, slot: &mut Option<T>, now: Option<T>) {
        if *slot != now {
            *slot = now;
            self.ui.ctx().request_repaint();
        }
    }

    /// The problem mark (`layout.md`), its tooltip saying why.
    pub fn problem_mark(&mut self, mark: &crate::ProblemMark) {
        widgets::problem_mark::problem_mark(self.ui, self.theme, mark);
    }

    /// A list row with its problem mark, if any, after it: outside
    /// the row's own text and highlight (`lists.md`).
    pub fn marked_row<R>(
        &mut self,
        mark: Option<&crate::ProblemMark>,
        row: impl FnOnce(&mut ShowCx<'_>) -> R,
    ) -> R {
        let path = self.path.clone();
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        widgets::problem_mark::marked_row(ui, theme, mark, |ui| {
            row(&mut ShowCx::new_for_walk(
                ui, path, view_cx, intents, theme, place, textures,
            ))
        })
    }

    /// One selectable list row; `true` when clicked.
    pub fn selectable_row(&mut self, label: &str, selected: bool) -> bool {
        widgets::list::list_row(self.ui, label, selected)
    }

    /// [`Self::selectable_row`] with its focus outcome (a
    /// virtual list's rows report whether they hold the
    /// keyboard, `lists.md`).
    pub fn selectable_row_outcome(&mut self, label: &str, selected: bool) -> RowOutcome {
        let response = widgets::list::list_row_response(self.ui, label, selected);
        RowOutcome::of(&response, None)
    }

    /// [`Self::selectable_row_outcome`] leading with a program's
    /// saved process icon (`lists.md`): the icon is decoded from
    /// `icon`'s bytes beside the label, or the row is the plain
    /// one while `icon` is `None` or does not decode.
    pub fn selectable_row_with_icon_outcome(
        &mut self,
        label: &str,
        selected: bool,
        icon: Option<&[u8]>,
    ) -> RowOutcome {
        let (ui, _cx, _intents, _theme, _place, textures) = self.parts();
        let tex = icon
            .and_then(|bytes| textures.bytes(ui.ctx(), "program-icon", bytes))
            .map(|tex| tex.id());
        let response = widgets::list::list_row_icon_response(ui, label, selected, tex);
        RowOutcome::of(&response, None)
    }

    /// A section's title row (`layout.md`): bold body-size title,
    /// a weak `(n)` count when given, its `help` as a tooltip on
    /// the title, and `actions` at the right end of the row.
    pub fn section_heading(
        &mut self,
        title: &str,
        count: Option<usize>,
        help: &str,
        actions: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let path = self.path.clone();
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        widgets::heading::section_heading(ui, theme, title, count, help, |ui| {
            let mut inner =
                ShowCx::new_for_walk(ui, path, view_cx, intents, theme, place, textures);
            actions(&mut inner);
        });
    }

    /// A group's title inside a section (`layout.md`): bold small.
    pub fn group_heading(&mut self, title: &str) {
        let (ui, _view_cx, _intents, theme, _place, _textures) = self.parts();
        widgets::heading::group_heading(ui, theme, title);
    }

    /// A list's search row (lists.md): filter field, sort toggle
    /// when `sort` is given, expand/collapse all when the list is
    /// grouped (`any_collapsed`: whether any group is closed),
    /// and the list's `New` command button when `new` is given.
    /// Emits `Edited` at the search path when the query or sort
    /// changes and `Run(new)` on `New`. The expand/collapse click
    /// is reported in the outcome for the caller (the group's
    /// owner) to act on, as a group header's toggle is.
    pub fn search_row(
        &mut self,
        list: &str,
        new: Option<Command>,
        query: &mut String,
        sort: Option<&mut SortDir>,
        any_collapsed: Option<bool>,
    ) -> SearchOutcome {
        let outcome = widgets::list::search_row(
            self.ui,
            self.theme,
            list,
            query,
            sort,
            new.is_some(),
            any_collapsed,
        );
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
            expand_clicked: outcome.expand_clicked,
        }
    }

    /// One selectable row with its row menu (the commands its kind
    /// allows there, built by the renderer): a secondary click or
    /// Shift+F10 on the focused row opens it; a pick emits
    /// `Run(path, command)`.
    pub fn menu_row(
        &mut self,
        path: &Path,
        label: &str,
        selected: bool,
        kind: EntityKind,
    ) -> RowOutcome {
        let items = widgets::list::row_menu_items(kind);
        let outcome = widgets::list::menu_row(self.ui, self.theme, path, label, selected, &items);
        if let Some(command) = outcome.command {
            self.intent(Intent::Run(path.clone(), command));
        }
        outcome
    }

    /// [`Self::menu_row`] leading with a program's saved process
    /// icon (`lists.md`): the icon is decoded from `icon`'s bytes
    /// beside the label, or the row is the plain one while `icon`
    /// is `None` or does not decode.
    pub fn menu_row_with_icon(
        &mut self,
        path: &Path,
        label: &str,
        selected: bool,
        kind: EntityKind,
        icon: Option<&[u8]>,
    ) -> RowOutcome {
        let items = widgets::list::row_menu_items(kind);
        let (ui, _cx, intents, theme, _place, textures) = self.parts();
        let tex = icon
            .and_then(|bytes| textures.bytes(ui.ctx(), "program-icon", bytes))
            .map(|tex| tex.id());
        let outcome =
            widgets::list::menu_row_with_icon(ui, theme, path, label, selected, &items, tex);
        if let Some(command) = outcome.command {
            intents.push(Intent::Run(path.clone(), command));
        }
        outcome
    }

    /// A long list over cached rows: only the visible window is
    /// laid out, each row scoped by its index segment. `render`
    /// returns whether its row holds the keyboard focus.
    /// `selected` is the selected row's index, for
    /// scroll-into-view (`lists.md`). Returns the arrow step
    /// (+1/−1) taken while a row held focus, 0 when none: the
    /// caller applies it over its selectable rows, wrapping
    /// and skipping what cannot be selected. Enter opens the
    /// focused row by egui's own activation.
    pub fn virtual_rows(
        &mut self,
        total: usize,
        selected: Option<usize>,
        mut render: impl FnMut(&mut ShowCx<'_>, usize) -> bool,
    ) -> i32 {
        let path = self.path.clone();
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        let row_height = ui.spacing().interact_size.y;
        widgets::list::virtual_list(
            ui,
            total,
            widgets::drawn::Points::measured(row_height),
            selected,
            |ui, index| {
                let mut inner = ShowCx::new_for_walk(
                    ui,
                    path.child(Segment::Index(index)),
                    view_cx,
                    intents,
                    theme,
                    place,
                    textures,
                );
                render(&mut inner, index)
            },
        )
    }

    /// A long grid of `len` item cells (`lists.md`), each with its
    /// path and what it shows: only the visible rows are laid out.
    /// A menu pick emits `Run(path, command)`; a click or an arrow
    /// key returns the cell to select.
    pub fn item_grid<'p>(
        &mut self,
        len: usize,
        selected: Option<usize>,
        cell: impl Fn(usize) -> (&'p Path, widgets::icon_grid::TargetCell),
    ) -> Option<usize> {
        use widgets::icon_grid;
        let items =
            widgets::list::row_menu_items(EntityKind::Of(sqyre_domain::ProgramEntityKind::Item));
        let (ui, _cx, intents, theme, _place, textures) = self.parts();
        let side = sqyre_theme::Size::GridCell.points();
        let scroll = &ui.spacing().scroll;
        let width = ui.available_width() - scroll.bar_width - scroll.bar_inner_margin;
        let cols = icon_grid::columns(width, side, ui.spacing().item_spacing.x);
        let mut picked = None;
        let mut focused = false;
        let rows = widgets::list::virtual_list(
            ui,
            len.div_ceil(cols),
            widgets::drawn::Points::measured(side),
            selected.map(|index| index / cols),
            |ui, row| {
                let mut row_focused = false;
                crate::layout::centred_row(ui, |ui| {
                    for index in row * cols..((row + 1) * cols).min(len) {
                        let (path, cell) = cell(index);
                        let (_, rect) = ui.allocate_space(egui::Vec2::splat(side));
                        let response = ui.interact(
                            rect,
                            ui.make_persistent_id((path, "cell")),
                            egui::Sense::click(),
                        );
                        let is_selected = selected == Some(index);
                        icon_grid::paint_cell(ui, textures, theme, &response, &cell, is_selected);
                        icon_grid::cell_tip(ui, textures, &response, &cell);
                        let outcome =
                            widgets::list::with_row_menu(ui, theme, path, &response, &items);
                        if outcome.clicked {
                            picked = Some(index);
                        }
                        if let Some(command) = outcome.command {
                            intents.push(Intent::Run(path.clone(), command));
                        }
                        row_focused |= outcome.focused;
                    }
                });
                focused |= row_focused;
                row_focused
            },
        );
        if picked.is_some() || !focused {
            return picked;
        }
        let pressed = |key| ui.input_mut(|i| take_key(&mut i.events, key));
        let step =
            i32::from(pressed(egui::Key::ArrowRight)) - i32::from(pressed(egui::Key::ArrowLeft));
        match (selected, rows, step) {
            (_, 0, 0) => None,
            (None, _, _) => Some(0),
            (Some(current), 0, step) => Some(icon_grid::cell_step(current, len, step)),
            (Some(current), rows, _) => Some(icon_grid::row_step(current, len, cols, rows)),
        }
    }

    /// A grouped tree list (`lists.md`: the one tree view, shared
    /// with the action tree): rows in pre-order, groups as
    /// non-selectable dirs whose openness the caller syncs, leaves
    /// as the one list's selectable rows. A leaf's row-menu pick
    /// emits `Run(row path, command)`; the outcome reports the
    /// selected leaf and the groups toggled this frame.
    pub fn grouped_rows<Id>(
        &mut self,
        rows: &[widgets::list::GroupedListRow<Id>],
        selected: Option<Id>,
    ) -> widgets::list::GroupedListOutcome<Id>
    where
        Id: Clone + std::fmt::Debug + std::hash::Hash + Eq + Send + Sync + 'static,
    {
        let path = self.path.clone();
        let (ui, _cx, _intents, theme, _place, textures) = self.parts();
        let row_height = ui.spacing().interact_size.y;
        let shell_rows: Vec<widgets::tree::ShellRow<Id>> = rows
            .iter()
            .map(|row| widgets::tree::ShellRow {
                id: row.id.clone(),
                depth: row.depth,
                is_dir: row.group,
                selectable: !row.group,
                open: row.group.then_some(row.open),
                hidden: false,
                guide: theme.palette().accent,
            })
            .collect();
        // Rows' stamped program icons, decoded once for the
        // painter (aligned by index with `rows`).
        let icons: Vec<Vec<egui::TextureId>> = rows
            .iter()
            .map(|row| {
                row.icons
                    .iter()
                    .filter_map(|bytes| textures.bytes(ui.ctx(), "program-icon", bytes))
                    .map(|tex| tex.id())
                    .collect()
            })
            .collect();
        let clicked = Rc::new(RefCell::new(None));
        let toggled = Rc::new(RefCell::new(Vec::new()));
        let switched = Rc::new(RefCell::new(None));
        let menu_pick = Rc::new(RefCell::new(None));
        let focused = Rc::new(Cell::new(false));
        let painter = widgets::list::GroupedRows {
            switched: switched.clone(),
            rows,
            icons: &icons,
            theme,
            selected: selected.as_ref(),
            clicked: clicked.clone(),
            toggled: toggled.clone(),
            menu_pick: menu_pick.clone(),
            focused: focused.clone(),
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
                    },
                    widgets::tree::ShellConfig {
                        allow_drag_and_drop: false,
                        multi_select: false,
                        row_height,
                    },
                    &focused,
                    |index, tree_focused, ui| painter.paint(index, tree_focused, ui),
                )
            })
            .inner;
        if let Some((menu_path, command)) = menu_pick.borrow_mut().take() {
            self.intent(Intent::Run(menu_path, command));
        }
        let mut all_toggled = shell.toggled;
        all_toggled.extend(toggled.borrow_mut().iter().cloned());
        let clicked_selected = clicked.borrow_mut().take();
        let pressed_switch = switched.borrow_mut().take();
        widgets::list::GroupedListOutcome {
            selected: clicked_selected.or(shell.selected.into_iter().next()),
            toggled: all_toggled,
            switched: pressed_switch,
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
                    ButtonIcon::Glyph(glyph::FLOPPY_DISK),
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
            stopped = cx.icon_button(ButtonIcon::Glyph(glyph::STOP), "Stop recording");
        });
        stopped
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
        icon: ButtonIcon,
        kind: crate::widgets::ButtonKind,
    ) {
        self.prompt_dialog(path, |cx| {
            cx.confirm_body(path, message, confirm_label, icon, kind);
        });
    }

    /// What [`Self::confirm_prompt`] shows, for a dialog that is
    /// closed another way.
    pub fn confirm_body(
        &mut self,
        path: &Path,
        message: &str,
        confirm_label: &str,
        icon: ButtonIcon,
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
            if cx.icon_button(ButtonIcon::Glyph(glyph::X), "Cancel") {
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
                    egui::Key::ArrowUp => presses.up = true,
                    egui::Key::ArrowDown => presses.down = true,
                    egui::Key::Enter => presses.enter = true,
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
            contents(cx);
            if cx.ui.input_mut(take_lone_escape) {
                cx.intent(Intent::Close(path.clone()));
            }
        });
    }

    /// A prompt that leaves Esc alone: a recorder's, where Esc is a
    /// key to record or what ends the recording
    /// (recording-input.md).
    pub fn recorder_dialog(&mut self, path: &Path, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::recorder(id).show(ui, |ui| {
            let mut cx =
                ShowCx::new_for_walk(ui, path.clone(), view_cx, intents, theme, place, textures);
            contents(&mut cx);
        });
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
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        let id = ui.make_persistent_id(path);
        crate::surface::Surface::window_open(id, title, open).show(ui, |ui| {
            let mut cx =
                ShowCx::new_for_walk(ui, path.clone(), view_cx, intents, theme, place, textures);
            view.show(&mut cx);
        })
    }

    /// The command palette (Popup kind, anchored top-centre):
    /// its search field (focused when it appears), the rows the
    /// app derived, and the keys Sqyre decides (surfaces.md: Esc
    /// clears a typed query, then closes). `selected` is the
    /// keyboard selection, adjusted here in place.
    pub fn palette(
        &mut self,
        path: &Path,
        query: &mut String,
        rows: &[PaletteRowView],
        selected: &mut usize,
        open_now: bool,
    ) -> PaletteOutcome {
        // Esc is consumed before the popup sees it, so it can
        // clear the query first and keep the palette open. The
        // popup still shows this frame (forced open): skipping
        // a frame of showing would let it close itself.
        let escape = self
            .ui
            .input_mut(|i| take_key(&mut i.events, egui::Key::Escape));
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
        let (step, enter) = self.ui.input_mut(|i| {
            if take_key(&mut i.events, egui::Key::ArrowUp) {
                (Some(-1i32), false)
            } else if take_key(&mut i.events, egui::Key::ArrowDown) {
                (Some(1i32), false)
            } else {
                (None, take_key(&mut i.events, egui::Key::Enter))
            }
        });
        if let Some(step) = step {
            if rows.is_empty() {
                *selected = 0;
            } else {
                // ↑/↓ wrap (lists.md), as every list's keys do.
                *selected = (*selected as i32 + step).rem_euclid(rows.len() as i32) as usize;
            }
            outcome = PaletteOutcome::Moved;
        } else if enter {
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
        let (ui, view_cx, intents, theme, place, textures) = self.parts();
        let id = ui.make_persistent_id(path);
        let mut picked = None;
        let mut changed = false;
        let shown = crate::surface::Surface::context_menu(
            id,
            egui::PopupAnchor::ParentRect(anchor),
            open_now || escape_clear,
        )
        .show(ui, |ui| {
            let mut cx =
                ShowCx::new_for_walk(ui, path.clone(), view_cx, intents, theme, place, textures);
            let (response, cleared) =
                widgets::list::search_field(cx.ui(), theme, "Search commands", query);
            if open_now {
                response.request_focus();
            }
            changed = response.changed() || cleared;
            if rows.is_empty() {
                if query.trim().is_empty() {
                    cx.text("No commands");
                } else {
                    cx.text(&format!("No match for \"{}\"", query.trim()));
                }
            } else {
                picked = widgets::palette::palette_rows(ui, rows, *selected, textures);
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
    /// (`data-editor-forms.md`): one leading icon — the loaded
    /// process icon when `icon` is given, otherwise the window
    /// glyph — whose click opens the window picker as a Popup
    /// surface from the row; beside it the eraser that clears the
    /// binding, the bound name (the title, else the path, else
    /// "(none)"), a problem mark for problems at `row_path`, and
    /// the folder glyph shown only while a process path stands,
    /// its tooltip and accessible name that path. While `picker`
    /// is given, its Popup hangs from the leading icon: the
    /// search takes focus when it appears, Esc closes it, and a
    /// row click picks that window and closes it. The caller
    /// turns the outcome into intents.
    pub fn running_program_row(
        &mut self,
        row_path: &Path,
        process_path: &str,
        window_title: &str,
        icon: Option<ProcessIconView<'_>>,
        picker: Option<&mut WindowPickerView<'_>>,
    ) -> RunningProgramOutcome {
        let problem = crate::ProblemMark::of(&self.cx.problems_at(row_path));
        let pick_reason = self.cx.unavailable(Capability::WindowFocus);
        let reveal_reason = self.cx.unavailable(Capability::FolderReveal);
        let path = process_path.trim();
        let title = window_title.trim();
        let name = if path.is_empty() {
            sqyre_domain::EMPTY_NONE.to_string()
        } else if title.is_empty() {
            path.to_string()
        } else {
            title.to_string()
        };
        let (ui, _view_cx, _intents, theme, _place, textures) = self.parts();
        let tex = match icon {
            Some(ProcessIconView::Rgba(icon)) => textures.rgba(
                ui.ctx(),
                "process-icon",
                icon.width,
                icon.height,
                &icon.rgba,
            ),
            Some(ProcessIconView::Bytes(bytes)) => textures.bytes(ui.ctx(), "process-icon", bytes),
            None => None,
        };
        let accent = crate::shell::to_egui_color(theme.palette().accent);
        let mut outcome = RunningProgramOutcome::default();
        let anchor = crate::layout::centred_row(ui, |ui| {
            let enabled = pick_reason.is_none();
            let anchor = match tex {
                Some(tex) => widgets::icon_image_response(ui, tex.id(), "Pick window", enabled),
                None => widgets::icon_only_response(
                    ui,
                    &ButtonIcon::Glyph(glyph::APP_WINDOW),
                    "Pick window",
                    enabled,
                ),
            };
            if !enabled {
                if let Some(reason) = pick_reason {
                    crate::surface::Surface::tooltip_disabled(&anchor).show(ui, |ui| {
                        ui.label(reason);
                    });
                }
            }
            if anchor.clicked() {
                outcome.pick_clicked = true;
            }
            // Clear sits next to the picker it empties.
            let has_binding = !path.is_empty() || !title.is_empty();
            if widgets::icon_button_kind(
                ui,
                &ButtonIcon::Glyph(glyph::ERASER),
                "Clear",
                widgets::ButtonKind::Danger,
                theme,
                has_binding,
                "",
            ) {
                outcome.clear_clicked = true;
            }
            let name_response = ui.monospace(&name);
            crate::surface::Surface::tooltip(&name_response).show(ui, |ui| {
                ui.label(
                    "Process and window title that must own focus for this \
                         program's overlay buttons to show.",
                );
            });
            if let Some(problem) = &problem {
                widgets::problem_mark::problem_mark(ui, theme, problem);
            }
            if !path.is_empty() {
                let enabled = reveal_reason.is_none();
                let folder = widgets::icon_only_response(
                    ui,
                    &ButtonIcon::Glyph(glyph::FOLDER),
                    path,
                    enabled,
                );
                if !enabled {
                    if let Some(reason) = reveal_reason {
                        crate::surface::Surface::tooltip_disabled(&folder).show(ui, |ui| {
                            ui.label(reason);
                        });
                    }
                }
                if folder.clicked() {
                    outcome.reveal_clicked = true;
                }
            }
            anchor
        });
        if let Some(picker) = picker {
            // Esc closes the picker (taken here, before the popup
            // and any other surface sees it).
            if ui.input_mut(|i| take_key(&mut i.events, egui::Key::Escape)) {
                outcome.picker_closed = true;
            } else {
                let id = ui.make_persistent_id(row_path);
                let mut picked = None;
                let mut query_changed = false;
                let shown = crate::surface::Surface::context_menu(
                    id,
                    egui::PopupAnchor::ParentRect(anchor.rect),
                    true,
                )
                .show(ui, |ui| {
                    let (response, cleared) =
                        widgets::list::search_field(ui, theme, "Search windows", picker.query);
                    if picker.fresh {
                        response.request_focus();
                    }
                    query_changed = response.changed() || cleared;
                    if picker.loading {
                        crate::layout::centred_row(ui, |ui| {
                            widgets::spinner::spinner(
                                ui,
                                textures,
                                widgets::drawn::Points::from(sqyre_theme::Size::Icon),
                                accent,
                            );
                            ui.label("Loading windows…");
                        });
                    }
                    if let Some(error) = picker.error {
                        ui.label(error);
                    }
                    if picker.rows.is_empty() && !picker.loading && picker.error.is_none() {
                        if picker.query.trim().is_empty() {
                            ui.label("No windows yet");
                        } else {
                            ui.label(format!("No match for \"{}\"", picker.query.trim()));
                        }
                    }
                    for row in picker.rows {
                        let tex = row
                            .icon
                            .as_ref()
                            .and_then(|icon| {
                                textures.rgba(
                                    ui.ctx(),
                                    "process-icon",
                                    icon.width,
                                    icon.height,
                                    &icon.rgba,
                                )
                            })
                            .map(|tex| tex.id());
                        let response =
                            widgets::list::list_row_icon_response(ui, &row.label, row.current, tex);
                        if response.clicked() {
                            picked = Some(row.window);
                            crate::surface::close_popups(ui.ctx());
                        }
                    }
                });
                if let Some(window) = picked {
                    outcome.picked = Some(window);
                }
                if query_changed {
                    outcome.query_changed = true;
                }
                if !shown {
                    outcome.picker_closed = true;
                }
            }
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
        let (ui, _view_cx, _intents, theme, _place, textures) = self.parts();
        let available = ui.available_width();
        let box_size = if expanded {
            egui::vec2(available, (available * 1.5).clamp(240.0, 480.0))
        } else {
            egui::vec2(available, (available * 0.75).clamp(80.0, 240.0))
        };
        let (clicked, response) = widgets::image_view::log_image_view(
            ui,
            textures,
            state,
            image,
            widgets::image_view::LogImageMarks { marks, hot },
            box_size,
            theme,
        );
        if response.hovered() && !expanded {
            // Hovering a thumbnail shows it larger in its tooltip,
            // marks drawn (`action-logs.md`) — the shared preview
            // `log_find_row` uses for a find's context.
            crate::surface::Surface::tooltip(&response).show(ui, |ui| {
                widgets::image_view::paint_hover_image(ui, textures, theme, image, marks, &[]);
                ui.label(&image.label);
            });
        }
        clicked
    }

    /// One Logs-window find row (`action-logs.md`): a selectable
    /// row that pins on click. Hovering it shows its tooltip: the
    /// find's context image (when it has one) with its `rest`
    /// marks and its own `hot` rect stroked on top, and its screen
    /// rect in words. The outcome reports the click (pin) and
    /// the hover (its desktop outline, the caller's to sync).
    pub fn log_find_row(
        &mut self,
        label: &str,
        pinned: bool,
        image: Option<&sqyre_ports::LogImage>,
        rest: &[sqyre_ports::DesktopRect],
        hot: Option<&sqyre_ports::DesktopRect>,
        screen_text: &str,
    ) -> LogFindOutcome {
        let (ui, _view_cx, _intents, theme, _place, textures) = self.parts();
        let response = widgets::list::list_row_response(ui, label, pinned);
        let hovered = response.hovered();
        if hovered {
            crate::surface::Surface::tooltip(&response).show(ui, |ui| {
                if let Some(image) = image {
                    let hot: &[sqyre_ports::DesktopRect] = hot.map_or(&[], std::slice::from_ref);
                    widgets::image_view::paint_hover_image(ui, textures, theme, image, rest, hot);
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
    pub fn tree_view(
        &mut self,
        rows: &[widgets::tree::TreeRow],
        selected: &[sqyre_domain::EntityId<sqyre_domain::kind::Action>],
        run: &sqyre_ports::HighlightSnapshot,
    ) -> widgets::tree::TreeOutcome {
        let path = self.path.clone();
        // The selected macro's known variables, for pill chips
        // (`fields.md`): derived by the app, read here.
        let known = sqyre_domain::known_variable_set(
            self.variable_names()
                .into_iter()
                .map(sqyre_domain::EntityName::<sqyre_domain::kind::Variable>::new),
        );
        let (ui, _cx, _intents, theme, _place, textures) = self.parts();
        ui.push_id(path.clone(), |ui| {
            let tree = widgets::tree::TreeShown {
                rows,
                selected,
                known: &known,
                run,
            };
            widgets::tree_view(ui, textures, theme, &path, tree)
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
    pub up: bool,
    pub down: bool,
    pub enter: bool,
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
fn focused_in_layer(ctx: &egui::Context, cx: &dyn ViewCx, layer: egui::LayerId) -> bool {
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
fn take_enter_for_layer(ui: &mut egui::Ui, cx: &dyn ViewCx, layer: egui::LayerId) -> bool {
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteRowView {
    pub label: String,
    pub hint: String,
    pub icon: ButtonIcon,
    /// The saved icon of the item this jump names, or else of the
    /// program it names or reaches into: painted in place of the
    /// glyph icon.
    pub saved_icon: Option<std::sync::Arc<[u8]>>,
}

/// What the palette did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteOutcome {
    /// The row at this index into the shown rows was picked.
    Picked(usize),
    /// The search text changed: the app refilters its rows.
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
    /// The expand/collapse-all button was clicked: the caller,
    /// which owns the groups, flips them and reports the edit.
    pub expand_clicked: bool,
}

/// What a Logs-window find row did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogFindOutcome {
    /// The row was clicked (pin it).
    pub clicked: bool,
    /// The row is hovered (outline it on the desktop).
    pub hovered: bool,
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
            hovered: response.hovered(),
        }
    }
}

/// One frame of the app: its root value and the context it renders
/// against, in a single borrow (a `root()` beside a `cx()` cannot both
/// be held).
pub struct Frame<'a, R> {
    pub root: R,
    pub cx: &'a dyn ViewCx,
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
        assert_eq!(options.for_kind(EntityKind::Macro).len(), 1);
        assert!(options.for_kind(EntityKind::Program).is_empty());
    }

    #[test]
    fn program_icons_answer_by_name_key_and_freshen() {
        let mut icons = std::collections::HashMap::new();
        icons.insert(NameKey::of("Game"), std::sync::Arc::from(&b"icon"[..]));
        let cx = FrameCx::with_geometries_and_program_icons(
            std::sync::Arc::new(crate::Services::unavailable()),
            std::sync::Arc::new(parking_lot::Mutex::new(crate::problem::Problems::new())),
            std::sync::Arc::new(RefOptions::default()),
            std::sync::Arc::new(crate::widgets::coord::CoordGeometries::new()),
            icons,
        );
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
        cx.set_program_icons(std::collections::HashMap::new());
        assert!(cx.program_icon(&NameKey::of("Game")).is_none());
    }
}
