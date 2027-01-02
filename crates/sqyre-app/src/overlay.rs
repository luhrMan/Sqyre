//! The overlay façade in step with the app:
//! the snapshot rebuilt on commit/settings settle only, synced per
//! frame; clicks ask for the one launch path; drags commit as
//! one undo step; menu picks disable or ask for Settings → Overlay.
//! While screen-click or macro capture is armed the buttons clear
//! and the fan snaps shut for that frame (recording-input.md).

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::{kind, CoordRef, EntityId, EntityName, NameKey, OverlayButton, Program};
use sqyre_executor::Launch;
use sqyre_overlay::{
    HubAction, MacroOverlay, OverlayButtonContextAction, OverlayButtonMove, OverlayClick,
    OverlaySnapshot, ResolvedButton,
};
use sqyre_persist::{Draft, Library, Op};
use sqyre_ports::{DesktopRect, OverlayDetection, SpanCounter, WindowBinding};
use sqyre_ui::Path;

use crate::android::ShellEvents;
use crate::core::Core;
use crate::placement::{area_rect, point_place, ui_scale, PlaceCtx};
use crate::request::Request;
use crate::settings::palette;
use crate::view::data::DataTab;
use crate::view::settings::SettingsSection;
use crate::view::PageKind;

/// What Sqyre shows over the desktop: the overlay buttons with their hub,
/// and the outlines of a place or a find.
pub(crate) struct OverlaySync {
    /// The façade, built once at startup; its one detection counter
    /// serves the buttons and every run.
    buttons: MacroOverlay,
    /// The Android shell's queues of what was done to its buttons.
    shell_events: ShellEvents,
    /// What the façade was last given, but for a capture.
    snapshot: Option<OverlaySnapshot>,
    /// The form's button the snapshot was built from.
    drafted: Option<OverlayButton>,
    /// How many snapshots were built.
    built: u64,
    /// The snapshot is out of date.
    dirty: bool,
    /// Whether the last snapshot let the buttons be moved, and which one
    /// was selected.
    relocating: (bool, Option<EntityId<kind::OverlayButton>>),
    /// Last `buttons_in_detection` pushed onto the detection counter.
    detection_pushed: Option<bool>,
    /// [`MacroOverlay::density`] the snapshot was built for.
    density: f32,
    hub_fan_expanded: bool,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    outlines: sqyre_overlay::recording::RecordingOverlay,
}

/// What the Data Editor has open of the overlay buttons.
pub(crate) struct Editing<'a> {
    /// The Overlay Buttons tab shows.
    pub(crate) tab_shows: bool,
    pub(crate) selected: Option<EntityId<kind::OverlayButton>>,
    pub(crate) draft: Option<&'a OverlayButton>,
}

impl Editing<'_> {
    /// Whether the buttons can be dragged to a new place.
    fn relocates(&self) -> bool {
        self.tab_shows && self.selected.is_some()
    }
}

/// What to mark on the desktop besides the buttons.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) struct Marks {
    /// The places shown in the window.
    pub(crate) places: Vec<DesktopRect>,
    /// The cells picked so far, while picking cells.
    pub(crate) picked: Vec<DesktopRect>,
    /// The Logs window's find.
    pub(crate) find: Option<DesktopRect>,
}

