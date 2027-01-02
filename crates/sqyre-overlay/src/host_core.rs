//! Host-thread state shared by the X11, layer-shell, and Win32 button hosts,
//! plus the hub-fan and visibility loops that run over it.
//!
//! Each backend embeds one [`HostCore`] and implements [`HubFanHost`]'s four
//! OS hooks; placement, input re-arming, map/unmap decisions, and dismiss
//! arming are shared.

use crate::host_common::{
    button_should_show, prepare_hub_satellite_spec, spec_delta, tip_refresh_decision,
    GateVisibilityCtx, HostQueues, OverlayButtonMove, OverlayButtonSpec, SpecDelta, TipButtonView,
    TipRefreshInput, WakeFn,
};
use crate::host_press::{
    is_hub_face_token, overlay_press_kind, should_coalesce_hub_click, OverlayPressKind,
    PressAction, PressMachine,
};
use crate::hub_fan::{hub_origin, is_hub_satellite_id, satellite_pos, HubFanState};
use sqyre_domain::LogType;
use sqyre_domain::MouseButton;
use sqyre_ports::diag::{event_log, mark_site, note};
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::Ordering;
use std::time::Instant;

/// Hub face size assumed before the hub button exists.
const HUB_FALLBACK_GEOM: (i32, i32, u32, u32) = (0, 0, 48, 48);

/// One hosted button: shared state plus the backend's OS handles in `os`.
///
/// Derefs to `os` so backends read their handles as `live.win` / `live.hwnd`.
pub struct Live<B> {
    pub spec: OverlayButtonSpec,
    pub mapped: bool,
    pub hovered: bool,
    pub os: B,
}

impl<B> Live<B> {
    pub fn new(spec: OverlayButtonSpec, os: B) -> Self {
        Self {
            spec,
            mapped: false,
            hovered: false,
            os,
        }
    }
}

impl<B> Deref for Live<B> {
    type Target = B;
    fn deref(&self) -> &B {
        &self.os
    }
}

impl<B> DerefMut for Live<B> {
    fn deref_mut(&mut self) -> &mut B {
        &mut self.os
    }
}

/// State every native host keeps the same way.
pub struct HostCore<B> {
    pub queues: HostQueues,
    pub hub_fan: HubFanState,
    /// Listening for a left press outside hub chrome (armed while the fan is open).
    pub hub_fan_dismiss: bool,
    /// Previous left-button sample for [`Self::hub_fan_dismiss`] edge detection.
    pub last_hub_dismiss_btn1: bool,
    /// A detection grab asked the buttons to leave the screen.
    pub capture_omit: bool,
    /// Left-drag relocates buttons instead of clicking them.
    pub relocate: bool,
    /// Asked to run another app frame after a click, menu, or drag.
    pub wake: Option<WakeFn>,
    /// Left press waiting for its release.
    pub press: PressMachine,
    pub buttons: HashMap<String, Live<B>>,
}

impl<B> HostCore<B> {
    pub fn new(queues: HostQueues) -> Self {
        Self {
            queues,
            hub_fan: HubFanState::default(),
            hub_fan_dismiss: false,
            last_hub_dismiss_btn1: false,
            capture_omit: false,
            relocate: false,
            wake: None,
            press: PressMachine::default(),
            buttons: HashMap::new(),
        }
    }

    /// True while the physical left button is held, over any window.
    pub fn left_down(&self) -> bool {
        self.queues.pointer.is_down(MouseButton::Left)
    }

    /// Hub face rect: the hub id, else a button whose macro is the hub token.
    pub fn hub_face_geom(&self) -> (i32, i32, u32, u32) {
        self.buttons
            .get(crate::HUB_FACE_ID)
            .or_else(|| {
                self.buttons
                    .values()
                    .find(|b| is_hub_face_token(&b.spec.macro_name))
            })
            .map(|b| (b.spec.face.x, b.spec.face.y, b.spec.face.w, b.spec.face.h))
            .unwrap_or(HUB_FALLBACK_GEOM)
    }

    pub fn visibility_context(&self) -> GateVisibilityCtx {
        GateVisibilityCtx {
            capture_omit: self.capture_omit,
            relocate: self.relocate,
            fan_open_or_traveling: self.hub_fan.open_or_traveling(),
            found: self.queues.visibility.lock().clone(),
        }
    }

    /// Apply the app's dismiss-listen flag. Arming ignores a held press (the
    /// hub-open click). Returns true when the flag changed.
    pub fn set_hub_fan_dismiss(&mut self, enabled: bool) -> bool {
        if self.hub_fan_dismiss == enabled {
            return false;
        }
        self.hub_fan_dismiss = enabled;
        self.last_hub_dismiss_btn1 = enabled;
        true
    }
}

