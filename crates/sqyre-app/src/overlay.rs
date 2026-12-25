//! Wiring the overlay façade into the app:
//! the snapshot rebuilt on commit/settings settle only, synced per
//! frame; clicks launch through the one launch path; drags commit as
//! one undo step; context picks disable or open Settings → Overlay.
//! While screen-click or macro capture is armed the buttons clear
//! and the fan snaps shut for that frame (recording-input.md).

use super::{DataSelection, DataTab, PageKind, SettingsSection, SqyreApp};

use crate::data::draft::DataDraft;
use sqyre_domain::{
    cell_containing, kind, CoordRef, Coordinates, EntityName, EntityRef, MonitorSlot, NameKey,
    OverlayButton, Point, PointTarget, Program, Resolution, ScalarValue, SearchArea,
};
use sqyre_executor::Launch;
use sqyre_overlay::{HubAction, OverlayClick, OverlaySnapshot, ResolvedButton};
use sqyre_persist::{Library, Op};
use sqyre_ports::{DesktopRect, OverlayDetection, WindowBinding};
use sqyre_ui::Path;

/// Live placement facts a snapshot rebuild resolves against.
pub(crate) struct PlaceCtx {
    monitors: Vec<sqyre_ports::Monitor>,
    primary: Option<Resolution>,
    pub(crate) live_scale: f64,
    ui_scale: f32,
}

/// A search area's edges: left, top, right, bottom in desktop pixels.
pub(crate) type Edges = (i32, i32, i32, i32);

impl SqyreApp {
    /// Per-frame overlay step: rebuild the snapshot only when a
    /// commit, a settled settings change, or an editor-tab change
    /// dirtied it; sync it (or nothing, while capturing); drain the
    /// host queues into launches, commits, and navigation.
    pub fn sync_overlay_frame(&mut self) {
        let relocate_key = (
            self.page == PageKind::Data
                && self.data_tab == DataTab::OverlayButtons
                && matches!(self.selected_data, Some(DataSelection::OverlayButton(_))),
            match self.selected_data {
                Some(DataSelection::OverlayButton(id)) => Some(id),
                _ => None,
            },
        );
        if self.overlay_relocate_key != relocate_key {
            self.overlay_relocate_key = relocate_key;
            self.overlay_dirty = true;
        }
        if self.overlay_dirty {
            self.overlay_snapshot = Some(self.build_overlay_snapshot());
            self.overlay_gen += 1;
            self.overlay_dirty = false;
            let catalog: std::sync::Arc<dyn sqyre_ports::RunCatalog> =
                self.core.library.catalog.clone();
            self.overlay.set_gate_catalog(catalog);
        }
        let capturing = self.core.platform.bridges.screen_click.is_armed()
            || self.core.platform.bridges.recording.is_armed();
        if capturing {
            let empty = OverlaySnapshot::empty(
                self.core.settings.value.overlay.clone(),
                self.overlay_ui_scale(),
            );
            self.overlay.sync(&empty);
            self.overlay.set_hub_fan(false, true);
            self.hub_fan_expanded = false;
        } else if let Some(snapshot) = self.overlay_snapshot.clone() {
            self.overlay.sync(&snapshot);
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            self.sync_recording_host();
            let follow = self.core.settings.value.runtime.hotkey_tags_while_focused;
            let window = self.overlay.focused_program_window(follow);
            self.follow_focused_window(window);
        }
        self.drain_overlay_queues();
    }

    /// Push `buttons_in_detection` onto the overlay's one detection
    /// counter, and onto the capturer, when it changes (settled
    /// settings only; the counter itself transitions hide/show
    /// exactly once per change).
    pub fn push_detection_setting(&mut self) {
        let want = self.core.settings.value.overlay.buttons_in_detection;
        if self.detection_pushed != Some(want) {
            self.overlay.detection().set_buttons_in_detection(want);
            let adapters = &self.core.platform.adapters;
            adapters.capturer.set_buttons_in_detection(want);
            self.detection_pushed = Some(want);
        }
    }