impl OverlaySync {
    /// Built over the same adapters runs use.
    pub(crate) fn new(core: &Core, shell_events: ShellEvents) -> Self {
        let platform = &core.platform;
        let adapters = &platform.adapters;
        let stop = platform.bridges.stop.clone();
        let jobs = platform.jobs.clone();
        let wake = Arc::new(move || jobs.wake());
        let buttons = MacroOverlay::new(sqyre_overlay::OverlayServices {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: adapters.host.clone(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            pointer: platform.bridges.pointer.clone(),
            focuser: adapters.windows.clone(),
            running: shell_events.running_mark(),
            stop_raiser: Arc::new(move || stop.raise()),
            wake: wake.clone(),
            #[cfg(target_os = "android")]
            android: Some(android_services(&shell_events)),
            gate: Some(sqyre_overlay::GateServices {
                capturer: adapters.capturer.clone(),
                search: adapters.templates.clone(),
                catalog: core.library.catalog.clone(),
            }),
        });
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let outlines = {
            use sqyre_overlay::recording::RecordingOverlay;
            // No host values, no native surfaces (the fake set tests run on).
            let build = match adapters.host {
                Some(_) => RecordingOverlay::new,
                None => RecordingOverlay::unhosted,
            };
            build(adapters.session.clone(), adapters.monitors.clone(), wake)
        };
        Self {
            buttons,
            shell_events,
            snapshot: None,
            drafted: None,
            built: 0,
            dirty: true,
            relocating: (false, None),
            detection_pushed: None,
            density: 1.0,
            hub_fan_expanded: false,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            outlines,
        }
    }

    /// Follow a library change.
    pub(crate) fn refresh(&mut self) {
        self.dirty = true;
    }

    /// Follow settled settings: how the buttons look, and
    /// `buttons_in_detection`, which goes onto the one detection counter
    /// and the capturer only when it changes (the counter itself
    /// transitions hide/show exactly once per change).
    pub(crate) fn follow_settings(&mut self, core: &Core) {
        self.dirty = true;
        let want = core.settings.value.overlay.buttons_in_detection;
        if self.detection_pushed != Some(want) {
            self.buttons.detection().set_buttons_in_detection(want);
            let adapters = &core.platform.adapters;
            adapters.capturer.set_buttons_in_detection(want);
            self.detection_pushed = Some(want);
        }
    }

    /// What hides the buttons while a run looks at the screen.
    pub(crate) fn detection(&self) -> Arc<SpanCounter> {
        self.buttons.detection()
    }

    /// Show the buttons as they are now, or none while capturing. The
    /// snapshot is built again only when a commit, a settled settings
    /// change, an editor-tab change or an edit of the button in the form
    /// dirtied it.
    pub(crate) fn sync(&mut self, core: &Core, editing: &Editing<'_>) {
        let relocating = (editing.relocates(), editing.selected);
        if self.relocating != relocating {
            self.relocating = relocating;
            self.dirty = true;
        }
        let density = self.buttons.density();
        if self.density != density {
            self.density = density;
            self.dirty = true;
        }
        if self.drafted.as_ref() != editing.draft {
            self.drafted = editing.draft.cloned();
            self.dirty = true;
        }
        if self.dirty {
            self.snapshot = Some(build_snapshot(core, editing, density));
            self.built += 1;
            self.dirty = false;
            self.buttons.set_gate_catalog(core.library.catalog.clone());
        }
        let bridges = &core.platform.bridges;
        if bridges.screen_click.is_armed() || bridges.recording.is_armed() {
            let settings = &core.settings.value;
            let colors = palette(&settings.ui).parts;
            let overlay = settings.overlay.clone();
            let scale = ui_scale(core) * density;
            self.buttons
                .sync(&OverlaySnapshot::empty(overlay, colors, scale));
            self.hub_fan_expanded = false;
            self.buttons.set_hub_fan(false, true);
        } else if let Some(snapshot) = &self.snapshot {
            self.buttons.sync(snapshot);
        }
    }

    /// Draw `marks`, and what a recording has captured so far, and come
    /// back when one that blinks is to change.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn mark(&mut self, core: &Core, marks: Marks) {
        let bridges = &core.platform.bridges;
        let events = bridges.recording.events();
        let moves = events.iter().filter_map(|event| match event {
            sqyre_bridges::RecordEvent::Move { x, y, .. } => Some((*x, *y)),
            _ => None,
        });
        let points: Vec<(i32, i32)> = moves.collect();
        let left = self.outlines.sync(sqyre_overlay::recording::RecordingSync {
            screen_click: &bridges.screen_click,
            recording: Some(&bridges.recording),
            preview: &marks.places,
            pictured_since: core.cx.take_marker_since(),
            pinned_find: marks.find,
            recorded_points: &points,
            filled: &marks.picked,
            color: crate::settings::mark_color(&core.settings.value.ui),
        });
        if let Some(left) = left {
            core.platform.jobs.wake_after(left);
        }
    }