/// OS hooks for the shared hub-fan and visibility loops.
pub trait HubFanHost {
    type Os;
    /// Log prefix suffix: `overlay-<TAG>: …`.
    const TAG: &'static str;
    fn core(&self) -> &HostCore<Self::Os>;
    fn core_mut(&mut self) -> &mut HostCore<Self::Os>;
    /// OS move/repaint for a mapped button whose spec position changed.
    fn move_mapped(&mut self, id: &str);
    /// Apply `spec.input_enabled` to a mapped button's OS hit target.
    fn sync_input(&mut self, id: &str);
    /// OS show/hide plus the backend's own cleanup (drag, tip). The core
    /// `mapped` / `hovered` / `armed` flags are already updated.
    fn set_mapped(&mut self, id: &str, show: bool);
    /// Push queued OS requests after a fan step.
    fn flush(&mut self);
}

/// Map or unmap one button: core flags, then the OS hook.
pub fn set_button_mapped<H: HubFanHost>(host: &mut H, id: &str, show: bool) {
    let Some(btn) = host.core_mut().buttons.get_mut(id) else {
        return;
    };
    btn.mapped = show;
    if !show {
        btn.hovered = false;
        host.core_mut().press.cancel(id);
    }
    host.set_mapped(id, show);
}

/// Arm outside-click dismiss while the fan is open or traveling.
pub fn sync_dismiss_arm<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let want = core.hub_fan.open_or_traveling();
    if crate::hub_dismiss::sync_hub_fan_dismiss_fields(
        &mut core.hub_fan_dismiss,
        &mut core.last_hub_dismiss_btn1,
        want,
    ) {
        note(
            LogType::OverlayButtons,
            &format!("overlay-{}: hub_fan_dismiss={want} (fan)", H::TAG),
        );
    }
}

/// Place every remembered satellite at the current fan `t` (mapped ones move on the OS).
pub fn place_all_satellites<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let (hx, hy, hw, hh) = core.hub_face_geom();
    let fan_t = core.hub_fan.t;
    let mut moved = Vec::new();
    for id in core.hub_fan.satellite_ids() {
        let Some(rest) = core.hub_fan.rest_of(&id) else {
            continue;
        };
        let Some(btn) = core.buttons.get_mut(&id) else {
            continue;
        };
        let origin = hub_origin(hx, hy, hw, hh, btn.spec.face.w, btn.spec.face.h);
        let (x, y) = satellite_pos(fan_t, rest, origin);
        if btn.spec.face.x == x && btn.spec.face.y == y {
            continue;
        }
        btn.spec.face.x = x;
        btn.spec.face.y = y;
        if btn.mapped {
            moved.push(id);
        }
    }
    for id in moved {
        host.move_mapped(&id);
    }
}

/// Arm or disarm satellite hit input from the fan's fully-open state.
pub fn rearm_satellite_input<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let enabled = core.hub_fan.fully_open();
    let mut sync = Vec::new();
    for id in core.hub_fan.satellite_ids() {
        let Some(btn) = core.buttons.get_mut(&id) else {
            continue;
        };
        if btn.spec.input_enabled == enabled {
            continue;
        }
        btn.spec.input_enabled = enabled;
        if btn.mapped {
            sync.push(id);
        }
    }
    for id in sync {
        host.sync_input(&id);
    }
}

/// Map or unmap every hosted button from capture-omit, fan, relocate, and the
/// found map. Returns how many were `(shown, hidden)`.
pub fn apply_hosted_visibility<H: HubFanHost>(host: &mut H) -> (usize, usize) {
    let core = host.core();
    let ctx = core.visibility_context();
    let flips: Vec<(String, bool)> = core
        .buttons
        .iter()
        .filter_map(|(id, b)| {
            let show = button_should_show(id, b.spec.visibility_gated, &ctx);
            (show != b.mapped).then(|| (id.clone(), show))
        })
        .collect();
    let shown = flips.iter().filter(|(_, show)| *show).count();
    let hidden = flips.len() - shown;
    for (id, show) in flips {
        set_button_mapped(host, &id, show);
    }
    (shown, hidden)
}