    /// Keep the façade's run-session mark beside the app's own
    /// running-macro fields (the one place they are written together).
    pub fn sync_overlay_running_mark(&mut self) {
        *self.overlay_running.lock() = self.running_macro.clone();
    }

    fn overlay_ui_scale(&self) -> f32 {
        let os_scale = self
            .core
            .platform
            .adapters
            .monitors
            .primary_scale()
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0);
        (os_scale * self.core.settings.value.ui.ui_scale.max(0.01)) as f32
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn sync_recording_host(&mut self) {
        let (picking, picked) = self.cell_pick_marks().unzip();
        let preview = picking.or_else(|| self.previewed_place());
        let pinned = self.outlined_find_rect();
        let recorded = || {
            let events = self.core.platform.bridges.recording.events();
            let moves = events.iter().filter_map(|event| match event {
                sqyre_bridges::RecordEvent::Move { x, y, .. } => Some((*x, *y)),
                _ => None,
            });
            moves.collect::<Vec<(i32, i32)>>()
        };
        let points = picked.unwrap_or_else(recorded);
        self.recording_overlay
            .sync(sqyre_overlay::recording::RecordingSync {
                screen_click: &self.core.platform.bridges.screen_click,
                recording: Some(&self.core.platform.bridges.recording),
                preview,
                pinned_find: pinned,
                recorded_points: &points,
            });
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    /// The find outlined on the desktop now: the hovered one
    /// while the pointer is on it, else the pinned (selected)
    /// one whose outline stays (`action-logs.md`).
    fn outlined_find_rect(&self) -> Option<DesktopRect> {
        let (entry, find) = self.logs_hovered.or(self.logs_pinned)?;
        let entries = self.core.platform.shared.log.entries_for(self.logs_action?);
        entries.get(entry)?.finds().get(find).map(|f| f.screen)
    }

    fn drain_overlay_queues(&mut self) {
        let clicks = self.overlay.drain_clicks();
        self.handle_overlay_clicks(clicks);
        let mut moves = self.overlay.drain_moves();
        moves.extend(self.shell_events.take_overlay_moves());
        for mv in moves {
            self.handle_overlay_move(&mv);
            self.refresh_if_changed();
        }
        let mut contexts = self.overlay.drain_context_actions();
        contexts.extend(self.shell_events.take_overlay_contexts());
        for action in contexts {
            self.handle_overlay_context(action);
            self.refresh_if_changed();
        }
    }

    fn handle_overlay_clicks(&mut self, clicks: Vec<OverlayClick>) {
        for click in clicks {
            match click {
                OverlayClick::Macro(name) => {
                    self.launch_named(&name, Launch::Overlay);
                }
                OverlayClick::HubFace => {
                    let expanded = !self.hub_fan_expanded;
                    self.hub_fan_expanded = expanded;
                    self.overlay.set_hub_fan(expanded, false);
                }
                OverlayClick::HubDismiss => {
                    self.hub_fan_expanded = false;
                    self.overlay.set_hub_fan(false, false);
                }
                OverlayClick::Satellite(action) => self.hub_satellite(action),
            }
        }
    }

    fn hub_satellite(&mut self, action: HubAction) {
        match action {
            HubAction::NewPoint => {
                self.show_page(PageKind::Data);
                self.select(&DataTab::Points.path());
            }
            HubAction::NewSearchArea => {
                self.show_page(PageKind::Data);
                self.select(&DataTab::SearchAreas.path());
            }
            HubAction::ScreenCap => {
                self.show_page(PageKind::Data);
                self.select(&DataTab::ScreenCap.path());
            }
            HubAction::ToggleWindow => self.set_tray_visible(self.tray_hidden),
        }
        self.overlay_dirty = true;
    }

    fn handle_overlay_move(&mut self, mv: &sqyre_overlay::OverlayButtonMove) {
        let ui_scale = f64::from(self.overlay_ui_scale().max(0.01));
        let (program_name, button_name) = if mv.id == sqyre_overlay::HUB_FACE_ID {
            (
                sqyre_domain::GENERAL_PROGRAM.to_string(),
                sqyre_domain::QUICK_ACCESS_HUB_NAME.to_string(),
            )
        } else {
            match mv.id.split_once(sqyre_domain::PROGRAM_DELIMITER) {
                Some((p, n)) => (p.to_string(), n.to_string()),
                None => return,
            }
        };
        let library = self.core.library.handle.library();
        let Some(program) = library.program(&NameKey::of(&program_name)) else {
            return;
        };
        let Some(button_id) = program.overlay_buttons.id(&NameKey::of(&button_name)) else {
            return;
        };
        let Some(target) = library.target::<kind::OverlayButton>(button_id) else {
            return;
        };
        let Some(mut draft) = library.draft::<OverlayButton>(target) else {
            return;
        };
        draft.value.x = f64::from(mv.x) / ui_scale;
        draft.value.y = f64::from(mv.y) / ui_scale;
        let scope = library
            .macros()
            .id(&NameKey::of(&button_name))
            .map(Path::macro_)
            .unwrap_or_else(Path::root);
        self.core.commit(vec![Op::update(draft)], &scope);
    }

    fn handle_overlay_context(&mut self, action: sqyre_overlay::OverlayButtonContextAction) {
        use sqyre_overlay::OverlayButtonContextAction;
        let button_id = match &action {
            OverlayButtonContextAction::Disable { button_id }
            | OverlayButtonContextAction::OpenSettings { button_id } => button_id.clone(),
        };
        match action {
            OverlayButtonContextAction::OpenSettings { .. } => {
                self.show_page(PageKind::Settings);
                self.selected_section = SettingsSection::Overlay;
            }
            OverlayButtonContextAction::Disable { .. } => {
                let Some((program_name, button_name)) =
                    button_id.split_once(sqyre_domain::PROGRAM_DELIMITER)
                else {
                    return;
                };
                let library = self.core.library.handle.library();
                let Some(program) = library.program(&NameKey::of(program_name)) else {
                    return;
                };
                let Some(id) = program.overlay_buttons.id(&NameKey::of(button_name)) else {
                    return;
                };
                let Some(target) = library.target::<kind::OverlayButton>(id) else {
                    return;
                };
                let Some(mut draft) = library.draft::<OverlayButton>(target) else {
                    return;
                };
                draft.value.enabled = false;
                let scope = Path::root();
                self.core.commit(vec![Op::update(draft)], &scope);
            }
        }
    }

    /// What places are resolved against now.
    pub(crate) fn place_ctx(&self) -> PlaceCtx {
        PlaceCtx {
            monitors: self.core.platform.adapters.monitors.monitors(),
            primary: self.core.platform.adapters.monitors.primary_resolution(),
            live_scale: self
                .core
                .platform
                .adapters
                .monitors
                .primary_scale()
                .filter(|s| *s > 0.0)
                .unwrap_or(1.0),
            ui_scale: self.overlay_ui_scale(),
        }
    }

    /// The app-resolved snapshot: every enabled button with its
    /// desktop position, gate rectangle, and program binding, the
    /// hub's rested satellites, and the editor preview while the
    /// Overlay Buttons tab shows a selected button.
    fn build_overlay_snapshot(&self) -> OverlaySnapshot {
        let library = self.core.library.handle.library();
        let ctx = self.place_ctx();
        let ui_scale = ctx.ui_scale;
        let hub_key = NameKey::of(sqyre_domain::QUICK_ACCESS_HUB_NAME);
        let general_key = NameKey::of(sqyre_domain::GENERAL_PROGRAM);

        let mut buttons = Vec::new();
        let mut hub_button: Option<OverlayButton> = None;
        for (program_name, program) in library.programs().iter() {
            let is_general = *program_name.key() == general_key;
            for (btn_name, button) in program.overlay_buttons.iter() {
                let is_hub = is_general && *btn_name.key() == hub_key;
                if is_hub {
                    hub_button = Some(button.clone());
                    continue;
                }
                if !button.enabled {
                    continue;
                }
                buttons.push(self.resolve_button(
                    library,
                    program_name,
                    program,
                    btn_name.as_str(),
                    button,
                    &ctx,
                ));
            }
        }

        let relocate = self.page == PageKind::Data
            && self.data_tab == DataTab::OverlayButtons
            && matches!(self.selected_data, Some(DataSelection::OverlayButton(_)));
        let preview = if relocate {
            self.selected_overlay_button()
                .map(|(program_name, name, stored)| {
                    let button = match &self.data_draft {
                        Some(DataDraft::OverlayButton(open)) => open.draft.value.clone(),
                        _ => stored,
                    };
                    let program = library
                        .program(program_name.key())
                        .expect("selected program");
                    Box::new(self.resolve_button(
                        library,
                        &program_name,
                        program,
                        &name,
                        &button,
                        &ctx,
                    ))
                })
        } else {
            None
        };

        let hub = match &hub_button {
            Some(hub) if hub.enabled => {
                let monitor = hub_monitor(&ctx.monitors, hub, ui_scale);
                sqyre_overlay::hub_overlay_buttons(hub, monitor, 1.0, ui_scale, relocate)
            }
            _ => Vec::new(),
        };

        OverlaySnapshot {
            buttons,
            preview,
            hub,
            settings: self.core.settings.value.overlay.clone(),
            relocate,
            ui_scale,
        }
    }

    fn selected_overlay_button(
        &self,
    ) -> Option<(EntityName<kind::Program>, String, OverlayButton)> {
        let Some(DataSelection::OverlayButton(id)) = self.selected_data else {
            return None;
        };
        let library = self.core.library.handle.library();
        for (program_name, program) in library.programs().iter() {
            if let Some((name, button)) = program.overlay_buttons.by_id(id) {
                return Some((
                    program_name.clone(),
                    name.as_str().to_string(),
                    button.clone(),
                ));
            }
        }
        None
    }

    fn resolve_button(
        &self,
        library: &Library,
        program_name: &EntityName<kind::Program>,
        program: &Program,
        button_name: &str,
        button: &OverlayButton,
        ctx: &PlaceCtx,
    ) -> ResolvedButton {
        let (x, y) = resolve_xy(library, button, ctx);
        let gate_rect = resolve_gate_rect(library, button, ctx);
        ResolvedButton {
            program: program_name.clone(),
            name: EntityName::new(button_name),
            button: button.clone(),
            x,
            y,
            binding: window_binding(program),
            gate_rect,
        }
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

/// Pixels recorded in `recorded` on `slot`, on the desktop. A monitor that
/// is not connected counts as starting at 0,0; a run refuses it.
fn placed(recorded: &Coordinates, slot: MonitorSlot, at: (i32, i32), ctx: &PlaceCtx) -> (i32, i32) {
    let index = slot.get() as usize - 1;
    let origin = ctx
        .monitors
        .get(index)
        .map(|m| (m.rect.x, m.rect.y))
        .unwrap_or((0, 0));
    recorded.on_desktop(at, ctx.live_scale, origin)
}

fn int_value(value: &ScalarValue) -> Option<i32> {
    match value {
        ScalarValue::Int(v) => i32::try_from(*v).ok(),
        _ => None,
    }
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

/// Where `target` is on the desktop; `None` where it is a variable, or
/// it is not there.
pub(crate) fn point_place(
    library: &Library,
    target: &PointTarget,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    match target {
        PointTarget::Point(r) => resolve_named_point(library, r, ctx),
        PointTarget::Cell { area, cells } => {
            let grid = placed_grid(library, area, ctx)?;
            let cell = if cells.is_filled_rect() {
                let (r1, c1, r2, c2) = cells.bounding_range()?;
                grid.rect((r1, c1), (r2, c2))
            } else {
                let first = cells.iter().next()?;
                grid.rect(first, first)
            };
            cell.map(centre)
        }
    }
}

fn resolve_named_point(
    library: &Library,
    r: &EntityRef<kind::Point>,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    let program = library.program(r.program.key())?;
    for coords in program.recordings(ctx.primary) {
        if let Some(point) = coords.points.get(r.name.key()) {
            return placed_point(coords, point, ctx);
        }
    }
    None
}

/// Where a point of `recorded` is on the desktop.
pub(crate) fn placed_point(
    recorded: &Coordinates,
    point: &Point,
    ctx: &PlaceCtx,
) -> Option<(i32, i32)> {
    let at = (int_value(&point.x)?, int_value(&point.y)?);
    Some(placed(recorded, point.monitor, at, ctx))
}

/// Where a search area of `recorded` is on the desktop.
pub(crate) fn placed_area(
    recorded: &Coordinates,
    area: &SearchArea,
    ctx: &PlaceCtx,
) -> Option<Edges> {
    let from = (int_value(&area.left_x)?, int_value(&area.top_y)?);
    let to = (int_value(&area.right_x)?, int_value(&area.bottom_y)?);
    let (left, top) = placed(recorded, area.monitor, from, ctx);
    let (right, bottom) = placed(recorded, area.monitor, to, ctx);
    Some((left, top, right, bottom))
}

/// The saved point nearest `(x, y)`, no further off than `within` pixels
/// either way, and how far. The Temporary program's are not saved ones.
pub(crate) fn nearest_point(
    library: &Library,
    (x, y): (i32, i32),
    within: i32,
    ctx: &PlaceCtx,
) -> Option<(EntityRef<kind::Point>, i32)> {
    let temporary = NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
    let programs = library.programs().iter();
    let points = programs
        .filter(|(name, _)| *name.key() != temporary)
        .flat_map(|(name, program)| {
            let held = program.coordinates.values();
            let points = held.flat_map(|coordinates| coordinates.points.entries());
            points.map(|(_, point, _)| EntityRef::<kind::Point>::new(name.as_str(), point.as_str()))
        });
    points
        .filter_map(|point| {
            let (px, py) = resolve_named_point(library, &point, ctx)?;
            let off = px.abs_diff(x).max(py.abs_diff(y));
            let off = i32::try_from(off).ok().filter(|off| *off <= within)?;
            Some((point, off))
        })
        .min_by_key(|(_, off)| *off)
}

/// The middle of `rect`.
pub(crate) fn centre(rect: DesktopRect) -> (i32, i32) {
    ((rect.x + rect.right()) / 2, (rect.y + rect.bottom()) / 2)
}

/// A search area's grid, where it is on the desktop.
pub(crate) struct PlacedGrid {
    edges: Edges,
    rows: i32,
    cols: i32,
}

/// A cell of a grid, 1-based: row and column.
type Cell = (i32, i32);

impl PlacedGrid {
    /// The whole area.
    pub(crate) fn whole(&self) -> DesktopRect {
        let (left, top, right, bottom) = self.edges;
        DesktopRect::from_corners(left, top, right, bottom)
    }

    /// The block of cells between two corner cells.
    pub(crate) fn rect(&self, from: Cell, to: Cell) -> Option<DesktopRect> {
        let (rows, cols) = (self.rows, self.cols);
        sqyre_domain::grid_cell_rect(self.edges, rows, cols, from.0, from.1, to.0, to.1)
            .map(|(left, top, right, bottom)| DesktopRect::from_corners(left, top, right, bottom))
    }

    /// The corner cells of a drag from `press` to `release`, which stops
    /// at the grid's edge; none when it began beside the grid.
    pub(crate) fn block(&self, press: (i32, i32), release: (i32, i32)) -> Option<(Cell, Cell)> {
        let cell = |(x, y)| cell_containing(self.edges, self.rows, self.cols, x, y);
        let from = cell(press)?;
        let (left, top, right, bottom) = self.edges;
        let within = (
            release.0.clamp(left, right - 1),
            release.1.clamp(top, bottom - 1),
        );
        Some((from, cell(within)?))
    }
}

/// The grid of the search area `r` names, as placed now; `None` where an
/// edge is a variable, or it is not there.
pub(crate) fn placed_grid(
    library: &Library,
    r: &EntityRef<kind::SearchArea>,
    ctx: &PlaceCtx,
) -> Option<PlacedGrid> {
    let program = library.program(r.program.key())?;
    for coords in program.recordings(ctx.primary) {
        if let Some(area) = coords.search_areas.get(r.name.key()) {
            return Some(PlacedGrid {
                edges: placed_area(coords, area, ctx)?,
                rows: i32::try_from(area.rows.get()).ok()?,
                cols: i32::try_from(area.cols.get()).ok()?,
            });
        }
    }
    None
}

/// Where a search area is on the desktop; `None` where an edge is a
/// variable, or it is not there.
pub(crate) fn area_rect(
    library: &Library,
    area: &EntityRef<kind::SearchArea>,
    ctx: &PlaceCtx,
) -> Option<DesktopRect> {
    Some(placed_grid(library, area, ctx)?.whole())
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::MacroMeta;
    use sqyre_persist::DataDir;
    use sqyre_ports::test_support::{FixedMonitors, SolidCapturer};
    use sqyre_ports::{DesktopRect, MonitorLayout};
    use std::sync::Arc;

    fn app() -> (SqyreApp, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        (SqyreApp::load_headless(&data).expect("app loads"), dir)
    }

    #[test]
    fn a_button_whose_points_monitor_is_missing_is_placed_from_0_0() {
        let library = Library::from_yaml(
            "programs:\n  Game:\n    coordinates:\n      1920x1080:\n        points:\n          Spot: { monitor: 2, x: 10, y: 20 }\n",
        )
        .expect("the library loads");
        let button = OverlayButton {
            point: CoordRef::parse("Game~Spot"),
            x: 7.0,
            y: 7.0,
            ..Default::default()
        };
        let first = DesktopRect::new(0, 0, 1920, 1080);
        let second = DesktopRect::new(1920, 0, 1920, 1080);
        let at = |rects: Vec<DesktopRect>| {
            let ctx = PlaceCtx {
                monitors: FixedMonitors::new(rects).monitors(),
                primary: None,
                live_scale: 2.0,
                ui_scale: 1.0,
            };
            resolve_xy(&library, &button, &ctx)
        };
        assert_eq!(at(vec![first, second]), (1940, 40));
        assert_eq!(at(vec![first]), (20, 40));
    }

    #[test]
    fn a_click_drained_on_a_frame_launches_through_the_one_path() {
        let (mut app, _dir) = app();
        let scope = Path::root();
        assert!(app.core.commit(
            vec![Op::create::<MacroMeta>(
                EntityName::<kind::Macro>::new("Farm"),
                MacroMeta::default(),
            )],
            &scope,
        ));
        app.refresh_derived();
        app.handle_overlay_clicks(vec![OverlayClick::Macro(EntityName::new("Farm"))]);
        assert_eq!(
            app.running_macro.as_ref().map(|n| n.as_str()),
            Some("Farm"),
            "the click launched Farm as a run"
        );
        assert_eq!(
            app.overlay_running.lock().as_ref().map(|n| n.as_str()),
            Some("Farm"),
            "the run-session mark follows the launch"
        );
    }

    #[test]
    fn a_settings_change_pushes_detection_exactly_once() {
        let (mut app, _dir) = app();
        // load pushed the initial value once.
        assert_eq!(
            app.detection_pushed,
            Some(app.core.settings.value.overlay.buttons_in_detection)
        );
        app.core.settings.value.overlay.buttons_in_detection = false;
        app.push_detection_setting();
        app.push_detection_setting();
        assert_eq!(app.detection_pushed, Some(false));
    }

    #[test]
    fn appear_in_detection_reaches_the_capturer_once_per_change() {
        let (mut app, _dir) = app();
        let capturer = Arc::new(SolidCapturer::new(
            DesktopRect::new(0, 0, 100, 100),
            [0, 0, 0],
        ));
        app.core.platform.adapters.capturer = capturer.clone();
        app.core.settings.value.overlay.buttons_in_detection = false;
        app.push_detection_setting();
        app.push_detection_setting();
        app.core.settings.value.overlay.buttons_in_detection = true;
        app.push_detection_setting();
        assert_eq!(capturer.buttons_in_detection(), [false, true]);
    }

    #[test]
    fn frames_without_a_commit_do_not_rebuild_the_snapshot() {
        let (mut app, _dir) = app();
        app.sync_overlay_frame();
        let gen = app.overlay_gen;
        assert!(gen >= 1, "first frame built the snapshot");
        app.sync_overlay_frame();
        app.sync_overlay_frame();
        assert_eq!(app.overlay_gen, gen, "no commit, no rebuild");
        app.refresh_derived();
        app.sync_overlay_frame();
        assert_eq!(app.overlay_gen, gen + 1, "a commit rebuilds once");
    }

    /// The hub's and a button's own navigation leaves a page as its
    /// tabs do: what was open over it closes, and the Data Editor
    /// lists the tab it lands on.
    #[test]
    fn overlay_navigation_leaves_the_page_as_its_tabs_do() {
        use crate::test_support::{app_with_macro, commit_program};
        use crate::view::macros::TreePopup;
        use sqyre_overlay::OverlayButtonContextAction;

        let over_the_tree = || {
            let (mut app, dir, _, _) = app_with_macro();
            app.selected_program = Some(commit_program(&mut app, "Game"));
            app.tree_popup = Some(TreePopup::Delays);
            app.logs_open = true;
            (app, dir)
        };
        for (action, tab, name) in [
            (HubAction::NewPoint, DataTab::Points, "Spot"),
            (HubAction::NewSearchArea, DataTab::SearchAreas, "Zone"),
            (HubAction::ScreenCap, DataTab::ScreenCap, "Zone"),
        ] {
            let (mut app, _dir) = over_the_tree();
            app.data_tab = match tab {
                DataTab::ScreenCap => DataTab::SearchAreas,
                tab => tab,
            };
            app.new_data_entity(&Path::root());
            app.data_tab = DataTab::Items;
            app.recompute_data_rows();
            app.page = PageKind::Macros;
            app.tree_popup = Some(TreePopup::Delays);
            app.logs_open = true;
            app.hub_satellite(action);
            assert_eq!(app.page, PageKind::Data);
            assert_eq!(app.data_tab, tab);
            assert_eq!(app.tree_popup, None, "{name}: the popup closed");
            assert!(!app.logs_open, "{name}: Logs closed");
            assert_eq!(app.data_rows.len(), 1, "{name}: its tab's rows");
        }
        let (mut app, _dir) = over_the_tree();
        app.hub_satellite(HubAction::ToggleWindow);
        assert!(app.tray_hidden, "hidden");
        app.hub_satellite(HubAction::ToggleWindow);
        assert!(!app.tray_hidden, "and shown again");
        app.handle_overlay_context(OverlayButtonContextAction::OpenSettings {
            button_id: "Game~Farm".to_string(),
        });
        assert_eq!(app.page, PageKind::Settings);
        assert_eq!(app.selected_section, SettingsSection::Overlay);
        assert_eq!(app.tree_popup, None, "Open Settings closed the popup");
        assert!(!app.logs_open, "Open Settings closed Logs");
    }

    /// A key recorder is the page's surface too: leaving cancels it
    /// and gives the hotkeys back.
    #[test]
    fn overlay_navigation_cancels_an_open_key_recorder() {
        let (mut app, _dir, _, _) = crate::test_support::app_with_macro();
        app.ensure_meta_draft();
        let record = crate::view::macros::macro_settings_path()
            .child(sqyre_ui::Segment::Named("Hotkey"))
            .child(sqyre_ui::Segment::Field("hotkey"))
            .child(sqyre_ui::Segment::Field("record"));
        app.open_key_record(&record);
        assert!(app.key_record.is_some(), "the recorder opened");
        assert!(app.core.platform.bridges.chords.is_suspended());
        app.hub_satellite(HubAction::NewPoint);
        assert!(app.key_record.is_none(), "leaving cancelled it");
        assert!(
            !app.core.platform.bridges.chords.is_suspended(),
            "hotkeys are back"
        );
    }
}