    /// The program window in front, when the hotkeys or a button follow it.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn window_in_front(&mut self, core: &Core) -> Option<sqyre_ports::WindowInfo> {
        let follow = core.settings.value.runtime.hotkey_tags_while_focused;
        self.buttons.focused_program_window(follow)
    }

    /// Take the clicks since the last frame, and what they ask for.
    pub(crate) fn poll_clicks(&mut self) -> Vec<Request> {
        let clicks = self.buttons.drain_clicks().into_iter();
        clicks.flat_map(|click| self.clicked(click)).collect()
    }

    fn clicked(&mut self, click: OverlayClick) -> Vec<Request> {
        match click {
            OverlayClick::Macro(name) => vec![Request::Launch(name, Launch::Overlay)],
            OverlayClick::HubFace => {
                self.expand_hub_fan(!self.hub_fan_expanded);
                Vec::new()
            }
            OverlayClick::HubDismiss => {
                self.expand_hub_fan(false);
                Vec::new()
            }
            OverlayClick::Satellite(action) => self.satellite(action),
        }
    }

    fn expand_hub_fan(&mut self, expanded: bool) {
        self.hub_fan_expanded = expanded;
        self.buttons.set_hub_fan(expanded, false);
    }

    fn satellite(&mut self, action: HubAction) -> Vec<Request> {
        self.dirty = true;
        let tab = match action {
            HubAction::NewPoint => DataTab::Points,
            HubAction::NewSearchArea => DataTab::SearchAreas,
            HubAction::ScreenCap => DataTab::ScreenCap,
            HubAction::ToggleWindow => return vec![Request::ToggleWindow],
        };
        vec![
            Request::ShowPage(PageKind::Data),
            Request::Select(tab.path()),
        ]
    }

    /// Take the buttons dropped at a new place since the last frame.
    pub(crate) fn poll_moves(&self) -> Vec<OverlayButtonMove> {
        let mut moves = self.buttons.drain_moves();
        moves.extend(self.shell_events.take_overlay_moves());
        moves
    }

    /// Take the picks from the buttons' own menus since the last frame.
    pub(crate) fn poll_menu_picks(&self) -> Vec<OverlayButtonContextAction> {
        let mut picks = self.buttons.drain_context_actions();
        picks.extend(self.shell_events.take_overlay_contexts());
        picks
    }
}

/// Save where the Stop button was dropped.
pub(crate) fn save_stop_place(core: &mut Core, place: sqyre_overlay::run_controls::StopPlace) {
    let overlay = &mut core.settings.value.overlay;
    (overlay.stop_button_x, overlay.stop_button_y) = (place.x, place.y);
    core.settings.save(&core.platform.jobs);
}

/// What the Android button host tells the app through.
#[cfg(target_os = "android")]
fn android_services(events: &ShellEvents) -> sqyre_overlay::AndroidServices {
    let run_events = events.clone();
    let move_events = events.clone();
    let context_events = events.clone();
    let state_events = events.clone();
    let continue_events = events.clone();
    let stop_events = events.clone();
    sqyre_overlay::AndroidServices {
        windows: Arc::new(sqyre_overlay::overlay_windows::OverlayWindows::new()),
        on_tap_run: Arc::new(move |name: &str| run_events.request_overlay_run(name)),
        on_move: Arc::new(move |id: &str, x: i32, y: i32| {
            move_events.request_overlay_move(id, x, y)
        }),
        on_context: Arc::new(move |id: &str, action: &str| {
            context_events.request_overlay_context(id, action)
        }),
        run_state: Arc::new(move || state_events.run_state()),
        on_continue: Arc::new(move || continue_events.request_continue()),
        on_stop_moved: Arc::new(move |place| stop_events.request_stop_place(place)),
    }
}