/// Queue `macro_name` for the app (hub toggles keep one entry) and wake egui.
pub fn enqueue_click<H: HubFanHost>(host: &H, id: &str, macro_name: &str) {
    let tag = H::TAG;
    let core = host.core();
    mark_site(&format!("overlay-{tag}:click:{id}"));
    note(
        LogType::OverlayButtons,
        &format!("overlay-{tag}: click id={id} macro={macro_name}"),
    );
    event_log(
        LogType::OverlayButtons,
        "SQYRE_OVERLAY",
        &[("click", "release"), ("id", id), ("name", macro_name)],
    );
    {
        let mut q = core.queues.pending.lock();
        // Hub expand/collapse is a toggle. Under a slow UI wake, stacked
        // presses invert the fan before the first drain lands — keep one.
        if should_coalesce_hub_click(&q, macro_name) {
            note(
                LogType::OverlayButtons,
                &format!("overlay-{tag}: coalesce hub toggle (already queued)"),
            );
            event_log(
                LogType::OverlayButtons,
                "SQYRE_OVERLAY",
                &[("click", "coalesce"), ("id", id)],
            );
        } else {
            q.push(macro_name.to_string());
        }
    }
    if let Some(wake) = &core.wake {
        crate::pending_wake::OVERLAY_WAKER.wake_until_drained(wake, &core.queues.pending);
    }
}

/// Classify a left press on `id` and arm it for release.
pub fn press_button<H: HubFanHost>(host: &mut H, id: &str) -> OverlayPressKind {
    let tag = H::TAG;
    let core = host.core_mut();
    let Some(btn) = core.buttons.get(id) else {
        return OverlayPressKind::Disabled;
    };
    let running = core
        .queues
        .running_macro
        .lock()
        .as_ref()
        .is_some_and(|n| !n.as_str().trim().is_empty());
    let press_stops = core.queues.press_stops.load(Ordering::Relaxed);
    let kind = overlay_press_kind(btn.spec.input_enabled, press_stops, running, btn.spec.busy);
    match kind {
        OverlayPressKind::Disabled => {
            mark_site(&format!("overlay-{tag}:press-disabled:{id}"));
            note(
                LogType::OverlayButtons,
                &format!("overlay-{tag}: press-disabled id={id}"),
            );
        }
        OverlayPressKind::IgnoreBusy => {
            mark_site(&format!("overlay-{tag}:press-busy:{id}"));
            note(
                LogType::OverlayButtons,
                &format!("overlay-{tag}: press-busy-ignore id={id}"),
            );
        }
        OverlayPressKind::Stop | OverlayPressKind::Fire => {}
    }
    core.press.on_press(id, kind, Instant::now());
    kind
}

/// Left release with `over` the button under the pointer: perform the
/// pressed button's action when the release lands on it.
pub fn release_button<H: HubFanHost>(host: &mut H, over: Option<&str>) -> Option<PressAction> {
    let tag = H::TAG;
    let pressed = host.core().press.armed_id().map(str::to_string);
    let Some((id, action)) = host.core_mut().press.on_release(over) else {
        if let Some(id) = pressed {
            note(
                LogType::OverlayButtons,
                &format!("overlay-{tag}: release-cancel id={id}"),
            );
        }
        return None;
    };
    match action {
        PressAction::Stop => {
            mark_site(&format!("overlay-{tag}:press-stop:{id}"));
            note(
                LogType::OverlayButtons,
                &format!("overlay-{tag}: press-stop id={id}"),
            );
            (host.core().queues.stop_raiser)();
        }
        PressAction::Fire => {
            let name = host
                .core()
                .buttons
                .get(&id)
                .map(|b| b.spec.macro_name.clone())
                .filter(|n| !n.trim().is_empty())?;
            enqueue_click(host, &id, &name);
        }
    }
    Some(action)
}

/// Button under `(x, y)`: mapped, accepting input, and inside its rounded face.
pub fn button_at<B>(core: &HostCore<B>, x: i32, y: i32) -> Option<String> {
    core.buttons
        .iter()
        .find(|(_, b)| {
            b.mapped
                && b.spec.input_enabled
                && crate::host_common::spec_contains_rounded(&b.spec, x, y)
        })
        .map(|(id, _)| id.clone())
}

/// A left press at `(x, y)` while the fan is open: queue the hub dismiss
/// unless it lands on hub chrome (face or satellites, including satellites
/// still travelling with input off). Returns whether it queued.
pub fn hub_fan_press_at<H: HubFanHost>(host: &H, x: i32, y: i32) -> bool {
    let core = host.core();
    if crate::hub_dismiss::hub_chrome_contains_specs(
        core.buttons.values().map(|b| (b.mapped, &b.spec)),
        x,
        y,
    ) {
        return false;
    }
    let tag = H::TAG;
    note(
        LogType::OverlayButtons,
        &format!("overlay-{tag}: hub fan dismiss (outside) at {x},{y}"),
    );
    mark_site(&format!("overlay-{tag}:hub-dismiss=outside"));
    let dismiss = crate::HUB_DISMISS_TOKEN;
    enqueue_click(host, dismiss, dismiss);
    true
}

/// Hub-fan outside dismiss from one polled pointer sample; returns whether it queued.
pub fn poll_hub_fan_dismiss<H: HubFanHost>(
    host: &mut H,
    btn1: bool,
    pos: Option<(i32, i32)>,
) -> bool {
    let last = &mut host.core_mut().last_hub_dismiss_btn1;
    if !crate::hub_dismiss::rising_edge(btn1, last) {
        return false;
    }
    pos.is_some_and(|(x, y)| hub_fan_press_at(host, x, y))
}