/// Save where a button was dropped.
pub(crate) fn save_move(core: &mut Core, mv: &OverlayButtonMove) {
    let named = if mv.id == sqyre_overlay::HUB_FACE_ID {
        Some((
            sqyre_domain::GENERAL_PROGRAM,
            sqyre_domain::QUICK_ACCESS_HUB_NAME,
        ))
    } else {
        mv.id.split_once(sqyre_domain::PROGRAM_DELIMITER)
    };
    let library = core.library.handle.library();
    let Some((button, mut draft)) =
        named.and_then(|(program, button)| Some((button, button_draft(library, program, button)?)))
    else {
        return;
    };
    let scale = f64::from(ui_scale(core).max(0.01));
    draft.value.x = f64::from(mv.x) / scale;
    draft.value.y = f64::from(mv.y) / scale;
    let scope = crate::core::macro_scope(library.macros().id(&NameKey::of(button)));
    core.commit(vec![Op::update(draft)], &scope);
}

/// Carry out a pick from a button's own menu, as far as it can be here.
pub(crate) fn menu_picked(core: &mut Core, pick: OverlayButtonContextAction) -> Vec<Request> {
    match pick {
        OverlayButtonContextAction::OpenSettings { .. } => vec![
            Request::ShowPage(PageKind::Settings),
            Request::Select(SettingsSection::Overlay.path()),
        ],
        OverlayButtonContextAction::Disable { button_id } => {
            let library = core.library.handle.library();
            let named = button_id.split_once(sqyre_domain::PROGRAM_DELIMITER);
            let draft = named.and_then(|(program, button)| button_draft(library, program, button));
            if let Some(mut draft) = draft {
                draft.value.enabled = false;
                core.commit(vec![Op::update(draft)], &Path::root());
            }
            Vec::new()
        }
    }
}

/// `program`'s button named `button`, to edit.
fn button_draft(library: &Library, program: &str, button: &str) -> Option<Draft<OverlayButton>> {
    let buttons = &library.program(&NameKey::of(program))?.overlay_buttons;
    let id = buttons.id(&NameKey::of(button))?;
    library.draft(library.target::<kind::OverlayButton>(id)?)
}

/// The app-resolved snapshot: every enabled button with its
/// desktop position, gate rectangle, and program binding, the
/// hub's rested satellites, and the editor preview while the
/// Overlay Buttons tab shows a selected button. The hub has no preview:
/// its own face is drawn from the form.
///
/// `density` makes the buttons larger and moves none: their places are
/// stored without it.
fn build_snapshot(core: &Core, editing: &Editing<'_>, density: f32) -> OverlaySnapshot {
    let library = core.library.handle.library();
    let ctx = PlaceCtx::now(core);
    let ui_scale = ctx.ui_scale;
    let face_scale = ui_scale * density;
    let hub_key = NameKey::of(sqyre_domain::QUICK_ACCESS_HUB_NAME);
    let general_key = NameKey::of(sqyre_domain::GENERAL_PROGRAM);

    let relocate = editing.relocates();
    let selected = editing.selected.filter(|_| relocate);

    let mut buttons = Vec::new();
    let mut hub_button: Option<&OverlayButton> = None;
    for (program_name, program) in library.programs().iter() {
        let is_general = *program_name.key() == general_key;
        for (id, name, button) in program.overlay_buttons.entries() {
            if is_general && *name.key() == hub_key {
                let draft = editing.draft.filter(|_| selected == Some(id));
                hub_button = Some(draft.unwrap_or(button));
            } else if button.enabled {
                buttons.push(resolve_button(
                    library,
                    (program_name, program),
                    name.as_str(),
                    button,
                    &ctx,
                ));
            }
        }
    }

    let preview = selected.and_then(|id| {
        library.programs().iter().find_map(|(name, program)| {
            let (button_name, stored) = program.overlay_buttons.by_id(id)?;
            if *name.key() == general_key && *button_name.key() == hub_key {
                return None;
            }
            Some(Box::new(resolve_button(
                library,
                (name, program),
                button_name.as_str(),
                editing.draft.unwrap_or(stored),
                &ctx,
            )))
        })
    });

    let hub = match hub_button {
        Some(hub) if hub.enabled => {
            let monitor = hub_monitor(&ctx.monitors, hub, ui_scale);
            let scale = sqyre_overlay::HubScale {
                place: ui_scale,
                size: face_scale,
            };
            sqyre_overlay::hub_overlay_buttons(hub, monitor, 1.0, scale, relocate)
        }
        _ => Vec::new(),
    };

    OverlaySnapshot {
        buttons,
        preview,
        hub,
        settings: core.settings.value.overlay.clone(),
        colors: palette(&core.settings.value.ui).parts,
        relocate,
        ui_scale: face_scale,
    }
}

fn resolve_button(
    library: &Library,
    (program_name, program): (&EntityName<kind::Program>, &Program),
    button_name: &str,
    button: &OverlayButton,
    ctx: &PlaceCtx,
) -> ResolvedButton {
    let (x, y) = resolve_xy(library, button, ctx);
    ResolvedButton {
        program: program_name.clone(),
        name: EntityName::new(button_name),
        button: button.clone(),
        x,
        y,
        binding: window_binding(program),
        gate_rect: resolve_gate_rect(library, button, ctx),
    }
}

/// The window `program` is bound to, if any.
pub(crate) fn window_binding(program: &Program) -> Option<WindowBinding> {
    let bound = !program.meta.process_path.trim().is_empty();
    bound.then(|| WindowBinding {
        process_path: program.meta.process_path.clone(),
        window_title: program.meta.window_title.clone(),
    })
}

/// The monitor holding the hub's stored position (physical pixels),
/// else the first; the fallback screen when no monitor is known.
fn hub_monitor(
    monitors: &[sqyre_ports::Monitor],
    hub: &OverlayButton,
    ui_scale: f32,
) -> DesktopRect {
    let scale = f64::from(ui_scale.max(0.01));
    let x = (hub.x * scale).round() as i32;
    let y = (hub.y * scale).round() as i32;
    monitors
        .iter()
        .find(|m| m.rect.contains(x, y))
        .map(|m| m.rect)
        .or_else(|| monitors.first().map(|m| m.rect))
        .unwrap_or(DesktopRect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        })
}

/// Resolve a button's `point` to desktop pixels (the executor's
/// placement, without variables: a variable point falls back to the
/// button's stored position, as today's catalog resolve did).
fn resolve_xy(library: &Library, button: &OverlayButton, ctx: &PlaceCtx) -> (i32, i32) {
    let fallback = (
        (button.x * f64::from(ctx.ui_scale)).round() as i32,
        (button.y * f64::from(ctx.ui_scale)).round() as i32,
    );
    let CoordRef::Entity(target) = &button.point else {
        return fallback;
    };
    point_place(library, target, ctx).unwrap_or(fallback)
}

/// Where `button` is on the desktop.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn placed_button(
    library: &Library,
    button: &OverlayButton,
    ctx: &PlaceCtx,
) -> DesktopRect {
    sqyre_overlay::button_rect(button, resolve_xy(library, button, ctx), ctx.ui_scale)
}

/// The gate's search rectangle: the `show_when_found` search area
/// resolved, or the whole desktop when unset. `None` without a gate.
fn resolve_gate_rect(
    library: &Library,
    button: &OverlayButton,
    ctx: &PlaceCtx,
) -> Option<DesktopRect> {
    let gate = button.show_when_found.as_ref()?;
    match &gate.search_area {
        CoordRef::Entity(target) => area_rect(library, &target.area, ctx),
        CoordRef::Unset => Some(virtual_bounds(&ctx.monitors)),
        CoordRef::Var(_) | CoordRef::Malformed(_) => None,
    }
}

fn virtual_bounds(monitors: &[sqyre_ports::Monitor]) -> DesktopRect {
    let mut iter = monitors.iter();
    let Some(first) = iter.next() else {
        return DesktopRect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
    };
    let (mut x0, mut y0) = (first.rect.x, first.rect.y);
    let (mut x1, mut y1) = (
        first.rect.x.saturating_add(first.rect.w),
        first.rect.y.saturating_add(first.rect.h),
    );
    for m in iter {
        x0 = x0.min(m.rect.x);
        y0 = y0.min(m.rect.y);
        x1 = x1.max(m.rect.x.saturating_add(m.rect.w));
        y1 = y1.max(m.rect.y.saturating_add(m.rect.h));
    }
    DesktopRect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(1),
        h: (y1 - y0).max(1),
    }
}