/// A relocate-mode drag of one button, shared by every OS host.
///
/// The host feeds it root-space pointer positions; it keeps the core spec in
/// step (so the grab point stays under the pointer) and tells the host where to
/// put its windows. Releasing queues an [`OverlayButtonMove`] for the app only
/// when the button actually moved; cancelling puts it back where it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelocateDrag {
    id: String,
    /// Pointer offset from the button's top-left corner.
    grab: (i32, i32),
    /// Face position when the drag began.
    start: (i32, i32),
}

impl RelocateDrag {
    /// Start dragging `id` with the pointer at root `(px, py)`; `None` when the
    /// button is not hosted.
    pub fn begin<B>(core: &HostCore<B>, id: &str, px: i32, py: i32) -> Option<Self> {
        let face = &core.buttons.get(id)?.spec.face;
        Some(Self {
            id: id.to_string(),
            grab: (px - face.x, py - face.y),
            start: (face.x, face.y),
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Follow the pointer at root `(px, py)`: update the core spec and return
    /// the new face position, or `None` when it did not change (or the button
    /// is gone).
    pub fn move_to<B>(&self, core: &mut HostCore<B>, px: i32, py: i32) -> Option<(i32, i32)> {
        let face = &mut core.buttons.get_mut(&self.id)?.spec.face;
        let to = (px - self.grab.0, py - self.grab.1);
        if (face.x, face.y) == to {
            return None;
        }
        (face.x, face.y) = to;
        Some(to)
    }

    /// End the drag. When the button moved, queue the move for the app, wake
    /// egui, and return it; `None` for a click without movement (or a button
    /// removed mid-drag).
    pub fn commit<B>(self, core: &HostCore<B>) -> Option<OverlayButtonMove> {
        let face = &core.buttons.get(&self.id)?.spec.face;
        if (face.x, face.y) == self.start {
            return None;
        }
        let mv = OverlayButtonMove {
            id: self.id,
            x: face.x,
            y: face.y,
        };
        core.queues.pending_moves.lock().push(mv.clone());
        if let Some(wake) = &core.wake {
            wake();
        }
        Some(mv)
    }

    /// Abandon the drag: put the core spec back at the start position and
    /// return it so the host can move its windows there.
    pub fn cancel<B>(self, core: &mut HostCore<B>) -> Option<(i32, i32)> {
        let face = &mut core.buttons.get_mut(&self.id)?.spec.face;
        (face.x, face.y) = self.start;
        Some(self.start)
    }

    /// [`Self::cancel`] of the drag in `slot`, if any. The button the host
    /// must move back.
    pub fn cancel_in<B>(slot: &mut Option<Self>, core: &mut HostCore<B>) -> Option<String> {
        let drag = slot.take()?;
        let id = drag.id().to_string();
        drag.cancel(core).map(|_| id)
    }
}

/// Hand a context-menu pick to the app and wake egui.
pub fn deliver_context_action<B>(core: &HostCore<B>, action: crate::OverlayButtonContextAction) {
    core.queues.pending_context.lock().push(action);
    if let Some(wake) = &core.wake {
        wake();
    }
}

/// OS hooks for [`reconcile_specs`].
pub trait SpecHost: HubFanHost {
    /// Create the OS button for `spec` and insert it into the core map.
    /// Failures are logged and leave the map unchanged.
    fn create(&mut self, spec: OverlayButtonSpec);
    /// The core spec already holds the update (a dragged button keeps its
    /// live position); apply `delta` to the OS button.
    fn update(&mut self, id: &str, delta: SpecDelta);
    /// Tear down a button already removed from the core map.
    fn destroy(&mut self, live: Live<Self::Os>);
    /// Button being relocate-dragged, if any.
    fn drag_id(&self) -> Option<&str>;
    fn cancel_drag(&mut self);
    /// The shown tooltip, or `None` when no tooltip is up.
    fn tip_view(&self) -> Option<TipRefreshInput<'_>>;
    fn show_tip(&mut self, id: &str);
    fn hide_tip(&mut self);
    /// Run after create/update/destroy and visibility (flush, window lists).
    fn after_specs(&mut self) {}
}

/// Apply a full spec list from the app: create, update, and destroy buttons,
/// place satellites against the hub, refresh the tooltip, and re-apply visibility.
pub fn reconcile_specs<H: SpecHost>(host: &mut H, mut specs: Vec<OverlayButtonSpec>) {
    // Hub first, so satellites are placed against the hub's new position.
    specs.sort_by_key(|s| is_hub_satellite_id(&s.id));
    let keep: HashSet<String> = specs.iter().map(|s| s.id.clone()).collect();
    for mut spec in specs {
        let hub = host.core().hub_face_geom();
        prepare_hub_satellite_spec(&mut host.core_mut().hub_fan, hub, &mut spec);
        let id = spec.id.clone();
        let dragging = host.drag_id() == Some(id.as_str());
        let Some(live) = host.core_mut().buttons.get_mut(&id) else {
            host.create(spec);
            continue;
        };
        let delta = spec_delta(&live.spec, &spec);
        let (drag_x, drag_y) = (live.spec.face.x, live.spec.face.y);
        live.spec = spec;
        // App specs can lag the pointer; keep the live drag position.
        if dragging {
            live.spec.face.x = drag_x;
            live.spec.face.y = drag_y;
        }
        host.update(&id, delta);
    }
    let tip_refresh = host.tip_view().and_then(|tip| {
        let btn = host.core().buttons.get(tip.for_id).map(|b| TipButtonView {
            text: b.spec.tip.as_str(),
            ui_scale: b.spec.ui_scale,
        });
        tip_refresh_decision(tip, btn)
    });
    let removed: Vec<String> = host
        .core()
        .buttons
        .keys()
        .filter(|id| !keep.contains(*id))
        .cloned()
        .collect();
    for id in removed {
        if host.drag_id() == Some(id.as_str()) {
            host.cancel_drag();
        }
        if host.tip_view().is_some_and(|t| t.for_id == id) {
            host.hide_tip();
        }
        if let Some(live) = host.core_mut().buttons.remove(&id) {
            host.destroy(live);
        }
    }
    if let Some((id, show)) = tip_refresh {
        if show && host.core().buttons.contains_key(&id) {
            host.show_tip(&id);
        } else {
            host.hide_tip();
        }
    }
    host.core_mut().hub_fan.forget_missing(&keep);
    apply_hosted_visibility(host);
    host.after_specs();
}

/// Apply an expand/collapse command, placing immediately when snapped or settled.
pub fn apply_hub_fan_cmd<H: HubFanHost>(host: &mut H, expanded: bool, snap: bool) {
    let fan = &mut host.core_mut().hub_fan;
    let was_open = fan.fully_open();
    fan.set_expanded(expanded, snap);
    let place = snap || !fan.animating();
    let rearm = was_open != fan.fully_open();
    if place {
        place_all_satellites(host);
    }
    if rearm {
        rearm_satellite_input(host);
    }
    apply_hosted_visibility(host);
    sync_dismiss_arm(host);
    host.flush();
}

/// Advance hub fan travel; returns whether travel is still in progress.
pub fn tick_hub_fan<H: HubFanHost>(host: &mut H) -> bool {
    let fan = &mut host.core_mut().hub_fan;
    let was_open = fan.fully_open();
    let was_traveling = fan.open_or_traveling();
    if !fan.tick() {
        if was_traveling && !fan.open_or_traveling() {
            apply_hosted_visibility(host);
        }
        sync_dismiss_arm(host);
        return false;
    }
    if !was_traveling {
        apply_hosted_visibility(host);
    }
    place_all_satellites(host);
    if was_open != host.core().hub_fan.fully_open() {
        rearm_satellite_input(host);
    }
    sync_dismiss_arm(host);
    host.flush();
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ButtonFace;
    use std::sync::Arc;

    pub fn spec(id: &str, x: i32, y: i32, size: u32) -> OverlayButtonSpec {
        OverlayButtonSpec {
            id: id.into(),
            macro_name: id.into(),
            face: ButtonFace {
                x,
                y,
                w: size,
                h: size,
                bg: [10, 20, 30, 200],
                border: [255; 4],
                border_width: 2.0,
                corner_radius: 0.0,
                icon_glyph: '+',
                icon: [255; 4],
                icon_hover: [200; 4],
                brand: false,
            },
            tip: String::new(),
            ui_scale: 1.0,
            accent: sqyre_theme::BRAND_GOLD,
            busy: false,
            visibility_gated: false,
            input_enabled: true,
        }
    }

    /// Records OS hook calls; no windows.
    pub struct FakeHost {
        pub core: HostCore<()>,
        pub moved: Vec<String>,
        pub mapped_ops: Vec<(String, bool)>,
        pub input_sync: Vec<String>,
        pub drag: Option<String>,
        /// Shown tooltip: `(for_id, text, ui_scale)`.
        pub tip: Option<(String, String, f32)>,
        pub updated: Vec<String>,
        pub destroyed: Vec<String>,
    }

    impl FakeHost {
        pub fn new() -> Self {
            Self {
                core: HostCore::new(HostQueues::new()),
                moved: Vec::new(),
                mapped_ops: Vec::new(),
                input_sync: Vec::new(),
                drag: None,
                tip: None,
                updated: Vec::new(),
                destroyed: Vec::new(),
            }
        }

        pub fn add(&mut self, spec: OverlayButtonSpec, mapped: bool) {
            let mut live = Live::new(spec, ());
            live.mapped = mapped;
            self.core.buttons.insert(live.spec.id.clone(), live);
        }
    }

    impl HubFanHost for FakeHost {
        type Os = ();
        const TAG: &'static str = "fake";
        fn core(&self) -> &HostCore<()> {
            &self.core
        }
        fn core_mut(&mut self) -> &mut HostCore<()> {
            &mut self.core
        }
        fn move_mapped(&mut self, id: &str) {
            self.moved.push(id.into());
        }
        fn sync_input(&mut self, id: &str) {
            self.input_sync.push(id.into());
        }
        fn set_mapped(&mut self, id: &str, show: bool) {
            self.mapped_ops.push((id.into(), show));
        }
        fn flush(&mut self) {}
    }

    impl SpecHost for FakeHost {
        fn create(&mut self, spec: OverlayButtonSpec) {
            self.add(spec, false);
        }
        fn update(&mut self, id: &str, _delta: SpecDelta) {
            self.updated.push(id.into());
        }
        fn destroy(&mut self, live: Live<()>) {
            self.destroyed.push(live.spec.id);
        }
        fn drag_id(&self) -> Option<&str> {
            self.drag.as_deref()
        }
        fn cancel_drag(&mut self) {
            self.drag = None;
        }
        fn tip_view(&self) -> Option<TipRefreshInput<'_>> {
            self.tip.as_ref().map(|(id, text, scale)| TipRefreshInput {
                for_id: id,
                text,
                ui_scale: *scale,
                mapped: true,
            })
        }
        fn show_tip(&mut self, id: &str) {
            let b = &self.core.buttons[id];
            self.tip = Some((id.into(), b.spec.tip.trim().into(), b.spec.ui_scale));
        }
        fn hide_tip(&mut self) {
            self.tip = None;
        }
    }

    const SAT: &str = "__sqyre_hub_new_point";

    fn hub_with_satellite() -> FakeHost {
        let mut host = FakeHost::new();
        host.add(spec(crate::HUB_FACE_ID, 10, 20, 48), true);
        host.core.hub_fan.remember_rest(SAT, 100, 200);
        let mut sat = spec(SAT, 10 + 4, 20 + 4, 40);
        sat.input_enabled = false;
        host.add(sat, false);
        host
    }

    #[test]
    fn shared_place_and_visibility_drive_host_hooks() {
        let mut host = hub_with_satellite();

        // Closed: satellite stays unmapped; hub stays up.
        apply_hosted_visibility(&mut host);
        assert!(host.mapped_ops.is_empty());

        apply_hub_fan_cmd(&mut host, true, true);
        let sat = &host.core.buttons[SAT];
        assert!(sat.mapped);
        assert_eq!((sat.spec.face.x, sat.spec.face.y), (100, 200));
        assert!(sat.spec.input_enabled);
        assert!(host.mapped_ops.contains(&(SAT.into(), true)));

        // Travel with a mapped satellite moves it on the OS (smoothstep may
        // take a few ticks to change a pixel).
        host.core.hub_fan.set_expanded(false, false);
        host.moved.clear();
        for _ in 0..20 {
            if !tick_hub_fan(&mut host) || host.moved.iter().any(|id| id == SAT) {
                break;
            }
        }
        assert!(host.moved.iter().any(|id| id == SAT));
    }

    #[test]
    fn opening_the_fan_arms_outside_dismiss_and_closing_disarms_it() {
        let mut host = hub_with_satellite();
        apply_hub_fan_cmd(&mut host, true, true);
        assert!(host.core.hub_fan_dismiss);
        assert!(
            host.core.last_hub_dismiss_btn1,
            "the open click must not count as an outside press"
        );
        apply_hub_fan_cmd(&mut host, false, true);
        assert!(!host.core.hub_fan_dismiss);
    }

    #[test]
    fn hiding_a_button_clears_its_hover_and_armed_press() {
        let mut host = FakeHost::new();
        host.add(spec("b", 0, 0, 40), true);
        if let Some(b) = host.core.buttons.get_mut("b") {
            b.hovered = true;
        }
        press_button(&mut host, "b");
        set_button_mapped(&mut host, "b", false);
        let b = &host.core.buttons["b"];
        assert!(!b.mapped && !b.hovered);
        assert_eq!(host.core.press.armed_id(), None);
        assert_eq!(host.mapped_ops, vec![("b".to_string(), false)]);
    }

    fn pending(host: &FakeHost) -> Vec<String> {
        host.core.queues.pending.lock().clone()
    }

    #[test]
    fn a_click_fires_on_release_over_the_same_button_only() {
        let mut host = FakeHost::new();
        host.add(spec("a", 0, 0, 40), true);
        host.add(spec("b", 100, 0, 40), true);

        assert_eq!(press_button(&mut host, "a"), OverlayPressKind::Fire);
        assert!(pending(&host).is_empty(), "nothing fires on press");
        assert_eq!(
            release_button(&mut host, Some("a")),
            Some(PressAction::Fire)
        );
        assert_eq!(pending(&host), vec!["a".to_string()]);

        press_button(&mut host, "a");
        assert_eq!(release_button(&mut host, Some("b")), None, "dragged off");
        press_button(&mut host, "a");
        assert_eq!(release_button(&mut host, None), None);
        assert_eq!(pending(&host), vec!["a".to_string()]);
    }

    #[test]
    fn the_press_decides_stop_busy_or_fire() {
        let mut host = FakeHost::new();
        let mut busy = spec("busy", 0, 0, 40);
        busy.busy = true;
        host.add(busy, true);
        host.add(spec("idle", 100, 0, 40), true);
        *host.core.queues.running_macro.lock() = Some(sqyre_domain::EntityName::new("busy"));
        let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped_t = Arc::clone(&stopped);
        host.core.queues.stop_raiser = Arc::new(move || stopped_t.store(true, Ordering::SeqCst));

        // Press-to-stop on (default): any press stops the run on release.
        assert_eq!(press_button(&mut host, "idle"), OverlayPressKind::Stop);
        assert!(!stopped.load(Ordering::SeqCst), "nothing fires on press");
        assert_eq!(
            release_button(&mut host, Some("idle")),
            Some(PressAction::Stop)
        );
        assert!(stopped.load(Ordering::SeqCst), "the release raises stop");
        assert!(pending(&host).is_empty());

        // Off: the busy button ignores presses, others fire.
        host.core.queues.press_stops.store(false, Ordering::Relaxed);
        assert_eq!(
            press_button(&mut host, "busy"),
            OverlayPressKind::IgnoreBusy
        );
        assert_eq!(release_button(&mut host, Some("busy")), None);
        assert_eq!(press_button(&mut host, "idle"), OverlayPressKind::Fire);
        release_button(&mut host, Some("idle"));
        assert_eq!(pending(&host), vec!["idle".to_string()]);
    }

    #[test]
    fn two_hub_toggles_queue_one_entry() {
        let mut host = FakeHost::new();
        host.add(spec(crate::HUB_FACE_ID, 0, 0, 48), true);
        for _ in 0..2 {
            press_button(&mut host, crate::HUB_FACE_ID);
            release_button(&mut host, Some(crate::HUB_FACE_ID));
        }
        assert_eq!(pending(&host).len(), 1);
    }

    #[test]
    fn an_outside_press_dismisses_the_open_fan_once() {
        let mut host = hub_with_satellite();
        apply_hub_fan_cmd(&mut host, true, true);
        let dismiss = crate::HUB_DISMISS_TOKEN.to_string();

        // The open click is still held: no dismiss.
        assert!(!poll_hub_fan_dismiss(&mut host, true, Some((900, 900))));
        poll_hub_fan_dismiss(&mut host, false, Some((900, 900)));
        // A press on a satellite is not outside.
        assert!(!poll_hub_fan_dismiss(&mut host, true, Some((110, 210))));
        poll_hub_fan_dismiss(&mut host, false, None);
        assert!(poll_hub_fan_dismiss(&mut host, true, Some((900, 900))));
        assert!(!poll_hub_fan_dismiss(&mut host, false, None));
        assert!(poll_hub_fan_dismiss(&mut host, true, Some((900, 900))));
        assert_eq!(pending(&host), vec![dismiss], "two dismisses queue one");
    }

    #[test]
    fn button_at_skips_hidden_and_disabled_buttons() {
        let mut host = FakeHost::new();
        host.add(spec("shown", 0, 0, 40), true);
        host.add(spec("hidden", 100, 0, 40), false);
        let mut off = spec("off", 200, 0, 40);
        off.input_enabled = false;
        host.add(off, true);
        assert_eq!(button_at(&host.core, 10, 10).as_deref(), Some("shown"));
        assert_eq!(button_at(&host.core, 110, 10), None);
        assert_eq!(button_at(&host.core, 210, 10), None);
    }

    #[test]
    fn hub_geom_falls_back_to_the_hub_macro_token() {
        let mut host = FakeHost::new();
        let mut face = spec("custom-hub", 5, 6, 50);
        face.macro_name = crate::HUB_FACE_ID.into();
        host.add(face, true);
        assert_eq!(host.core.hub_face_geom(), (5, 6, 50, 50));
        host.add(spec(crate::HUB_FACE_ID, 1, 2, 30), true);
        assert_eq!(host.core.hub_face_geom(), (1, 2, 30, 30));
    }

    #[test]
    fn satellites_listed_before_the_hub_follow_its_new_position() {
        let mut host = FakeHost::new();
        host.core.hub_fan.set_expanded(false, true);
        let sat = spec(SAT, 300, 300, 40);
        reconcile_specs(
            &mut host,
            vec![sat.clone(), spec(crate::HUB_FACE_ID, 10, 20, 48)],
        );
        // Closed fan parks the satellite centred on the hub.
        let face = host.core.buttons[SAT].spec.face;
        assert_eq!((face.x, face.y), (10 + 4, 20 + 4));

        // The hub moves; the satellite is listed first again.
        reconcile_specs(&mut host, vec![sat, spec(crate::HUB_FACE_ID, 500, 600, 48)]);
        let face = host.core.buttons[SAT].spec.face;
        assert_eq!((face.x, face.y), (500 + 4, 600 + 4));
    }

    #[test]
    fn a_shown_tooltip_follows_its_text_and_ui_scale() {
        let mut host = FakeHost::new();
        let mut b = spec("b", 0, 0, 40);
        b.tip = "Hello".into();
        reconcile_specs(&mut host, vec![b.clone()]);
        host.show_tip("b");

        b.tip = "World".into();
        reconcile_specs(&mut host, vec![b.clone()]);
        assert_eq!(host.tip, Some(("b".into(), "World".into(), 1.0)));

        b.ui_scale = 1.5;
        reconcile_specs(&mut host, vec![b.clone()]);
        assert_eq!(host.tip, Some(("b".into(), "World".into(), 1.5)));

        b.tip = "  ".into();
        reconcile_specs(&mut host, vec![b]);
        assert_eq!(host.tip, None, "blank text hides the tooltip");
    }

    #[test]
    fn a_dragged_button_keeps_its_place_until_removed() {
        let mut host = FakeHost::new();
        reconcile_specs(&mut host, vec![spec("b", 0, 0, 40)]);
        if let Some(b) = host.core.buttons.get_mut("b") {
            b.spec.face.x = 70;
        }
        host.drag = Some("b".into());
        host.show_tip("b");
        reconcile_specs(&mut host, vec![spec("b", 0, 0, 44)]);
        let face = host.core.buttons["b"].spec.face;
        assert_eq!((face.x, face.w), (70, 44), "live position, new size");

        reconcile_specs(&mut host, Vec::new());
        assert!(host.drag.is_none() && host.tip.is_none());
        assert_eq!(host.destroyed, vec!["b".to_string()]);
    }

    fn drag_core() -> HostCore<()> {
        let mut core = HostCore::new(HostQueues::new());
        core.buttons
            .insert("b".into(), Live::new(spec("b", 100, 50, 40), ()));
        core
    }

    #[test]
    fn relocate_drag_keeps_the_grab_point_under_the_pointer() {
        let mut core = drag_core();
        let drag = RelocateDrag::begin(&core, "b", 110, 60).expect("hosted");
        assert_eq!(drag.id(), "b");
        assert_eq!(drag.move_to(&mut core, 210, 160), Some((200, 150)));
        assert_eq!(drag.move_to(&mut core, 210, 160), None, "no change");
        let face = core.buttons["b"].spec.face;
        assert_eq!((face.x, face.y), (200, 150));
        assert!(RelocateDrag::begin(&core, "missing", 0, 0).is_none());
    }

    #[test]
    fn relocate_drag_commit_queues_only_a_real_move() {
        let mut core = drag_core();
        let click = RelocateDrag::begin(&core, "b", 110, 60).unwrap();
        assert_eq!(click.commit(&core), None);
        assert!(core.queues.pending_moves.lock().is_empty());

        let drag = RelocateDrag::begin(&core, "b", 110, 60).unwrap();
        drag.move_to(&mut core, 120, 60);
        let mv = OverlayButtonMove {
            id: "b".into(),
            x: 110,
            y: 50,
        };
        assert_eq!(drag.commit(&core), Some(mv.clone()));
        assert_eq!(*core.queues.pending_moves.lock(), vec![mv]);
    }

    #[test]
    fn relocate_drag_cancel_restores_the_start() {
        let mut core = drag_core();
        let drag = RelocateDrag::begin(&core, "b", 110, 60).unwrap();
        drag.move_to(&mut core, 300, 300);
        assert_eq!(drag.cancel(&mut core), Some((100, 50)));
        let face = core.buttons["b"].spec.face;
        assert_eq!((face.x, face.y), (100, 50));
        assert!(core.queues.pending_moves.lock().is_empty());
    }
}
